//! The machine: its files, its ledger, and the programs that run on it, one [`Step`] at a time each, in the order of
//! `src/control.rs`, `src/platform.rs`, `src/main.rs`, `src/api.rs` and `src/gateway.rs`.

use super::ledger::{
    Appended, Deployed, Detail, Ledger, Record, APPROVAL, CODEPROOF, DECISION, DEPLOYMENT,
    EVALUATION, INTELOS, NEURALSURGEON, OUTCOME, REPORT, TRAINING,
};
use super::posture::{
    count, deployable, gate, latest, other_weights, route, Counted, Evidence, Inputs,
};
use super::scenario::{ControlScenario, Fault, What};
use super::{
    About, Answer, Binding, Change, Choice, Claim, Command, Config, Control, Note, Order, Reason,
    Status, Step, Trained, Version, ATTEMPTS, MISSED_REFRESHES, REFRESH, SECOND, TASK,
};
use crate::error::{state, Result};
use crate::network::{Message, NodeBehavior, NodeContext};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

type Context<'a, 'b> = &'a mut NodeContext<'b, Control>;

/// A command that a program works on, with what the program has read so far.
#[derive(Debug, Clone)]
struct Task {
    line: Command,
    step: Step,
    /// It has reached the step, and waits there or is held up.
    arrived: bool,
    /// The clock right after the step before, where a program that writes takes the time of its record. None if it has
    /// waited for something in use, because it takes the time after that.
    came: Option<i64>,
    /// How often it has reached each step before.
    reached: BTreeMap<Step, i64>,
    answer: Answer,
    config: Config,
    /// The version of the data that its check used.
    data: i64,
    attempt: i64,
    /// The newest record before it read anything.
    since: u64,
    /// The clock from which it counts ages.
    now: i64,
    latest: Vec<Record>,
    entries: Vec<Counted>,
    evidence: Evidence,
    /// The deployments of the name, the newest first.
    history: Vec<Record>,
    undo: Option<u64>,
    /// The model that will be in force.
    target: String,
    /// The evaluation that it rests on, and the training run.
    evaluation: Option<u64>,
    training: Option<(u64, bool)>,
    waive: bool,
    /// The deployment that it replaces, and for a promotion the evaluation it was compared with.
    previous: Option<(String, u64)>,
    against: Option<u64>,
    /// When it looked at the age of the gateway's evidence, in ticks.
    looked: i64,
    /// Since when the gateway has had that evidence.
    refreshed: i64,
    /// The evidence may still be used.
    usable: bool,
}

impl Task {
    fn new(line: Command, step: Step) -> Task {
        Task {
            line,
            step,
            arrived: false,
            came: None,
            reached: BTreeMap::new(),
            answer: Answer::Error,
            config: Config::default(),
            data: 0,
            attempt: 1,
            since: 0,
            now: 0,
            latest: Vec::new(),
            entries: Vec::new(),
            evidence: Evidence::default(),
            history: Vec::new(),
            undo: None,
            target: String::new(),
            evaluation: None,
            training: None,
            waive: false,
            previous: None,
            against: None,
            looked: 0,
            refreshed: 0,
            usable: true,
        }
    }

    fn base(&self) -> bool {
        let entry = self.config.models.get(&self.target);
        entry.is_some_and(|e| e.base.is_some())
    }

    fn says(&mut self, answer: Answer) -> Then {
        self.answer = answer;
        Then::Go(Step::Say)
    }

    fn refuses(&mut self, reason: Reason) -> Then {
        self.says(Answer::Refused(reason))
    }

    /// Whether the running gateway works on it. One that is starting is another program.
    fn by_gateway(&self) -> bool {
        matches!(self.line, Command::Ask { .. })
    }
}

/// The running gateway: its configuration never changes, and its evidence is this old.
#[derive(Debug)]
struct Gateway {
    config: Config,
    evidence: Evidence,
    read_at: i64,
}

/// What a command does after a step.
enum Then {
    Go(Step),
    /// It looks again in the next tick, because something is in use.
    Wait,
    Done,
}

pub struct Machine {
    version: Version,
    jitter: i64,
    commands: Vec<Command>,
    faults: Vec<Fault>,
    /// The faults that have struck, and those that last and are not over.
    struck: BTreeSet<usize>,
    active: BTreeSet<usize>,
    ledger: Ledger,
    config: Config,
    inputs: Inputs,
    /// How far the clock is ahead of the ticks.
    ahead: i64,
    tasks: BTreeMap<u64, Task>,
    /// The deployment that each command recorded.
    deployed: BTreeMap<u64, u64>,
    gateway: Option<Gateway>,
    /// `write_lock` of the control API, and the gateway's lock on its ledger.
    changing: Option<u64>,
    /// The commands that wait for the first, in the order in which they came.
    queue: VecDeque<u64>,
    reading: Option<u64>,
}

