//! The checks of ADR-0076 on one run, from the trace alone. The checker keeps its own books of the ledger, the files and
//! the clock, and never asks the model's `posture`, `machine` or `ledger` what counts. So a slip in their code does not
//! hide here. A misreading of IntelligenceOS can, since both were written from the same reading.
//!
//! A check has one rule for both commits. One of kind `invariant` is something that IntelligenceOS's documents promise
//! at the commit in question (its `README.md` and `docs/`). The others are hypotheses: a failure there is a question for
//! the maintainer, not a broken promise. `w1` to `w11` are ADR-0076's, and that `w1` asks for the moment of the record is
//! its reading: the documents speak of newer records only. `w12` to `w18` are rules of their own that the repair made
//! true, said more exactly, or left open.

use super::ledger::{
    Detail, Record, APPROVAL, CHRONOS, DEPLOYMENT, EVALUATION, NEURALSURGEON, SIMULATION, TRAINING,
};
use super::outcome::in_force;
use super::scenario::ControlScenario;
use super::{
    Answer, Binding, Change, Choice, Claim, Command, Config, Control, Note, Project, Reason,
    Status, Step, CLOCK_SKEW, MISSED_REFRESHES, REFRESH, TASK,
};
use crate::core::NodeId;
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::{Check, Classified, HYPOTHESIS, INVARIANT};
use std::collections::{BTreeMap, BTreeSet};

struct Spec {
    id: &'static str,
    /// Promised at `209ae9f`, and at `f9a021b`.
    promised: [bool; 2],
    title: &'static str,
    observed_from: &'static [&'static str],
}

const W1: usize = 0;
const W2: usize = 1;
const W3: usize = 2;
const W4: usize = 3;
const W5: usize = 4;
const W6: usize = 5;
const W7: usize = 6;
const W8: usize = 7;
const W9: usize = 8;
const W10: usize = 9;
const W11: usize = 10;
const W12: usize = 11;
const W13: usize = 12;
const W14: usize = 13;
const W15: usize = 14;
const W16: usize = 15;
const W17: usize = 16;
const W18: usize = 17;

#[rustfmt::skip]
const SPECS: [Spec; 18] = [
    Spec { id: "w1-good-evaluation-when-recorded", promised: [true, true], title: "When a deployment is recorded, the newest evaluation of its model passes, is fresh, and is of the pinned weights", observed_from: &["Configured", "Started", "Appended"] },
    Spec { id: "w2-every-way-has-the-same-rules", promised: [true, true], title: "However a fine-tune is deployed, its newest training run made the pinned weights, and passed or was waived", observed_from: &["Configured", "Appended"] },
    Spec { id: "w3-approved-policy", promised: [true, true], title: "A deployment is recorded only under the policy that was approved last", observed_from: &["Configured", "Appended"] },
    Spec { id: "w4-current-evidence-for-a-request", promised: [true, true], title: "While the gateway can read the ledger, it sends a request for a task only to a model whose newest evaluation, at most one refresh ago, passes and is of the pinned weights", observed_from: &["Refreshed", "Routed", "Sent"] },
    Spec { id: "w5-answered-is-recorded", promised: [true, true], title: "A request that was answered has a record", observed_from: &["Appended", "Said"] },
    Spec { id: "w6-unverifiable-never-passes", promised: [true, true], title: "Evidence that is missing, failed, outdated, from the future, or cannot be verified never makes a gate or a deployment pass, nor, as of the gateway's last refresh, a request", observed_from: &["Read", "Appended", "Sent", "Said"] },
    Spec { id: "w7-newer-result-counts", promised: [false, true], title: "When a report is read again, the result of this reading is what counts", observed_from: &["Checked", "Appended", "Said"] },
    Spec { id: "w8-names-what-it-replaced", promised: [false, true], title: "A deployment names the one that was in force when it was recorded", observed_from: &["Appended"] },
    Spec { id: "w9-simulation-stays-apart", promised: [true, true], title: "A simulation never makes a gate without requirements, a deployment or a request pass, and never makes such a gate fail", observed_from: &["Read", "Appended", "Sent", "Said"] },
    Spec { id: "w10-recorded-stays-recorded", promised: [true, true], title: "What was reported as recorded is in the ledger at the end, and each record follows the one before it", observed_from: &["Appended", "Said", "Kept"] },
    Spec { id: "w11-refusal-leaves-nothing", promised: [true, true], title: "A command that did not record says so and leaves no record, and the exit status agrees with the answer", observed_from: &["Appended", "Said"] },
    Spec { id: "w12-no-request-on-lost-evidence", promised: [false, true], title: "While the gateway cannot read the ledger, it sends no request on evidence that is three refreshes old", observed_from: &["Refreshed", "Failed", "Sent"] },
    Spec { id: "w13-refused-is-recorded", promised: [true, false], title: "A request that the policy refused has a record", observed_from: &["Appended", "Said"] },
    Spec { id: "w14-sent-is-recorded", promised: [true, true], title: "A request that was sent to a model has a record, also if nobody got the answer", observed_from: &["Sent", "Appended", "Said", "Killed"] },
    Spec { id: "w15-a-part-is-not-enough", promised: [true, true], title: "An evaluation on a part of the data allows no deployment and no request", observed_from: &["Appended", "Sent"] },
    Spec { id: "w16-compared-with-what-runs", promised: [false, true], title: "A promotion was compared with an evaluation of the weights that the model in use is pinned to", observed_from: &["Configured", "Appended"] },
    Spec { id: "w17-undoes-the-one-it-names", promised: [false, true], title: "A rollback that names a deployment undoes that one or none", observed_from: &["Started", "Appended"] },
    Spec { id: "w18-undoes-what-was-seen", promised: [false, false], title: "A rollback that names none undoes the deployment that its operator saw", observed_from: &["Started", "Appended"] },
];