fn timer(command: u64) -> String {
    format!("command-{command}")
}

impl Machine {
    pub fn new(scenario: &ControlScenario) -> Machine {
        Machine {
            version: scenario.version,
            jitter: scenario.jitter,
            commands: scenario.workload.iter().map(|w| w.line.clone()).collect(),
            faults: scenario.faults.clone(),
            struck: BTreeSet::new(),
            active: BTreeSet::new(),
            ledger: Ledger::default(),
            config: scenario.config.clone(),
            inputs: Inputs {
                data: 1,
                projects: BTreeMap::new(),
            },
            ahead: 0,
            tasks: BTreeMap::new(),
            deployed: BTreeMap::new(),
            gateway: None,
            changing: None,
            queue: VecDeque::new(),
            reading: None,
        }
    }

    fn is_active(&self, what: What) -> bool {
        self.active.iter().any(|i| self.faults[*i].what == what)
    }

    fn readable(&self) -> bool {
        !self.is_active(What::Unreadable)
    }

    /// A ledger that cannot be read cannot be written either.
    fn writable(&self) -> bool {
        self.readable() && !self.is_active(What::Unwritable)
    }

    /// Somebody asks for something.
    fn begin(&mut self, context: Context<'_, '_>, command: u64) -> Result<()> {
        let line = self.commands[command as usize - 1].clone();
        context.observe(Note::Started {
            command,
            line: line.clone(),
        });
        let first = match &line {
            Command::Change(change) => {
                match change.clone() {
                    Change::Config(config) => self.config = config,
                    Change::Data(version) => self.inputs.data = version,
                    Change::Project { name, now } => {
                        self.inputs.projects.insert(name, now);
                    }
                }
                return Ok(());
            }
            Command::Ask { .. } if self.gateway.is_none() => Step::Say,
            Command::Ask { .. } => Step::Look,
            line if line.by_api() => Step::Enter,
            _ => Step::ReadConfig,
        };
        let mut task = Task::new(line, first);
        if first == Step::Say {
            task.answer = Answer::Unreachable;
        }
        if let Command::Rollback {
            saw, names: true, ..
        } = task.line
        {
            if self.version.repaired() && self.version.reviewed() {
                task.undo = Some(self.named(saw));
            }
        }
        self.tasks.insert(command, task);
        self.arm(context, command)
    }

    /// The next step of a command, after the time that one takes.
    fn arm(&self, context: Context<'_, '_>, command: u64) -> Result<()> {
        let more = match self.jitter {
            0 => 0,
            jitter => context.draw(jitter + 1)?,
        };
        context.start_timer(&timer(command), 1 + more)
    }

    fn work(&mut self, context: Context<'_, '_>, command: u64) -> Result<()> {
        let Some(mut task) = self.tasks.remove(&command) else {
            return state(format!("No program works on command {command}"));
        };
        if !std::mem::replace(&mut task.arrived, true) {
            let before = task.reached.entry(task.step).or_insert(0);
            let number = *before;
            *before += 1;
            let step = task.step;
            self.tasks.insert(command, task);
            if self.strike(context, command, step, number)? {
                return Ok(());
            }
            task = self.tasks.remove(&command).expect("it was put back");
        }
        match self.step(context, command, &mut task)? {
            Then::Done => return Ok(()),
            Then::Wait => context.start_timer(&timer(command), 1)?,
            Then::Go(step) => {
                // One that waits already gets the lock, and starts only after this answer.
                let apart = self.version.answers_apart() && self.queue.is_empty();
                if apart && step == Step::Say && self.changing == Some(command) {
                    self.changing = None;
                }
                task.step = step;
                task.arrived = false;
                task.came = Some(context.now()?.ticks() as i64 + self.ahead);
                self.arm(context, command)?;
            }
        }
        self.tasks.insert(command, task);
        Ok(())
    }

    /// Whether a fault kills the program or holds it up right before this step.
    fn strike(
        &mut self,
        context: Context<'_, '_>,
        command: u64,
        step: Step,
        number: i64,
    ) -> Result<bool> {
        let now = context.now()?.ticks() as i64;
        let hit = |(i, f): &(usize, &Fault)| {
            let place = match f.what {
                What::Kill(place) | What::Pause(place, _) => place,
                _ => return false,
            };
            !self.struck.contains(i)
                && f.at <= now
                && (place.command, place.before, place.number) == (command, step, number)
        };
        let Some((i, fault)) = self.faults.iter().enumerate().find(hit) else {
            return Ok(false);
        };
        let what = fault.what;
        self.struck.insert(i);
        context.observe(Note::Struck { fault: i + 1 });
        match what {
            What::Pause(_, ticks) => context.start_timer(&timer(command), ticks)?,
            _ => self.kill(context, command)?,
        }
        Ok(true)
    }