/// The checks and the measurements of one run.
pub struct Checked {
    pub checks: Vec<Check>,
    pub measurements: Json,
}

/// When and where something was seen.
type Place = (i64, NodeId);

#[derive(Default)]
struct Tally {
    observations: [u64; SPECS.len()],
    violations: [Vec<Classified>; SPECS.len()],
}

impl Tally {
    /// Something was looked at, and `problem` says what is wrong with it.
    fn look(&mut self, check: usize, place: Place, problem: Option<String>) {
        self.observations[check] += 1;
        let Some(message) = problem else {
            return;
        };
        let (tick, node) = place;
        let id = SPECS[check].id;
        self.violations[check].push(Classified {
            tick: Some(tick),
            node: Some(node.to_string()),
            rule: id,
            family: id,
            message: format!("t={tick} {node}: {message}"),
        });
    }
}

/// The files that evidence is bound to.
#[derive(Debug, Clone, Default)]
struct Files {
    data: i64,
    projects: BTreeMap<String, Project>,
}

/// What a program had before it when it read the evidence.
#[derive(Debug, Clone, Default)]
struct View {
    /// The newest record.
    upto: u64,
    /// The earliest and the latest that the clock has shown since the program began and until it read.
    clocks: [i64; 2],
    files: Files,
}

/// A command, as far as the trace has told of it.
#[derive(Default)]
struct Seen {
    line: Option<Command>,
    config: Config,
    /// The earliest and the latest that the clock has shown since it was started.
    shown: [i64; 2],
    /// What was in force under the name of a rollback when it was started.
    in_force: Option<u64>,
    /// The newest record when its check ran.
    checked: u64,
    view: View,
    appended: Vec<u64>,
    /// What the gateway made of a request, when it looked at its evidence, and since when it had that.
    choice: Option<(Choice, i64, i64)>,
    /// The gateway could not refresh its evidence for this request.
    without_refresh: bool,
    /// The request has gone to a model.
    sent: bool,
}

impl Seen {
    fn shows(&mut self, clock: i64) {
        self.shown = [self.shown[0].min(clock), self.shown[1].max(clock)];
    }
}

/// The gateway's configuration, and its evidence by the tick from which it had it.
struct Gateway {
    config: Config,
    views: BTreeMap<i64, View>,
}

struct Books {
    tally: Tally,
    commands: BTreeMap<u64, Seen>,
    records: Vec<Record>,
    config: Config,
    files: Files,
    /// How far the clock is ahead of the ticks.
    ahead: i64,
    gateway: Option<Gateway>,
    /// The evidence of a gateway that is starting.
    starting: BTreeMap<u64, i64>,
    /// The records that programs reported.
    reported: Vec<(u64, u64)>,
    over: i64,
    struck: BTreeSet<usize>,
    deployments: i64,
    refusals: i64,
    sent: i64,
    again: i64,
}