    /// The program that works on this command dies. A service takes everything with it that it was asked for; the control
    /// API is there again at once, and the gateway only when it is started.
    fn kill(&mut self, context: Context<'_, '_>, command: u64) -> Result<()> {
        let task = &self.tasks[&command];
        let (api, gateway) = (task.line.by_api(), task.by_gateway());
        let dies = |(c, t): (&u64, &Task)| {
            let same = (api && t.line.by_api()) || (gateway && t.by_gateway());
            (*c == command || same).then_some(*c)
        };
        let commands: Vec<u64> = self.tasks.iter().filter_map(dies).collect();
        for command in &commands {
            self.tasks.remove(command);
            context.cancel_timer(&timer(*command))?;
        }
        if api {
            self.changing = None;
            self.queue.clear();
        }
        if gateway {
            self.gateway = None;
            self.reading = None;
        }
        context.observe(Note::Killed { commands, gateway });
        Ok(())
    }

    fn step(&mut self, context: Context<'_, '_>, command: u64, task: &mut Task) -> Result<Then> {
        let tick = context.now()?.ticks() as i64;
        let clock = tick + self.ahead;
        let step = task.step;
        let newest = self.ledger.newest();
        let reads = matches!(
            step,
            Step::ReadNewest
                | Step::ReadHistory
                | Step::ReadApproval
                | Step::ReadEvaluations
                | Step::ReadDeployments
                | Step::ReadWaiver
                | Step::ReadTraining
        );
        // The gateway's requests share one connection. Whoever refreshes the evidence has it until that is done.
        let asks = task.by_gateway();
        // A program looks at the clock right before it asks for the evidence, and a gateway before it opens the ledger.
        let looks = match task.line {
            Command::Serve => step == Step::ReadConfig,
            _ => !asks && matches!(step, Step::Open | Step::ReadApproval),
        };
        if looks {
            task.now = clock;
        }
        let shares = reads || matches!(step, Step::WriteDecision | Step::WriteOutcome);
        if asks && shares && self.reading.is_some_and(|c| c != command) {
            task.came = None;
            return Ok(Then::Wait);
        }
        // Each evaluation is fetched once more, by its number. A gate needs none.
        let fetches = self.version.reviewed()
            && step == Step::CheckInputs
            && !matches!(task.line, Command::Gate { .. })
            && task.latest.iter().any(|r| r.kind == EVALUATION);
        if ((reads || fetches) && !self.readable()) || (step == Step::Open && !self.writable()) {
            context.observe(Note::Failed { command, step });
            if !asks {
                let only_asks = self.version.reviewed()
                    && task.line.deploys()
                    && matches!(step, Step::ReadApproval | Step::ReadTraining);
                return Ok(match only_asks {
                    true => task.refuses(Reason::Ledger),
                    false => task.says(Answer::Error),
                });
            }
            self.reading = None;
            let gateway = self.running();
            let old = tick - gateway.read_at;
            task.evidence = gateway.evidence.clone();
            (task.looked, task.refreshed) = (tick, gateway.read_at);
            task.usable = !self.version.repaired() || old < REFRESH * MISSED_REFRESHES;
            return Ok(Then::Go(Step::Route));
        }
        if reads || step == Step::CheckInputs {
            context.observe(Note::Read {
                command,
                step,
                newest,
            });
        }
        Ok(match step {
            Step::Enter => {
                let in_line = self.version.reviewed();
                if in_line && !self.queue.contains(&command) {
                    self.queue.push_back(command);
                }
                let first = !in_line || self.queue.front() == Some(&command);
                match first && self.changing.is_none() {
                    false => Then::Wait,
                    true => {
                        self.queue.pop_front();
                        self.changing = Some(command);
                        Then::Go(Step::ReadConfig)
                    }
                }
            }
            Step::ReadConfig => {
                task.config = self.config.clone();
                context.observe(Note::Configured {
                    command,
                    config: task.config.clone(),
                });
                match &task.line {
                    Command::Evaluate { model, .. } if !task.config.models.contains_key(model) => {
                        task.says(Answer::Error)
                    }
                    Command::Evaluate { .. } | Command::Train { .. } => Then::Go(Step::RunCheck),
                    _ => Then::Go(Step::Open),
                }
            }
            Step::RunCheck => {
                task.data = self.inputs.data;
                context.observe(Note::Checked {
                    command,
                    data: task.data,
                });
                match task.line {
                    Command::Read { .. } => Then::Go(Step::Append),
                    _ => Then::Go(Step::Open),
                }
            }
            Step::Open => {
                if self.version.reviewed() && matches!(task.line, Command::Train { .. }) {
                    self.append_finding(context, command, task, clock);
                }
                Then::Go(match task.line {
                    ref line if line.deploys() && self.version.has_step(Step::ReadNewest) => {
                        Step::ReadNewest
                    }
                    Command::Rollback { .. } => Step::ReadHistory,
                    Command::Gate { .. } => Step::ReadEvaluations,
                    Command::Train { .. } | Command::Ingest(_) => Step::Append,
                    Command::Read { .. } => Step::RunCheck,
                    _ => Step::ReadApproval,
                })
            }
            Step::ReadNewest => {
                task.since = newest;
                Then::Go(match task.line {
                    Command::Rollback { .. } => Step::ReadHistory,
                    _ => Step::ReadApproval,
                })
            }
            Step::ReadHistory => self.read_history(task),
            Step::ReadApproval => self.read_approval(task),
            Step::ReadEvaluations => {
                if asks {
                    self.reading = Some(command);
                }
                task.latest = latest(&self.ledger);
                Then::Go(Step::CheckInputs)
            }
            Step::CheckInputs => {
                let config = match asks {
                    true => &self.running().config,
                    false => &task.config,
                };
                let latest = std::mem::take(&mut task.latest);
                task.entries = count(self.version, config, task.now, latest, &self.inputs);
                match &task.line {
                    Command::Gate { requires } => {
                        let verdict = gate(&task.entries, requires);
                        task.says(Answer::Verdict(verdict))
                    }
                    _ => Then::Go(Step::ReadDeployments),
                }
            }
            Step::ReadDeployments => {
                task.evidence = Evidence::of(&task.entries, &self.ledger);
                match task.line {
                    Command::Ask { .. } => {
                        self.reading = None;
                        let evidence = task.evidence.clone();
                        let gateway = self.gateway.as_mut().expect("it asked a running gateway");
                        gateway.evidence = evidence;
                        gateway.read_at = tick;
                        (task.looked, task.refreshed) = (tick, tick);
                        context.observe(Note::Refreshed { command });
                        Then::Go(Step::Route)
                    }
                    Command::Serve => {
                        task.looked = tick;
                        context.observe(Note::Refreshed { command });
                        task.says(Answer::Serving)
                    }
                    _ => self.decide(task),
                }
            }
            Step::ReadWaiver => {
                let run = self.newest_training(&task.target).map(|r| r.seq);
                let given = earlier_training(task).expect("this step is for such a one");
                task.waive = given.1 && run == Some(given.0);
                after_evaluation(task)
            }
            Step::ReadTraining => self.read_training(task),
            Step::Append => {
                let at = self.dated(task, clock);
                self.append(context, command, task, at)
            }
            Step::Look => {
                task.looked = tick;
                task.now = clock;
                let gateway = self.running();
                match tick - gateway.read_at < REFRESH {
                    true => {
                        task.evidence = gateway.evidence.clone();
                        task.refreshed = gateway.read_at;
                        Then::Go(Step::Route)
                    }
                    false => Then::Go(Step::ReadEvaluations),
                }
            }
            Step::Route => self.route(context, command, task),
            Step::WriteDecision => {
                let at = self.dated(task, clock);
                match self.write_request(context, command, task, at, DECISION, false) {
                    true => Then::Go(Step::Send),
                    false => task.says(Answer::NoRecord),
                }
            }
            Step::Send => {
                let model = task.target.clone();
                context.observe(Note::Sent { command, model });
                Then::Go(Step::WriteOutcome)
            }
            Step::WriteOutcome => {
                let refused = !matches!(task.answer, Answer::Served(_));
                let at = self.dated(task, clock);
                self.write_request(context, command, task, at, OUTCOME, refused);
                Then::Go(Step::Say)
            }
            Step::Say => {
                self.say(context, command, task);
                Then::Done
            }
        })
    }

    fn running(&self) -> &Gateway {
        self.gateway.as_ref().expect("the gateway runs")
    }

    fn newest_training(&self, model: &str) -> Option<&Record> {
        let subject = format!("{TASK}/{model}");
        self.ledger.newest_of(INTELOS, &subject, TRAINING)
    }

    /// The deployment of the command that an operator names. One that was never recorded has no number that could be in
    /// force.
    fn named(&self, saw: Option<u64>) -> u64 {
        self.deployed.get(&saw.unwrap_or(0)).copied().unwrap_or(0)
    }

    /// `rollback`, up to the model to go back to.
    fn read_history(&self, task: &mut Task) -> Then {
        let Command::Rollback {
            alias, saw, names, ..
        } = task.line.clone()
        else {
            unreachable!("only a rollback reads the history");
        };
        let of = |r: &&Record| r.kind == DEPLOYMENT && r.subject == alias;
        task.history = self
            .ledger
            .records
            .iter()
            .rev()
            .filter(of)
            .cloned()
            .collect();
        let Some(current) = task.history.first() else {
            return task.refuses(Reason::NotDeployed);
        };
        let (model, seq) = (deployed(current).model.clone(), current.seq);
        if self.version.repaired() {
            let undo = match names {
                true => *task.undo.get_or_insert_with(|| self.named(saw)),
                false => *task.undo.get_or_insert(seq),
            };
            if undo != seq {
                return task.refuses(Reason::AnotherOne);
            }
        }
        let other = task.history.iter().find(|r| deployed(r).model != model);
        let Some(earlier) = other else {
            return task.refuses(Reason::NothingEarlier);
        };
        task.target = deployed(earlier).model.clone();
        task.previous = Some((model, seq));
        Then::Go(Step::ReadApproval)
    }