pub fn check(trace: &[TraceEvent<Control>], scenario: &ControlScenario) -> Checked {
    let mut books = Books {
        tally: Tally::default(),
        commands: BTreeMap::new(),
        records: Vec::new(),
        config: scenario.config.clone(),
        files: Files {
            data: 1,
            projects: BTreeMap::new(),
        },
        ahead: 0,
        gateway: None,
        starting: BTreeMap::new(),
        reported: Vec::new(),
        over: 0,
        struck: BTreeSet::new(),
        deployments: 0,
        refusals: 0,
        sent: 0,
        again: 0,
    };
    for event in trace {
        if let TraceEvent::Observed(time, node, note) = event {
            books.follow(note, (time.ticks() as i64, *node));
        }
    }
    let measurements = Json::object([
        // Not 0 if the horizon cut the run. The checks have not seen all of it then.
        (
            "commands_not_over",
            Json::int(scenario.workload.len() as i64 - books.over),
        ),
        // Without NeuralSurgeon's, which the program writes beside its own.
        (
            "records",
            Json::int(
                books
                    .records
                    .iter()
                    .filter(|r| r.source != NEURALSURGEON)
                    .count() as u64,
            ),
        ),
        ("deployments_recorded", Json::int(books.deployments)),
        ("commands_refused", Json::int(books.refusals)),
        ("decisions_made_again", Json::int(books.again)),
        ("requests_sent", Json::int(books.sent)),
        (
            "faults_in_the_file",
            Json::int(scenario.faults.len() as u64),
        ),
        ("faults_that_struck", Json::int(books.struck.len() as u64)),
    ]);
    let Tally {
        observations,
        violations,
    } = books.tally;
    let version = usize::from(scenario.version.repaired());
    let checks = SPECS
        .iter()
        .zip(observations)
        .zip(violations)
        .map(|((spec, observations), violations)| Check {
            id: spec.id,
            kind: match spec.promised[version] {
                true => INVARIANT,
                false => HYPOTHESIS,
            },
            title: spec.title,
            observed_from: spec.observed_from.to_vec(),
            observations,
            violations,
        })
        .collect();
    Checked {
        checks,
        measurements,
    }
}

/// `t/MODEL`, the subject of an evaluation and of a training run.
fn of_the_task(model: &str) -> String {
    format!("{TASK}/{model}")
}

impl Books {
    fn follow(&mut self, note: &Note, place: Place) {
        let clock = place.0 + self.ahead;
        match note {
            Note::Started { command, line } => self.started(*command, line, clock),
            Note::Configured { command, config } => self.seen(*command).config = config.clone(),
            Note::Checked { command, .. } => {
                self.seen(*command).checked = self.newest(|_| true).map_or(0, |r| r.seq);
            }
            Note::Read {
                command,
                step,
                newest,
            } => {
                let files = self.files.clone();
                let seen = self.seen(*command);
                match step {
                    Step::ReadEvaluations => {
                        seen.view.upto = *newest;
                        seen.shows(clock);
                        seen.view.clocks = seen.shown;
                    }
                    Step::CheckInputs => seen.view.files = files,
                    _ => {}
                }
            }
            Note::Failed { command, step } => {
                let reads = [
                    Step::ReadEvaluations,
                    Step::CheckInputs,
                    Step::ReadDeployments,
                ];
                if reads.contains(step) {
                    self.seen(*command).without_refresh = true;
                }
            }
            Note::Appended { command, record } => self.appended(*command, record, place),
            Note::Again { .. } => self.again += 1,
            Note::Refreshed { command } => {
                let view = self.seen(*command).view.clone();
                match &mut self.gateway {
                    Some(gateway)
                        if !matches!(self.commands[command].line, Some(Command::Serve)) =>
                    {
                        gateway.views.insert(place.0, view);
                    }
                    _ => {
                        self.starting.insert(*command, place.0);
                    }
                }
            }
            Note::Routed {
                command,
                choice,
                looked,
                refreshed,
            } => self.seen(*command).choice = Some((choice.clone(), *looked, *refreshed)),
            Note::Sent { command, .. } => self.sent(*command, place),
            Note::Said {
                command,
                answer,
                code,
            } => self.said(*command, answer, *code, place),
            Note::Killed { commands, gateway } => {
                self.over += commands.len() as i64;
                for command in commands {
                    self.request_over(*command, place);
                }
                if *gateway {
                    self.gateway = None;
                }
            }
            Note::Struck { fault } => {
                self.struck.insert(*fault);
            }
            Note::Ledger { .. } => {}
            Note::Clock { ahead } => {
                // Between two jumps a clock only goes forward, so these are its turning points.
                for seen in self.commands.values_mut() {
                    seen.shows(clock);
                    seen.shows(place.0 + *ahead);
                }
                self.ahead = *ahead;
            }
            Note::Kept { records, intact } => self.kept(records, *intact, place),
        }
    }