    fn read_approval(&self, task: &mut Task) -> Then {
        let newest = self.ledger.newest_of(INTELOS, "policy", APPROVAL);
        let approved = newest.is_some_and(|r| r.detail == Detail::Approval(task.config.policy()));
        match (&task.line, approved) {
            (Command::Evaluate { .. }, _) | (Command::Approve, false) => Then::Go(Step::Append),
            (Command::Approve, true) => task.says(Answer::Unchanged),
            (_, true) => Then::Go(Step::ReadEvaluations),
            // It does not start.
            (Command::Serve, false) => task.says(Answer::Error),
            (_, false) => task.refuses(Reason::Policy),
        }
    }

    /// What `deploy`, `rollback` and `promote` make of the evidence, up to the training run.
    fn decide(&self, task: &mut Task) -> Then {
        let (version, config) = (self.version, &task.config);
        let may = |model: &str| deployable(version, config, &task.evidence, model);
        match &task.line {
            Command::Deploy {
                alias,
                model,
                waive,
                ..
            } => {
                let (model, waive) = (model.clone(), *waive);
                match may(&model) {
                    Err(reason) => return task.refuses(reason),
                    Ok(seq) => task.evaluation = Some(seq),
                }
                task.previous = task.evidence.deployments.get(alias).cloned();
                (task.target, task.waive) = (model, waive);
                after_evaluation(task)
            }
            Command::Rollback { .. } => {
                match may(&task.target) {
                    Err(reason) => return task.refuses(reason),
                    Ok(seq) => task.evaluation = Some(seq),
                }
                task.waive = false;
                if !version.repaired() {
                    // This commit does not ask for the training run.
                    return Then::Go(Step::Append);
                }
                match earlier_training(task) {
                    Some(_) => Then::Go(Step::ReadWaiver),
                    None => after_evaluation(task),
                }
            }
            Command::Promote {
                alias,
                model,
                waive,
                ..
            } => {
                let (model, waive) = (model.clone(), *waive);
                let Some(current) = task.evidence.deployments.get(alias).cloned() else {
                    return task.refuses(Reason::NotDeployed);
                };
                if current.0 == model {
                    return task.says(Answer::Unchanged);
                }
                let seq = match may(&model) {
                    Err(reason) => return task.refuses(reason),
                    Ok(seq) => seq,
                };
                let candidate = &task.evidence.evaluations[&model];
                let Some(incumbent) = task.evidence.evaluations.get(&current.0) else {
                    return task.refuses(Reason::Incumbent);
                };
                if candidate.part {
                    return task.refuses(Reason::Evaluation);
                }
                let others =
                    self.version.repaired() && other_weights(config, &current.0, incumbent);
                if incumbent.part || incumbent.stale || candidate.data != incumbent.data || others {
                    return task.refuses(Reason::Incumbent);
                }
                task.against = Some(incumbent.seq);
                task.evaluation = Some(seq);
                task.previous = Some(current);
                (task.target, task.waive) = (model, waive);
                if waive && !task.base() {
                    return task.refuses(Reason::Training);
                }
                after_evaluation(task)
            }
            _ => unreachable!("nothing else is decided from the evidence"),
        }
    }