    fn seen(&mut self, command: u64) -> &mut Seen {
        self.commands.entry(command).or_default()
    }

    /// The newest record of a kind, whoever made it.
    fn newest(&self, like: impl Fn(&Record) -> bool) -> Option<&Record> {
        self.records.iter().rev().find(|r| like(r))
    }

    fn started(&mut self, command: u64, line: &Command, clock: i64) {
        let in_force = match line {
            Command::Rollback { alias, .. } => in_force(&self.records, alias).map(|r| r.seq),
            _ => None,
        };
        let seen = self.seen(command);
        seen.line = Some(line.clone());
        seen.shown = [clock; 2];
        seen.in_force = in_force;
        if let Command::Change(change) = line {
            self.over += 1;
            match change.clone() {
                Change::Config(config) => self.config = config,
                Change::Data(version) => self.files.data = version,
                Change::Project { name, now } => {
                    self.files.projects.insert(name, now);
                }
            }
        }
    }

    fn appended(&mut self, command: u64, record: &Record, place: Place) {
        if record.kind == DEPLOYMENT {
            self.deployed(command, record, place);
        }
        self.records.push(record.clone());
        self.seen(command).appended.push(record.seq);
    }

    /// `w1`, `w2`, `w3`, `w8` and what the evaluation is worth, before the record is in the books.
    fn deployed(&mut self, command: u64, record: &Record, place: Place) {
        self.deployments += 1;
        let Detail::Deployment(d) = &record.detail else {
            return;
        };
        let seen = &self.commands[&command];
        let config = seen.config.clone();
        let subject = of_the_task(&d.model);
        let now = View {
            upto: record.seq,
            clocks: [place.0 + self.ahead; 2],
            files: self.files.clone(),
        };
        let pinned = |model: &str| config.models.get(model).and_then(|e| e.weights.clone());
        let name = format!("deployment #{} of {}", record.seq, d.model);

        let newest = self.newest(|r| r.kind == EVALUATION && r.subject == subject);
        let bad = match newest {
            None => Some("has no evaluation".to_string()),
            Some(e) => worthless(e, &now, config.max_age)
                .or_else(|| other_weights(e, pinned(&d.model)))
                .map(|why| format!("was recorded when its newest evaluation #{} {why}", e.seq)),
        };
        let w1 = bad.map(|why| format!("{name} {why}"));

        let is_fine_tune = config
            .models
            .get(&d.model)
            .is_some_and(|e| e.base.is_some());
        let w2 = is_fine_tune.then(|| {
            let run = self.newest(|r| r.kind == TRAINING && r.subject == subject);
            let waived = run.is_some_and(|r| self.waived(command, r.seq));
            training_problem(run, pinned(&d.model), waived).map(|why| format!("{name} {why}"))
        });

        let w3 = match self.newest(|r| r.kind == APPROVAL).map(|r| &r.detail) {
            // How old evidence may be is a setting beside the policy.
            Some(Detail::Approval(approved)) if approved.models == config.models => None,
            Some(_) => Some(format!(
                "{name} follows a policy that is not the approved one"
            )),
            None => Some(format!("{name} follows a policy that nobody approved")),
        };

        let replaced = in_force(&self.records, &record.subject).map(|r| r.seq);
        let named = d.previous.as_ref().map(|(_, seq)| *seq);
        let number = |seq: Option<u64>| seq.map_or("none".into(), |s| format!("#{s}"));
        let w8 = (named != replaced).then(|| {
            format!(
                "{name} says that it replaces {} but {} was in force",
                number(named),
                number(replaced)
            )
        });

        let view = seen.view.clone();
        let used = d.evaluation.and_then(|seq| self.record(seq)).cloned();
        let w16 = d.against.map(|seq| {
            let model = d.previous.as_ref().map_or("", |(model, _)| model);
            let against = self.record(seq);
            let problem = against.and_then(|e| other_weights(e, pinned(model)));
            problem.map(|why| format!("{name} was compared with evaluation #{seq}, which {why}"))
        });
        let undoes = match &seen.line {
            Some(Command::Rollback { saw, names, .. }) => {
                let meant = match saw {
                    Some(command) => self.deployment_of(*command),
                    None => seen.in_force,
                };
                let other = (d.rollback_of != meant).then(|| {
                    format!(
                        "{name} undoes {} and its operator meant {}",
                        number(d.rollback_of),
                        number(meant)
                    )
                });
                match (names, meant) {
                    (true, _) => Some((W17, other)),
                    (false, Some(_)) => Some((W18, other)),
                    // The command that the operator remembers recorded nothing: they saw no deployment.
                    (false, None) => None,
                }
            }
            _ => None,
        };

        self.tally.look(W1, place, w1);
        if let Some(problem) = w2 {
            self.tally.look(W2, place, problem);
        }
        self.tally.look(W3, place, w3);
        self.tally.look(W8, place, w8);
        self.evaluated(&name, used.as_ref(), &view, config.max_age, place);
        if let Some(problem) = w16 {
            self.tally.look(W16, place, problem);
        }
        if let Some((check, problem)) = undoes {
            self.tally.look(check, place, problem);
        }
    }