    /// `lineage`: the newest training run made the pinned weights, and it passed or its warnings are waived.
    fn read_training(&self, task: &mut Task) -> Then {
        let Some(run) = self.newest_training(&task.target) else {
            return task.refuses(Reason::Training);
        };
        let Detail::Training { weights, warned } = &run.detail else {
            unreachable!("a training run has weights");
        };
        let pinned = task.config.models[&task.target].weights.as_ref();
        let passed = run.status == Some(Status::Pass);
        let fine = match task.waive {
            true => !passed && *warned,
            false => passed,
        };
        if pinned != Some(weights) || !fine {
            return task.refuses(Reason::Training);
        }
        task.training = Some((run.seq, task.waive));
        after_training(task)
    }

    /// `ledger::append`: the time that a record gets. `clock` is now.
    fn dated(&self, task: &Task, clock: i64) -> i64 {
        match self.version.dates_as_read() {
            true => task.came.unwrap_or(clock).div_euclid(SECOND) * SECOND,
            false => clock,
        }
    }

    fn append(&mut self, context: Context<'_, '_>, command: u64, task: &mut Task, at: i64) -> Then {
        let step = Step::Append;
        if !self.writable() {
            context.observe(Note::Failed { command, step });
            return task.says(Answer::Error);
        }
        let new = self.record(command, task, at);
        let (status, decision) = (new.status, new.kind == DEPLOYMENT);
        let appended = match (&task.line, self.version.repaired()) {
            (Command::Read { .. }, true) => self.ledger.append_reading(new),
            (_, true) if decision => self.ledger.append_decision(new, task.since),
            _ => self.ledger.append(new),
        };
        match appended {
            Appended::New(record) => {
                let (seq, record) = (record.seq, *record);
                if decision {
                    self.deployed.insert(command, seq);
                }
                context.observe(Note::Appended { command, record });
                let verdict = matches!(task.line, Command::Evaluate { .. } | Command::Train { .. });
                task.says(Answer::Recorded(seq, status.filter(|_| verdict)))
            }
            Appended::Already(seq) => task.says(Answer::Already(seq)),
            Appended::Newer if task.attempt == ATTEMPTS => task.refuses(Reason::KeepsChanging),
            Appended::Newer => {
                task.attempt += 1;
                let attempt = task.attempt;
                context.observe(Note::Again { command, attempt });
                // What this attempt has found is forgotten, except for the deployment that a rollback is about.
                task.training = None;
                task.previous = None;
                Then::Go(Step::Open)
            }
        }
    }

    /// What NeuralSurgeon makes of a training run, as `neuralsurgeon::ingest_run` reads it. Each run is a subject of its
    /// own, so a later one does not replace it.
    fn append_finding(&mut self, context: Context<'_, '_>, command: u64, task: &Task, clock: i64) {
        let found = Record {
            source: NEURALSURGEON.into(),
            subject: format!("run-{command}"),
            detail: Detail::Evidence,
            ..self.record(command, task, clock.div_euclid(SECOND) * SECOND)
        };
        if let Appended::New(record) = self.ledger.append(found) {
            let record = *record;
            context.observe(Note::Appended { command, record });
        }
    }