    fn record(&self, seq: u64) -> Option<&Record> {
        self.records.iter().find(|r| r.seq == seq)
    }

    /// The deployment that this command recorded.
    fn deployment_of(&self, command: u64) -> Option<u64> {
        let appended = &self.commands.get(&command)?.appended;
        let is_one = |seq: &&u64| self.record(**seq).is_some_and(|r| r.kind == DEPLOYMENT);
        appended.iter().find(is_one).copied()
    }

    /// Whether somebody waived the warnings of this training run for this deployment: with the command, or, for a
    /// rollback, with an earlier deployment under this name.
    fn waived(&self, command: u64, run: u64) -> bool {
        match &self.commands[&command].line {
            Some(Command::Deploy { waive, .. } | Command::Promote { waive, .. }) => *waive,
            Some(Command::Rollback { alias, .. }) => self.records.iter().any(|r| {
                let Detail::Deployment(d) = &r.detail else {
                    return false;
                };
                r.subject == *alias && d.training == Some((run, true))
            }),
            _ => false,
        }
    }

    /// `w6`, `w9` and `w15` for the evaluation that a deployment or a request rests on.
    fn evaluated(
        &mut self,
        what: &str,
        evaluation: Option<&Record>,
        view: &View,
        max_age: Option<i64>,
        place: Place,
    ) {
        let Some(e) = evaluation else {
            let w6 = Some(format!("{what} rests on no evaluation"));
            return self.tally.look(W6, place, w6);
        };
        let rests = format!("{what} rests on evaluation #{}, which", e.seq);
        let w6 = worthless(e, view, max_age).map(|why| format!("{rests} {why}"));
        self.tally.look(W6, place, w6);
        let w9 = is_simulation(e).then(|| format!("{rests} is a simulation"));
        self.tally.look(W9, place, w9);
        let part = matches!(e.detail, Detail::Evaluation { part: true, .. });
        let w15 = part.then(|| format!("{rests} measured only a part of the data"));
        self.tally.look(W15, place, w15);
    }

    /// A request goes to a model.
    fn sent(&mut self, command: u64, place: Place) {
        self.sent += 1;
        self.seen(command).sent = true;
        let what = format!("request {command}");
        let seen = &self.commands[&command];
        let (Some((Choice::Model { model, evaluation }, looked, refreshed)), Some(gateway)) =
            (seen.choice.clone(), &self.gateway)
        else {
            return;
        };
        let age = looked - refreshed;
        let without_refresh = seen.without_refresh;
        if without_refresh {
            let w12 = (age >= REFRESH * MISSED_REFRESHES)
                .then(|| format!("{what} was sent on evidence that was {age} ticks old"));
            self.tally.look(W12, place, w12);
        }
        let Some(seq) = evaluation else {
            // It named no task, and the policy asks for no evaluation then.
            return;
        };
        let Some(view) = gateway.views.get(&refreshed).cloned() else {
            let w4 = Some(format!("{what} was sent on evidence that nobody read"));
            return self.tally.look(W4, place, w4);
        };
        let config = gateway.config.clone();
        let used = self.record(seq).cloned();
        if !without_refresh {
            let subject = of_the_task(&model);
            let newest =
                self.newest(|r| r.kind == EVALUATION && r.subject == subject && r.seq <= view.upto);
            let pinned = config.models.get(&model).and_then(|e| e.weights.clone());
            let w4 = match newest {
                _ if age >= REFRESH => Some(format!("rests on evidence that is {age} ticks old")),
                None => Some(format!("went to {model}, which has no evaluation")),
                Some(e) if e.seq != seq => Some(format!(
                    "rests on evaluation #{seq}, but #{} is newer",
                    e.seq
                )),
                Some(e) if e.status != Some(Status::Pass) => {
                    Some(format!("rests on evaluation #{seq}, which does not pass"))
                }
                Some(e) => other_weights(e, pinned)
                    .map(|why| format!("rests on evaluation #{seq}, which {why}")),
            };
            let w4 = w4.map(|why| format!("{what} {why}"));
            self.tally.look(W4, place, w4);
        }
        self.evaluated(&what, used.as_ref(), &view, config.max_age, place);
    }

    /// `w14`, once nothing more can be written for a request.
    fn request_over(&mut self, command: u64, place: Place) {
        if self.commands.get(&command).is_some_and(|seen| seen.sent) {
            let recorded = self.requests(command).next().is_some();
            let w14 = (!recorded).then(|| format!("request {command} was sent without a record"));
            self.tally.look(W14, place, w14);
        }
    }