    /// The record of a program; the ledger gives it its number.
    fn record(&self, command: u64, task: &Task, at: i64) -> Record {
        let of = |kind, subject: &str, status, detail| Record {
            seq: 0,
            after: 0,
            at,
            source: INTELOS.into(),
            subject: subject.into(),
            kind,
            status,
            // Each run of these is evidence of its own.
            payload: format!("command {command}"),
            claim: Claim::No,
            binding: Binding::Nothing,
            commit: 0,
            detail,
        };
        match &task.line {
            Command::Approve => {
                let detail = Detail::Approval(task.config.policy());
                of(APPROVAL, "policy", None, detail)
            }
            Command::Evaluate {
                model,
                result,
                part,
            } => {
                let status = match *part && self.version.repaired() {
                    true => result.combine(Status::Inconclusive),
                    false => *result,
                };
                let detail = Detail::Evaluation {
                    weights: task.config.models[model].weights.clone(),
                    data: Some(task.data),
                    part: *part,
                };
                of(EVALUATION, &format!("{TASK}/{model}"), Some(status), detail)
            }
            Command::Train {
                model,
                weights,
                result,
            } => {
                let status = match result {
                    Trained::Passed => Status::Pass,
                    _ => Status::Fail,
                };
                let detail = Detail::Training {
                    weights: weights.clone(),
                    warned: *result == Trained::Warned,
                };
                of(TRAINING, &format!("{TASK}/{model}"), Some(status), detail)
            }
            Command::Read {
                subject,
                report,
                commit,
                result,
            } => Record {
                source: CODEPROOF.into(),
                // The report names its commit. Since the repair, what the check found is part of what makes it the same.
                payload: match self.version.repaired() {
                    true => format!("{report} of {commit} found {result}"),
                    false => format!("{report} of {commit}"),
                },
                binding: Binding::Commit,
                commit: *commit,
                ..of(REPORT, subject, Some(*result), Detail::Evidence)
            },
            Command::Ingest(e) => {
                let (kind, subject, detail) = match &e.about {
                    About::Subject(name) => (REPORT, name.clone(), Detail::Evidence),
                    About::Model(name) => {
                        let detail = Detail::Evaluation {
                            weights: e.weights.clone(),
                            data: None,
                            part: e.part,
                        };
                        (EVALUATION, format!("{TASK}/{name}"), detail)
                    }
                };
                Record {
                    source: e.source.clone(),
                    payload: e.id.clone(),
                    claim: e.claim,
                    binding: e.binding,
                    commit: 1,
                    ..of(kind, &subject, Some(e.result), detail)
                }
            }
            Command::Deploy { alias, .. }
            | Command::Rollback { alias, .. }
            | Command::Promote { alias, .. } => {
                let back = matches!(task.line, Command::Rollback { .. });
                let replaced = task.previous.as_ref().map(|(_, seq)| *seq);
                let detail = Detail::Deployment(Deployed {
                    model: task.target.clone(),
                    evaluation: task.evaluation,
                    previous: task.previous.clone(),
                    rollback_of: replaced.filter(|_| back),
                    training: task.training,
                    against: task.against,
                });
                of(DEPLOYMENT, alias, None, detail)
            }
            _ => unreachable!("this command appends nothing"),
        }
    }

    fn route(&self, context: Context<'_, '_>, command: u64, task: &mut Task) -> Then {
        let Command::Ask {
            model,
            task: for_the_task,
        } = &task.line
        else {
            unreachable!("only a request is routed");
        };
        let choice = route(
            self.version,
            &self.running().config,
            &task.evidence,
            model,
            *for_the_task,
        );
        context.observe(Note::Routed {
            command,
            choice: choice.clone(),
            looked: task.looked,
            refreshed: task.refreshed,
        });
        match choice {
            Choice::BadRequest if task.usable => task.says(Answer::BadRequest),
            Choice::BadRequest => task.says(Answer::NoEvidence),
            _ if !task.usable => {
                task.answer = Answer::NoEvidence;
                Then::Go(Step::WriteOutcome)
            }
            Choice::Nothing => {
                task.answer = Answer::Denied;
                Then::Go(Step::WriteOutcome)
            }
            Choice::Model { model, .. } => {
                task.answer = Answer::Served(model.clone());
                task.target = model;
                Then::Go(match self.version.has_step(Step::WriteDecision) {
                    true => Step::WriteDecision,
                    false => Step::Send,
                })
            }
        }
    }

    /// `audit`: whether the record of a request could be written.
    fn write_request(
        &mut self,
        context: Context<'_, '_>,
        command: u64,
        task: &Task,
        at: i64,
        kind: &'static str,
        refused: bool,
    ) -> bool {
        if !self.writable() {
            let step = task.step;
            context.observe(Note::Failed { command, step });
            return false;
        }
        let Command::Ask {
            model,
            task: for_the_task,
        } = &task.line
        else {
            unreachable!("only a request is written down");
        };
        let tasked = *for_the_task || task.evidence.deployment(model).is_some();
        let new = Record {
            seq: 0,
            after: 0,
            at,
            source: INTELOS.into(),
            subject: if tasked { TASK } else { "untasked" }.into(),
            kind,
            status: None,
            payload: format!("request {command}"),
            claim: Claim::No,
            binding: Binding::Nothing,
            commit: 0,
            detail: Detail::Request { command, refused },
        };
        if let Appended::New(record) = self.ledger.append(new) {
            let record = *record;
            context.observe(Note::Appended { command, record });
        }
        true
    }

    fn say(&mut self, context: Context<'_, '_>, command: u64, task: &mut Task) {
        if self.changing == Some(command) {
            self.changing = None;
        }
        if task.answer == Answer::Serving {
            match self.gateway {
                // The address is in use.
                Some(_) => task.answer = Answer::Error,
                None => {
                    self.gateway = Some(Gateway {
                        config: task.config.clone(),
                        evidence: task.evidence.clone(),
                        read_at: task.looked,
                    })
                }
            }
        }
        context.observe(Note::Said {
            command,
            answer: task.answer.clone(),
            code: code(&task.line, &task.answer),
        });
    }