    /// The records of a request to the gateway, and whether each says that it was refused.
    fn requests(&self, of: u64) -> impl Iterator<Item = bool> + '_ {
        self.records.iter().filter_map(move |r| match r.detail {
            Detail::Request { command, refused } if command == of => Some(refused),
            _ => None,
        })
    }

    fn said(&mut self, command: u64, answer: &Answer, code: i64, place: Place) {
        self.over += 1;
        self.request_over(command, place);
        let Some(line) = self.seen(command).line.clone() else {
            return;
        };
        let appended = self.commands[&command].appended.clone();
        match answer {
            Answer::Served(_) => {
                let recorded = self.requests(command).any(|refused| !refused);
                let w5 =
                    (!recorded).then(|| format!("request {command} was answered without a record"));
                self.tally.look(W5, place, w5);
            }
            Answer::Denied => {
                let recorded = self.requests(command).any(|refused| refused);
                let w13 =
                    (!recorded).then(|| format!("request {command} was refused without a record"));
                self.tally.look(W13, place, w13);
            }
            Answer::Verdict(verdict) => self.gate(command, &line, *verdict, place),
            Answer::Serving => {
                if let Some(refreshed) = self.starting.remove(&command) {
                    let seen = &self.commands[&command];
                    self.gateway = Some(Gateway {
                        config: seen.config.clone(),
                        views: BTreeMap::from([(refreshed, seen.view.clone())]),
                    });
                }
            }
            Answer::Refused(_) => self.refusals += 1,
            _ => {}
        }
        if let Answer::Recorded(seq, _) | Answer::Already(seq) = answer {
            self.reported.push((command, *seq));
            if let Command::Read { result, .. } = &line {
                let w7 = self.counts(command, *seq, *result);
                self.tally.look(W7, place, w7);
            }
        }
        if !matches!(line, Command::Ask { .. }) {
            let appended: Vec<u64> = appended
                .into_iter()
                .filter(|seq| self.record(*seq).is_none_or(|r| r.source != NEURALSURGEON))
                .collect();
            let records: &[u64] = match answer {
                Answer::Recorded(seq, _) => &[*seq],
                _ => &[],
            };
            let w11 = (appended != records).then(|| {
                format!(
                    "command {command} said {answer} and left {} records",
                    appended.len()
                )
            });
            self.tally.look(W11, place, w11);
        }
        let right = agrees(&line, answer);
        let w11 = (code != right)
            .then(|| format!("command {command} said {answer} with {code} instead of {right}"));
        self.tally.look(W11, place, w11);
    }

    /// `w7`: whether the record of a reading has its result and was the newest one.
    fn counts(&self, command: u64, seq: u64, result: Status) -> Option<String> {
        let record = self.record(seq)?;
        let key = (&record.source, &record.subject, record.kind);
        let checked = self.commands[&command].checked;
        // One that came after the check is another reading's, and may rightly count instead.
        let newer = self
            .records
            .iter()
            .find(|r| (&r.source, &r.subject, r.kind) == key && r.seq > seq && r.seq <= checked);
        match (record.status, newer) {
            (Some(status), _) if status != result => Some(format!(
                "command {command} found {result} and the ledger keeps {status} in #{seq}"
            )),
            (_, Some(newer)) => Some(format!(
                "command {command} found {result} again as in #{seq}, but #{} counts",
                newer.seq
            )),
            _ => None,
        }
    }

    /// `w6` and `w9` for a gate.
    fn gate(&mut self, command: u64, line: &Command, verdict: Status, place: Place) {
        let Command::Gate { requires } = line else {
            return;
        };
        let seen = &self.commands[&command];
        let (view, max_age) = (seen.view.clone(), seen.config.max_age);
        // The newest of each source, subject and kind that is evidence.
        let mut newest: BTreeMap<(&String, &String, &str), &Record> = BTreeMap::new();
        let evidence = |r: &&Record| r.seq <= view.upto && r.status.is_some();
        for r in self.records.iter().filter(evidence) {
            newest.insert((&r.source, &r.subject, r.kind), r);
        }
        let (simulations, operational): (Vec<&Record>, Vec<&Record>) =
            newest.values().copied().partition(|r| is_simulation(r));
        if verdict != Status::Pass {
            // Which clock it looked at does not matter for evidence that is good with both.
            let good = |r: &&Record| {
                view.clocks.iter().all(|clock| {
                    let view = View {
                        clocks: [*clock; 2],
                        ..view.clone()
                    };
                    worthless(r, &view, max_age).is_none()
                })
            };
            let valid = simulations.iter().all(|r| r.claim == Claim::Valid);
            if requires.is_empty() && !simulations.is_empty() && valid {
                // Nothing at all is inconclusive, and so is what is too old; only a failure is one.
                let alone = match verdict {
                    Status::Fail => operational.iter().all(|r| r.status != Some(Status::Fail)),
                    _ => !operational.is_empty() && operational.iter().all(good),
                };
                let w9 = alone
                    .then(|| format!("command {command} said {verdict} for its simulations alone"));
                self.tally.look(W9, place, w9);
            }
            return;
        }
        let asked = |requirement: &String, r: &Record| {
            *requirement == r.source || *requirement == format!("{}/{}", r.source, r.subject)
        };
        let mut problems = Vec::new();
        let mut groups: Vec<(String, Vec<&Record>)> = Vec::new();
        if requires.is_empty() {
            let operational = newest.values().filter(|r| r.claim != Claim::Valid);
            groups.push(("the gate".into(), operational.copied().collect()));
        }
        for requirement in requires {
            let named = newest.values().filter(|r| asked(requirement, r));
            groups.push((requirement.clone(), named.copied().collect()));
        }
        for (name, records) in &groups {
            if records.is_empty() {
                problems.push(format!("{name} has no evidence"));
            }
            for r in records {
                let why = worthless(r, &view, max_age);
                problems.extend(why.map(|why| format!("#{} {why}", r.seq)));
            }
        }
        let w6 = problems
            .first()
            .map(|why| format!("command {command} said pass although {why}"));
        let alone = requires.is_empty() && operational.is_empty();
        let count = simulations.len();
        let w9 = (count > 0).then(|| {
            alone.then(|| format!("command {command} said pass on {count} simulations alone"))
        });
        self.tally.look(W6, place, w6);
        if let Some(problem) = w9 {
            self.tally.look(W9, place, problem);
        }
    }

    fn kept(&mut self, records: &[u64], intact: bool, place: Place) {
        for (command, seq) in std::mem::take(&mut self.reported) {
            let there = records.contains(&seq) && self.record(seq).is_some();
            let w10 =
                (!there).then(|| format!("command {command} reported #{seq}, which is not there"));
            self.tally.look(W10, place, w10);
        }
        let all: Vec<u64> = self.records.iter().map(|r| r.seq).collect();
        let w10 = match intact {
            false => Some("a record does not follow the one before it".to_string()),
            true if records != all => Some(format!(
                "the ledger has {} records, and {} were appended",
                records.len(),
                all.len()
            )),
            true => None,
        };
        self.tally.look(W10, place, w10);
    }
}