    fn fault(&mut self, context: Context<'_, '_>, i: usize) -> Result<()> {
        let fault = self.faults[i];
        match fault.what {
            // These wait for their step.
            What::Kill(_) | What::Pause(..) => return Ok(()),
            What::Clock(by) => {
                self.ahead += by;
                context.observe(Note::Struck { fault: i + 1 });
                context.observe(Note::Clock { ahead: self.ahead });
            }
            What::Unreadable | What::Unwritable => {
                self.active.insert(i);
                context.observe(Note::Struck { fault: i + 1 });
                self.tell_ledger(context);
            }
        }
        Ok(())
    }

    fn tell_ledger(&self, context: Context<'_, '_>) {
        context.observe(Note::Ledger {
            readable: self.readable(),
            writable: self.writable(),
        });
    }
}

fn deployed(record: &Record) -> &Deployed {
    match &record.detail {
        Detail::Deployment(deployed) => deployed,
        _ => unreachable!("a deployment says what it deployed"),
    }
}

/// The training run that an earlier deployment of the target named, and whether it was waived.
fn earlier_training(task: &Task) -> Option<(u64, bool)> {
    let mut same = task.history.iter().map(deployed);
    let found = same.find(|d| d.model == task.target && d.training.is_some());
    found.and_then(|d| d.training)
}

/// A fine-tune needs its training run; nothing else does.
fn after_evaluation(task: &mut Task) -> Then {
    match task.base() {
        true => Then::Go(Step::ReadTraining),
        false => after_training(task),
    }
}

fn after_training(task: &mut Task) -> Then {
    match &task.line {
        Command::Deploy { model, .. }
            if task.previous.as_ref().is_some_and(|(m, _)| m == model) =>
        {
            task.says(Answer::Unchanged)
        }
        Command::Promote { better: false, .. } => task.refuses(Reason::NotBetter),
        _ => Then::Go(Step::Append),
    }
}

/// The exit status of a program (`src/lib.rs`), or the HTTP status of a service (`src/api.rs`, `src/gateway.rs`).
pub fn code(line: &Command, answer: &Answer) -> i64 {
    let of = |status: &Status| match status {
        Status::Pass => 0,
        Status::Fail => 1,
        Status::Inconclusive => 3,
    };
    match (answer, line.by_api()) {
        (Answer::Recorded(..), true) => 201,
        (Answer::Unchanged, true) => 200,
        (Answer::Refused(Reason::NotDeployed), true) => 404,
        (Answer::Refused(_), true) => 409,
        (Answer::Error, true) => 500,
        (Answer::Recorded(_, Some(status)) | Answer::Verdict(status), _) => of(status),
        (Answer::Recorded(..) | Answer::Already(_) | Answer::Unchanged | Answer::Serving, _) => 0,
        // `report` calls this one an error; `promote` does not.
        (Answer::Refused(Reason::NotDeployed), _) if matches!(line, Command::Rollback { .. }) => 2,
        (Answer::Refused(_), _) => 1,
        (Answer::Error, _) => 2,
        (Answer::Served(_), _) => 200,
        (Answer::Denied, _) => 403,
        (Answer::NoEvidence | Answer::NoRecord, _) => 503,
        (Answer::BadRequest, _) => 400,
        // There is no answer.
        (Answer::Unreachable, _) => 0,
    }
}

impl NodeBehavior<Control> for Machine {
    fn on_message(&mut self, _context: Context<'_, '_>, _message: &Message<Order>) -> Result<()> {
        state("There is one machine, and nobody sends it messages")
    }

    fn on_input(&mut self, context: Context<'_, '_>, order: &Order) -> Result<()> {
        match *order {
            Order::Command(command) => self.begin(context, command)?,
            Order::Fault(i) => self.fault(context, i)?,
            Order::Over(i) => {
                self.active.remove(&i);
                self.tell_ledger(context);
            }
            Order::End => context.observe(Note::Kept {
                records: self.ledger.records.iter().map(|r| r.seq).collect(),
                intact: self.ledger.intact(),
            }),
        }
        Ok(())
    }

    fn on_timer(&mut self, context: Context<'_, '_>, name: &str) -> Result<()> {
        match name.strip_prefix("command-").map(str::parse) {
            Some(Ok(command)) => self.work(context, command),
            _ => state(format!("Unknown timer {name}")),
        }
    }
}