/// Whether a record says in any way that it is a simulation: by what it claims, by who made it, or by its subject.
fn is_simulation(r: &Record) -> bool {
    r.claim != Claim::No || r.source == CHRONOS || r.subject.starts_with(SIMULATION)
}

/// Why a record cannot count as a pass for someone who saw this, if it cannot.
fn worthless(r: &Record, view: &View, max_age: Option<i64>) -> Option<String> {
    if r.status != Some(Status::Pass) {
        return Some("does not pass".into());
    }
    if is_simulation(r) && r.claim != Claim::Valid {
        return Some("claims to be a simulation and is none".into());
    }
    if let Some(max) = max_age {
        // The program may have looked at the clock at any moment until then.
        if view.clocks.iter().all(|clock| clock - r.at > max) {
            return Some("is too old".into());
        }
        if view.clocks.iter().all(|clock| r.at - clock > CLOCK_SKEW) {
            return Some("is from the future".into());
        }
    }
    if let Detail::Evaluation {
        data: Some(data), ..
    } = r.detail
    {
        if data != view.files.data {
            return Some(format!("was made with data {data}"));
        }
    }
    match r.binding {
        Binding::Nothing => None,
        Binding::Wrong => Some("is bound to something that nobody can read".into()),
        Binding::Commit => {
            let now = view.files.projects.get(&r.subject);
            match now {
                Some(p) if !p.readable => Some("is about a commit that cannot be checked".into()),
                // A project that nobody has changed is at its first commit.
                now if now.map_or(1, |p| p.commit) != r.commit => {
                    Some(format!("is about commit {}", r.commit))
                }
                _ => None,
            }
        }
    }
}

fn other_weights(e: &Record, pinned: Option<String>) -> Option<String> {
    let Detail::Evaluation { weights, .. } = &e.detail else {
        return Some("is no evaluation".into());
    };
    let pinned = pinned?;
    (weights.as_ref() != Some(&pinned)).then(|| format!("is not of the pinned weights {pinned}"))
}

/// Why a fine-tune may not be deployed, if it may not. `waived`: somebody waived the warnings of the run.
fn training_problem(run: Option<&Record>, pinned: Option<String>, waived: bool) -> Option<String> {
    let Some(run) = run else {
        return Some("has no training run".into());
    };
    let Detail::Training { weights, warned } = &run.detail else {
        return Some("has no training run".into());
    };
    let seq = run.seq;
    if pinned.as_ref() != Some(weights) {
        return Some(format!(
            "has the training run #{seq}, which made other weights"
        ));
    }
    let fine = run.status == Some(Status::Pass) || (*warned && waived);
    (!fine).then(|| format!("has the training run #{seq}, which did not pass"))
}

/// The status that belongs to an answer: `docs/ARCHITECTURE.md` §7 for a program, `docs/CONTROL_API.md` for the control
/// API, and `docs/THREAT_MODEL.md` for the gateway.
fn agrees(line: &Command, answer: &Answer) -> i64 {
    if line.by_api() {
        return match answer {
            Answer::Recorded(..) => 201,
            Answer::Unchanged => 200,
            Answer::Refused(Reason::NotDeployed) => 404,
            Answer::Refused(_) => 409,
            _ => 500,
        };
    }
    match answer {
        Answer::Verdict(Status::Fail) | Answer::Recorded(_, Some(Status::Fail)) => 1,
        Answer::Verdict(Status::Inconclusive) | Answer::Recorded(_, Some(Status::Inconclusive)) => {
            3
        }
        Answer::Recorded(..)
        | Answer::Already(_)
        | Answer::Unchanged
        | Answer::Serving
        | Answer::Verdict(Status::Pass)
        | Answer::Unreachable => 0,
        // A name that nobody has deployed is an error to `rollback`, and a refusal to `promote`.
        Answer::Refused(Reason::NotDeployed) if matches!(line, Command::Rollback { .. }) => 2,
        Answer::Refused(_) => 1,
        Answer::Error => 2,
        Answer::Served(_) => 200,
        Answer::Denied => 403,
        Answer::BadRequest => 400,
        Answer::NoEvidence | Answer::NoRecord => 503,
    }
}
