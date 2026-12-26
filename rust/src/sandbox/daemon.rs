//! One host: its broker daemon, which works on several commands at once, one [`Step`] at a time each, in the order of
//! `session.rs`, `server.rs`, `revocation.rs`, `lease.rs`, `fence.rs` and `approvals.rs`; and what outlives the daemon,
//! which is the record files, the audit log and, on macOS, the sandboxes. Also what the scheduler believes.

mod over;

use super::{
    Body, Command, End, Ender, Note, Repair, Reply, Row, SandboxAuthority, Scope, Start, Step,
    CANCELLED, LEASE_CHECK, LEASE_EXPIRED, MAX_LEASE, REFUSED_CAPABILITY, REFUSED_EXPIRED,
    REFUSED_LAUNCH, REFUSED_LEASE, REFUSED_POLICY, REFUSED_REVOKED, REFUSED_SUPERSEDED,
    REFUSED_UNAVAILABLE, REVOKED, SIGNALLED, SLOT_WAIT, SUCCEEDED, SUPERSEDED, UNAVAILABLE,
};
use crate::core::NodeId;
use crate::error::{state, Result};
use crate::network::{Message, NodeBehavior, NodeContext};
use over::{Made, Term, Terms, CALL, ENFORCE, SERVE};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

type Context<'a, 'b> = &'a mut NodeContext<'b, SandboxAuthority>;

/// The timers of a command: its next step, its sandbox's own end, and the scheduler's wait before it is sent.
const TASK: &str = "task-";
const WORK: &str = "work-";
const SEND: &str = "send-";

/// A fault that strikes the first command to reach the step from tick `at` on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Strike {
    pub at: i64,
    pub step: Step,
    pub what: Blow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blow {
    Kill {
        after: bool,
    },
    Pause {
        ticks: i64,
    },
    Slow {
        ticks: i64,
    },
    /// Only the caller of a start, with its CLI; the daemon goes on.
    CallerDies,
}

/// What every host of a run shares.
#[derive(Debug, Clone)]
pub struct Setup {
    /// A step takes one tick and up to this many more, drawn for each.
    pub jitter: i64,
    /// Linux: `--die-with-parent`. macOS has nothing like it.
    pub dies_with_daemon: bool,
    /// The commit has what `daemon/over.rs` models.
    pub company: bool,
    /// The commit tells of a claimed fence in a step of its own.
    pub tells_fence: bool,
    /// A start of this commit begins to watch in a step of its own, before it is admitted.
    pub watches_first: bool,
    /// Sandbox's repairs that this run has.
    pub repairs: BTreeSet<Repair>,
    pub commands: Rc<Vec<Command>>,
}

/// What the scheduler believes about the leases it gave, by host and starting command.
#[derive(Debug, Default)]
pub struct Scheduler {
    /// What it adds to a lease's end before it hands over: clock skew and teardown.
    margin: i64,
    /// It counts a renewal it asked for as granted, whatever it hears.
    counts_asked: bool,
    leases: BTreeMap<(NodeId, u64), (u64, i64)>,
}

impl Scheduler {
    pub fn new(margin: i64, counts_asked: bool) -> Scheduler {
        Scheduler {
            margin,
            counts_asked,
            leases: BTreeMap::new(),
        }
    }

    /// When every lease on another host is over, as far as it knows.
    fn free_at(&self, host: NodeId) -> Option<i64> {
        let others = self.leases.iter().filter(|((h, _), _)| *h != host);
        others.map(|(_, (_, until))| until + self.margin).max()
    }

    fn extend(&mut self, host: NodeId, fence: u64, until: i64) {
        for ((h, _), (f, end)) in &mut self.leases {
            if *h == host && *f == fence {
                *end = until.max(*end);
            }
        }
    }
}

/// A command the daemon works on.
#[derive(Debug, Clone)]
struct Task {
    next: Step,
    sent_at: i64,
    /// Decided for a start that was refused or has ended.
    end: Option<End>,
    /// The session's loop was told to look at the revocations.
    signalled: bool,
    /// The caller has heard the session's id.
    known: bool,
    waiting_since: Option<i64>,
    /// Not before this tick, because a fault holds it up.
    held_until: i64,
    /// When the daemon read its clock for a revocation.
    asked_at: i64,
    asked_tick: i64,
    /// A revocation's or a renewed lease's end, by the host's clock.
    until: i64,
    reply: Reply,
    run: u64,
    /// How much the daemon had noted when this start began to watch: at its admission, before `5cf2305`.
    watches_from: usize,
    /// When that was, in ticks and by the host's clock.
    began: (i64, i64),
    /// This revocation is writing its file, since `gate-before-file`.
    writes: bool,
    /// When its outputs will be read, once that has begun.
    reading_until: Option<i64>,
}

#[derive(Debug, Clone, Copy)]
struct Lease {
    run: u64,
    fence: u64,
    until: i64,
}

/// What a daemon loses when it dies.
#[derive(Debug, Default)]
struct Memory {
    tasks: BTreeMap<u64, Task>,
    lease: Option<Lease>,
    /// The sessions an approval can be granted into.
    sessions: BTreeSet<u64>,
    pending: BTreeSet<u64>,
    /// `Slots`: the sessions of the workload, from a start's admission to its teardown, and those of its MCP servers.
    slots: BTreeSet<(u64, bool)>,
    revoking: bool,
    revoking_capability: bool,
    granting: bool,
    /// Revocations on record that are not in their file, `UNFILED` in the source.
    unfiled: Vec<(Scope, i64)>,
    unfiled_capabilities: BTreeSet<String>,
    /// What this daemon noted for the attempts that were there: every revocation it put on record, and more.
    made: Vec<Made>,
    /// What the enforcing thread knows, by the command that started the session.
    terms: BTreeMap<u64, Terms>,
    /// `OneStep`: a revocation or a claimed fence holds the gate alone, results and grants hold it together.
    gate_alone: bool,
    gate_shared: BTreeSet<u64>,
    /// `FenceFileFirst`: a start has the lock of `fences.json`, from its look at it until its fence is told.
    claiming: bool,
}

pub struct Host {
    setup: Setup,
    scheduler: Rc<RefCell<Scheduler>>,
    strikes: Vec<Strike>,
    memory: Option<Memory>,
    /// The sandboxes that run, by the command that started them.
    sandboxes: BTreeSet<u64>,
    /// The MCP servers that run, by the attempt they work for, and those with a call under way.
    servers: BTreeSet<u64>,
    calls: BTreeSet<u64>,
    /// The attempts whose MCP server is being started: the daemon asked whether they are over.
    starting: BTreeSet<u64>,
    /// The starts whose caller died, and when.
    gone: BTreeMap<u64, i64>,
    /// `session-revocations.json`: what is revoked, and until when.
    revocations: Vec<(Scope, i64)>,
    /// Every revocation on the audit log.
    recorded: Vec<(Scope, i64)>,
    /// The revoked ones in `capabilities.json`.
    capabilities: BTreeSet<String>,
    /// `fences.json`. A fence is held for 7 days, longer than any run.
    fence: Option<u64>,
    policy: u64,
    clock: i64,
    log_writable: bool,
    records_writable: bool,
    lose_answer: bool,
    paused_until: i64,
}

/// What a command does after a step.
enum Then {
    /// The next step, after the time one takes.
    Go(Step),
    /// The next step after this many ticks, or the same one again.
    In(Step, i64),
    Done,
}

impl Host {
    pub fn new(setup: Setup, scheduler: Rc<RefCell<Scheduler>>, strikes: Vec<Strike>) -> Host {
        Host {
            setup,
            scheduler,
            strikes,
            memory: None,
            sandboxes: BTreeSet::new(),
            servers: BTreeSet::new(),
            calls: BTreeSet::new(),
            starting: BTreeSet::new(),
            gone: BTreeMap::new(),
            revocations: Vec::new(),
            recorded: Vec::new(),
            capabilities: BTreeSet::new(),
            fence: None,
            policy: 1,
            clock: 0,
            log_writable: true,
            records_writable: true,
            lose_answer: false,
            paused_until: 0,
        }
    }

    fn has(&self, repair: Repair) -> bool {
        self.setup.repairs.contains(&repair)
    }

    fn line(&self, command: u64) -> Command {
        self.setup.commands[command as usize - 1].clone()
    }

    fn start_of(&self, command: u64) -> Start {
        let line = &self.setup.commands[command as usize - 1];
        line.start().expect("a run is a start").clone()
    }

    /// By its scope, `revocation::is_revoked`.
    fn revoked_by_scope(&self, start: &Start, host_now: i64) -> bool {
        let covers = |(scope, until): &(Scope, i64)| *until > host_now && scope.covers(start);
        let unfiled = self.memory.iter().flat_map(|m| &m.unfiled);
        self.revocations.iter().chain(unfiled).any(covers)
    }

    fn revoked_capability(&self, start: &Start) -> bool {
        let unfiled = |c: &String| {
            let memory = self.memory.as_ref();
            memory.is_some_and(|m| m.unfiled_capabilities.contains(c))
        };
        let revoked = |c: &String| self.capabilities.contains(c) || unfiled(c);
        start.capability.as_ref().is_some_and(revoked)
    }

    fn superseded(&self, start: &Start) -> bool {
        self.fence
            .is_some_and(|mark| start.fence.is_none_or(|own| mark > own))
    }

    /// `Watch::saw`: revoked since the attempt began to watch, whether or not that is still in force.
    fn saw(&self, start: &Start, task: &Task) -> bool {
        let made = self.memory.as_ref().map_or(&[][..], |m| &m.made);
        let revoked = |m: &Made| self.revokes(m, start, task.began);
        self.has(Repair::Watch) && made[task.watches_from..].iter().any(revoked)
    }

    fn revoked_now(&self, start: &Start, task: &Task, host_now: i64) -> bool {
        self.saw(start, task)
            || self.revoked_capability(start)
            || self.revoked_by_scope(start, host_now)
            || self.superseded(start)
    }

    /// The daemon's memory; only called while it runs.
    fn memory(&mut self) -> &mut Memory {
        self.memory.as_mut().expect("the daemon runs")
    }

    fn arm(&self, context: Context<'_, '_>, command: u64, ticks: i64) -> Result<()> {
        context.start_timer(&format!("{TASK}{command}"), ticks)
    }

    fn a_step(&self, context: Context<'_, '_>) -> Result<i64> {
        Ok(1 + match self.setup.jitter {
            0 => 0,
            jitter => context.draw(jitter + 1)?,
        })
    }

    /// The caller sends the command; the CLI starts a daemon if none runs.
    fn send(&mut self, context: Context<'_, '_>, command: u64) -> Result<()> {
        let now = context.now()?.ticks() as i64;
        let here = context.self_id();
        let line = self.line(command);
        if line.start().is_some_and(|s| s.hand_over) {
            let free = self.scheduler.borrow().free_at(here);
            if let Some(free) = free.filter(|free| *free > now) {
                return context.start_timer(&format!("{SEND}{command}"), free - now);
            }
        }
        context.observe(Note::Sent {
            command,
            line: line.clone(),
        });
        let shared = Rc::clone(&self.scheduler);
        let mut scheduler = shared.borrow_mut();
        let first = match &line {
            Command::Start(start) => {
                if let (Some(fence), Some(lease)) = (start.fence, start.lease) {
                    let until = now + lease;
                    scheduler.leases.insert((here, command), (fence, until));
                }
                match self.setup.watches_first {
                    true => Step::Watch,
                    false => Step::Admit,
                }
            }
            Command::Revoke { .. } => Step::ReadBook,
            Command::Renew { fence, ttl } => {
                if scheduler.counts_asked {
                    scheduler.extend(here, *fence, now + ttl);
                }
                match self.has(Repair::RowBeforeLease) {
                    true => Step::OfferLease,
                    false => Step::ExtendLease,
                }
            }
            Command::Grant { .. } => Step::CheckGrant,
            // No command to the daemon: the policy file, and the attempt's own request.
            Command::Policy { version } => {
                self.policy = *version;
                return Ok(());
            }
            Command::Ask { attempt } => {
                let run = match self.setup.company {
                    true => self.asking(attempt),
                    false => self.session_of(attempt),
                };
                if let Some(run) = run {
                    self.memory().pending.insert(run);
                }
                return Ok(());
            }
        };
        drop(scheduler);
        if self.memory.is_none() {
            context.observe(Note::DaemonStarted);
            self.memory = Some(Memory::default());
            if self.has(Repair::ReadTheLog) {
                self.recover();
            }
            if self.has(Repair::StartSweep) {
                self.end_all(context, Ender::StartSweep)?;
            }
        }
        let task = Task {
            next: first,
            sent_at: now,
            end: None,
            signalled: false,
            known: false,
            waiting_since: None,
            held_until: 0,
            asked_at: 0,
            asked_tick: 0,
            until: 0,
            reply: Reply::Ok,
            run: 0,
            watches_from: 0,
            began: (0, 0),
            writes: false,
            reading_until: None,
        };
        self.memory().tasks.insert(command, task);
        let ticks = self.a_step(context)?;
        self.arm(context, command, ticks)
    }

    /// `revocation::recover` and `delegation::recover`, before the daemon admits anything.
    fn recover(&mut self) {
        for (scope, until) in self.recorded.clone() {
            let in_file = match &scope {
                Scope::Capability(name) => self.capabilities.contains(name),
                _ => self.revocations.contains(&(scope.clone(), until)),
            };
            if !in_file {
                self.unfile(scope, until);
            }
        }
        if self.records_writable {
            self.file(true);
            self.file(false);
        }
    }

    /// In force from the daemon's memory.
    fn unfile(&mut self, scope: Scope, until: i64) {
        match scope {
            Scope::Capability(name) => {
                self.memory().unfiled_capabilities.insert(name);
            }
            _ => self.memory().unfiled.push((scope, until)),
        }
    }

    /// One of the two files is replaced, with what was only in memory.
    fn file(&mut self, capability: bool) {
        match capability {
            true => {
                let names = std::mem::take(&mut self.memory().unfiled_capabilities);
                self.capabilities.extend(names);
            }
            false => {
                let revocations = std::mem::take(&mut self.memory().unfiled);
                self.revocations.extend(revocations);
            }
        }
    }

    /// `revocation::revoking`: true if the command has the gate for itself now, or needs none.
    fn alone(&mut self) -> bool {
        let one_step = self.has(Repair::OneStep);
        let memory = self.memory();
        let free = !memory.gate_alone && memory.gate_shared.is_empty();
        memory.gate_alone |= one_step && free;
        free || !one_step
    }

    /// `revocation::deciding`: true if the command shares the gate now, or needs none.
    fn shared(&mut self, command: u64) -> bool {
        let one_step = self.has(Repair::OneStep);
        let memory = self.memory();
        let free = !memory.gate_alone;
        if one_step && free {
            memory.gate_shared.insert(command);
        }
        free || !one_step
    }

    /// The newest registered session of an attempt.
    fn session_of(&self, attempt: &str) -> Option<u64> {
        let sessions = &self.memory.as_ref()?.sessions;
        let own = |run: &&u64| self.start_of(**run).attempt == attempt;
        sessions.iter().rev().find(own).copied()
    }

    /// Every sandbox, and every MCP server's.
    fn end_all(&mut self, context: Context<'_, '_>, by: Ender) -> Result<()> {
        for run in self.sandboxes.clone() {
            self.end(context, run, by)?;
        }
        for run in self.servers.clone() {
            self.end_server(context, run, by)?;
        }
        Ok(())
    }

    /// `SIGKILL` for the daemon. Its callers lose their connections.
    fn die(&mut self, context: Context<'_, '_>) -> Result<()> {
        let memory = self.memory.take().expect("the daemon runs");
        self.paused_until = 0;
        if self.setup.company {
            context.cancel_timer(ENFORCE)?;
            for run in memory.terms.keys() {
                context.cancel_timer(&format!("{SERVE}{run}"))?;
            }
            self.starting.clear();
        }
        if self.setup.dies_with_daemon {
            self.end_all(context, Ender::DaemonsDeath)?;
        }
        for (command, task) in memory.tasks {
            context.cancel_timer(&format!("{TASK}{command}"))?;
            let is_start = self.line(command).start().is_some();
            // Without the session's id the CLI cannot find what is left of it.
            let heard = !self.gone.contains_key(&command);
            if is_start && task.known && heard && self.has(Repair::CliSweep) {
                self.end(context, command, Ender::CliSweep)?;
            }
            let reply = if is_start {
                Reply::End(UNAVAILABLE)
            } else {
                Reply::Lost
            };
            self.answer(context, command, reply);
        }
        Ok(())
    }

    /// The caller hears `reply`, and so does the scheduler if it is the caller.
    fn answer(&mut self, context: Context<'_, '_>, command: u64, reply: Reply) {
        if self.gone.contains_key(&command) {
            // Nobody is there to hear it, or to tell the scheduler.
            let reply = Reply::Lost;
            return context.observe(Note::Answered { command, reply });
        }
        context.observe(Note::Answered { command, reply });
        let ended = (context.self_id(), command);
        self.scheduler.borrow_mut().leases.remove(&ended);
    }

    fn row(&self, context: Context<'_, '_>, command: u64, row: Row, more: Task) -> bool {
        context.observe(Note::Row {
            command,
            row,
            written: self.log_writable,
            end: more.end.filter(|_| matches!(row, Row::Stop | Row::Refused)),
            until: matches!(row, Row::Revoked | Row::CapabilityRevoked | Row::Renewed)
                .then_some(more.until),
        });
        self.log_writable
    }

    /// Running sessions look at the revocations soon.
    fn signal(&mut self, context: Context<'_, '_>) -> Result<()> {
        let mut woken = Vec::new();
        let now = context.now()?.ticks() as i64;
        for (command, task) in &mut self.memory().tasks {
            task.signalled = true;
            if task.next == Step::Supervise {
                woken.push((*command, (task.held_until - now).max(1)));
            }
        }
        for (command, ticks) in woken {
            self.arm(context, command, ticks)?;
        }
        self.wake_enforcer(context)
    }

    /// The faults that strike the command at this step. Takes the first that does. `began` is a start that is in the
    /// middle of the step: nothing holds it up there, because one read that does not return is not interrupted.
    fn struck(&mut self, now: i64, here: Step, after: bool, line: (bool, bool)) -> Option<Blow> {
        let (is_start, began) = line;
        let i = self.strikes.iter().position(|s| {
            let kills_after = s.what == Blow::Kill { after: true };
            let fits = match s.what {
                Blow::CallerDies => is_start,
                Blow::Slow { .. } => !began,
                _ => true,
            };
            s.at <= now && s.step == here && kills_after == after && fits
        })?;
        Some(self.strikes.remove(i).what)
    }

    fn turn(&mut self, context: Context<'_, '_>, command: u64) -> Result<()> {
        let now = context.now()?.ticks() as i64;
        if now < self.paused_until {
            return self.arm(context, command, self.paused_until - now);
        }
        let Some(mut task) = self.memory().tasks.get(&command).cloned() else {
            return state(format!("Command {command} is not running"));
        };
        let here = task.next;
        let line = self.line(command);
        let is_start = line.start().is_some();
        match self.struck(now, here, false, (is_start, task.reading_until.is_some())) {
            Some(Blow::CallerDies) => {
                self.gone.insert(command, now);
                context.observe(Note::CallerDied { command });
            }
            Some(Blow::Kill { after }) => {
                context.observe(Note::Killed {
                    command,
                    after,
                    step: here,
                });
                return self.die(context);
            }
            Some(Blow::Pause { ticks }) => {
                context.observe(Note::Paused {
                    command,
                    before: here,
                    ticks,
                });
                self.paused_until = now + ticks;
                return self.arm(context, command, ticks);
            }
            Some(Blow::Slow { ticks }) => {
                context.observe(Note::Slowed {
                    command,
                    before: here,
                    ticks,
                });
                self.memory()
                    .tasks
                    .get_mut(&command)
                    .expect("it runs")
                    .held_until = now + ticks;
                return self.arm(context, command, ticks);
            }
            None => {}
        }
        let then = match &line {
            Command::Start(start) => self.start_step(context, command, start, &mut task, now)?,
            Command::Revoke { scope, ticks } => {
                self.revoke_step(context, command, scope, *ticks, &mut task, now)?
            }
            Command::Renew { fence, ttl } => {
                self.renew_step(context, command, *fence, *ttl, &mut task, now)
            }
            Command::Grant { attempt } => {
                self.grant_step(context, command, attempt, &mut task, now)
            }
            Command::Ask { .. } | Command::Policy { .. } => unreachable!("not the daemon's"),
        };
        match then {
            Then::Done => {
                self.memory().tasks.remove(&command);
            }
            Then::Go(step) | Then::In(step, _) => {
                task.next = step;
                self.memory().tasks.insert(command, task);
                let ticks = match then {
                    Then::In(_, ticks) => ticks,
                    _ => self.a_step(context)?,
                };
                self.arm(context, command, ticks)?;
            }
        }
        if let Some(Blow::Kill { after }) = self.struck(now, here, true, (is_start, false)) {
            context.observe(Note::Killed {
                command,
                after,
                step: here,
            });
            return self.die(context);
        }
        Ok(())
    }

    fn start_step(
        &mut self,
        context: Context<'_, '_>,
        command: u64,
        start: &Start,
        task: &mut Task,
        now: i64,
    ) -> Result<Then> {
        let host_now = now + self.clock;
        let refuse = |task: &mut Task, end: End| {
            task.end = Some(end);
            Ok(Then::Go(Step::RefuseRow))
        };
        Ok(match task.next {
            Step::Watch => {
                self.watch(command, start, task, (now, host_now));
                context.observe(Note::Watching { command });
                Then::Go(Step::Admit)
            }
            Step::Admit => {
                if !self.setup.watches_first {
                    self.watch(command, start, task, (now, host_now));
                }
                let lease_ends = start.lease.map(|lease| task.sent_at + lease);
                if lease_ends.is_some_and(|at| at <= host_now || at > host_now + MAX_LEASE) {
                    return refuse(task, REFUSED_EXPIRED);
                }
                if self.revoked_by_scope(start, host_now) {
                    return refuse(task, REFUSED_REVOKED);
                }
                if !self.may_start(start) {
                    return refuse(task, REFUSED_SUPERSEDED);
                }
                if self.policy != start.policy {
                    return refuse(task, REFUSED_POLICY);
                }
                if self.revoked_capability(start) {
                    return refuse(task, REFUSED_CAPABILITY);
                }
                if self.setup.watches_first {
                    context.observe(Note::Admitted { command });
                }
                if !self.has(Repair::AsksBeforeFence) {
                    self.memory().slots.insert((command, false));
                }
                Then::Go(Step::ClaimFence)
            }
            Step::ClaimFence => {
                let own = (command, false);
                if self.has(Repair::AsksBeforeFence) && !self.memory().slots.contains(&own) {
                    // Once: not again after it has waited for the file or the gate.
                    if let Some(end) = self.over_before(command, host_now) {
                        return refuse(task, end);
                    }
                    self.memory().slots.insert(own);
                }
                let file_first = self.has(Repair::FenceFileFirst);
                if start.fence.is_some() {
                    let free = match file_first {
                        true => !self.memory().claiming,
                        false => self.alone(),
                    };
                    if !free {
                        return Ok(Then::In(Step::ClaimFence, 1));
                    }
                    if !file_first {
                        // The claim is one step, so nothing else can want the gate before it is free again.
                        self.memory().gate_alone = false;
                    }
                }
                if !self.may_start(start) {
                    return refuse(task, REFUSED_SUPERSEDED);
                }
                let Some(fence) = start.fence else {
                    return Ok(Then::Go(self.once_alone()));
                };
                let stored = self.records_writable;
                context.observe(Note::FenceStored {
                    command,
                    fence,
                    stored,
                });
                if !stored {
                    return refuse(task, REFUSED_UNAVAILABLE);
                }
                self.fence = Some(fence);
                if file_first {
                    self.memory().claiming = true;
                    return Ok(Then::Go(Step::TellFence));
                }
                self.tell_fence(context, command, fence)?;
                Then::Go(Step::WaitAlone)
            }
            Step::TellFence => {
                if !self.alone() {
                    return Ok(Then::In(Step::TellFence, 1));
                }
                // An older attempt's result is on record by now, or it is superseded.
                self.memory().gate_alone = false;
                self.memory().claiming = false;
                self.tell_fence(context, command, start.fence.expect("it was claimed"))?;
                Then::Go(Step::WaitAlone)
            }
            Step::WaitAlone => {
                let since = *task.waiting_since.get_or_insert(now);
                if self.superseded(start) {
                    return refuse(task, REFUSED_SUPERSEDED);
                }
                let own = (command, false);
                if self.memory().slots.iter().all(|slot| *slot == own) {
                    Then::Go(self.once_alone())
                } else if now - since >= SLOT_WAIT {
                    return refuse(task, REFUSED_UNAVAILABLE);
                } else {
                    Then::In(Step::WaitAlone, 1)
                }
            }
            Step::ReadProgram => match self.over_before(command, host_now) {
                Some(end) => return refuse(task, end),
                None => Then::Go(Step::StartRow),
            },
            Step::StartRow => {
                if self.setup.company {
                    // The lease is held before anything of the attempt runs. From here on only the lease and the
                    // revocations by scope can refuse it; anything else ends it at its launch.
                    self.hold_lease(command, start, task);
                    if start.lease.is_some() && self.lapsed(command, host_now) {
                        return refuse(task, REFUSED_LEASE);
                    }
                    if self.revoked_by_scope(start, host_now) {
                        return refuse(task, REFUSED_REVOKED);
                    }
                }
                if !self.row(context, command, Row::Start, task.clone()) {
                    return refuse(task, REFUSED_LAUNCH);
                }
                if !self.setup.company {
                    self.memory().sessions.insert(command);
                }
                Then::Go(Step::Launch)
            }
            Step::Launch => {
                // Its row may have waited for the log.
                if self.has(Repair::AsksBeforeLaunch) {
                    if let Some(end) = self.over_before(command, host_now) {
                        return refuse(task, end);
                    }
                }
                self.sandboxes.insert(command);
                // The policy's bytes were read once, at admission.
                context.observe(Note::Launched {
                    command,
                    policy: start.policy,
                });
                context.start_timer(&format!("{WORK}{command}"), start.work)?;
                if self.setup.company {
                    self.wake_enforcer(context)?;
                    // It asks for its server as soon as it runs, whatever becomes of its own row.
                    if start.mcp > 0 {
                        let ticks = self.a_step(context)?;
                        context.start_timer(&format!("{SERVE}{command}"), ticks)?;
                    }
                }
                Then::Go(Step::ReadyRow)
            }
            Step::ReadyRow => {
                if !self.row(context, command, Row::Ready, task.clone()) {
                    self.end(context, command, Ender::Daemon)?;
                    if self.has(Repair::RefusedEndsServers) {
                        self.ended_early(context, command, host_now)?;
                    }
                    return refuse(task, REFUSED_LAUNCH);
                }
                if self.setup.company {
                    return Ok(Then::Go(Step::Register));
                }
                task.known = true;
                // The loop looks at the revocations once at its start.
                task.signalled = true;
                self.hold_lease(command, start, task);
                Then::Go(Step::Supervise)
            }
            Step::Register => {
                self.memory().sessions.insert(command);
                if self.gone.contains_key(&command) && !self.has(Repair::CallerSeen) {
                    // The answer cannot be written, and the session is dropped as it is.
                    self.end(context, command, Ender::Daemon)?;
                    self.let_go(command, host_now);
                    let memory = self.memory();
                    memory.slots.remove(&(command, false));
                    memory.sessions.remove(&command);
                    memory.lease = memory.lease.filter(|l| l.run != command);
                    self.answer(context, command, Reply::Lost);
                    return Ok(Then::Done);
                }
                task.known = !self.gone.contains_key(&command);
                task.signalled = true;
                Then::Go(Step::Supervise)
            }
            Step::Supervise if self.setup.company => {
                return self.supervise(context, command, start, task, now)
            }
            Step::Supervise => {
                if self.sandboxes.contains(&command) {
                    if std::mem::take(&mut task.signalled)
                        && self.revoked_now(start, task, host_now)
                    {
                        task.end = Some(REVOKED);
                    } else if start.lease.is_some() && self.lapsed(command, host_now) {
                        task.end = Some(LEASE_EXPIRED);
                    }
                    if task.end.is_none() {
                        return Ok(Then::In(Step::Supervise, LEASE_CHECK));
                    }
                    self.end(context, command, Ender::Daemon)?;
                }
                Then::Go(Step::Settle)
            }
            Step::Settle => {
                self.last_look(command, start, task, host_now);
                let terms = self.memory().terms.get(&command);
                let by_itself = match terms.is_some_and(|t| t.killed) {
                    true => SIGNALLED,
                    false => SUCCEEDED,
                };
                let end = *task.end.get_or_insert(by_itself);
                // Since `4ede5de` it is said where it is decided.
                if !self.setup.company || !self.has(Repair::OneStep) {
                    context.observe(Note::Settled { command, end });
                }
                match end {
                    SUCCEEDED if start.outputs > 0 => Then::Go(Step::ReadOutputs),
                    _ => Then::Go(Step::EndSession),
                }
            }
            Step::ReadOutputs if self.setup.company => {
                self.read_outputs(context, command, start, task, now)
            }
            Step::ReadOutputs => Then::In(Step::EndSession, start.outputs),
            Step::EndSession => {
                if self.memory().granting && self.has(Repair::AtomicGrant) {
                    return Ok(Then::In(Step::EndSession, 1));
                }
                self.memory().sessions.remove(&command);
                self.memory().pending.remove(&command);
                Then::Go(match self.has(Repair::OneStep) {
                    true => Step::Decide,
                    false => Step::StopRow,
                })
            }
            Step::Decide => {
                if !self.shared(command) {
                    return Ok(Then::In(Step::Decide, 1));
                }
                let before = task.end;
                self.last_look(command, start, task, host_now);
                if task.end != before || self.setup.company {
                    let end = task.end.expect("a look only adds an end");
                    context.observe(Note::Settled { command, end });
                }
                Then::Go(Step::StopRow)
            }
            Step::StopRow => {
                // At `b5bd38c` a row that cannot be written changes nothing: `let _ =` in the source.
                let on_record = self.row(context, command, Row::Stop, task.clone());
                if !on_record && self.has(Repair::NoRowNoSuccess) && task.end == Some(SUCCEEDED) {
                    task.end = Some(UNAVAILABLE);
                }
                if !self.setup.company {
                    self.memory().slots.remove(&(command, false));
                }
                Then::Go(Step::Answer)
            }
            Step::RefuseRow => {
                if self.setup.company {
                    // `Registry::unregister`, which waits for a grant under way.
                    if self.memory().granting && self.has(Repair::AtomicGrant) {
                        return Ok(Then::In(Step::RefuseRow, 1));
                    }
                    self.memory().pending.remove(&command);
                }
                self.memory().slots.remove(&(command, false));
                self.memory().sessions.remove(&command);
                self.row(context, command, Row::Refused, task.clone());
                Then::Go(Step::Answer)
            }
            Step::Answer => {
                if self.setup.company {
                    self.let_go(command, host_now);
                    self.memory().slots.remove(&(command, false));
                }
                if self.memory().lease.is_some_and(|l| l.run == command) {
                    self.memory().lease = None;
                }
                let end = task.end.expect("an ended start has a result");
                self.answer(context, command, Reply::End(end));
                self.memory().gate_shared.remove(&command);
                Then::Done
            }
            other => return state(format!("A start has no step {}", other.word())),
        })
    }

    /// What the daemon notes from now on reaches this start.
    fn watch(&mut self, command: u64, start: &Start, task: &mut Task, now: (i64, i64)) {
        task.watches_from = self.memory().made.len();
        task.began = now;
        if self.setup.company {
            let lease_ends = start.lease.map(|lease| task.sent_at + lease);
            self.watch_from_here(command, lease_ends, now);
        }
    }

    /// `exec::settle` and the lease: whether something ended the attempt that its loop did not see.
    fn last_look(&self, command: u64, start: &Start, task: &mut Task, host_now: i64) {
        let ended = matches!(task.end, Some(REVOKED | SUPERSEDED));
        if !ended && self.has(Repair::ResultRecheck) && self.revoked_now(start, task, host_now) {
            task.end = Some(REVOKED);
        }
        if task.end == Some(REVOKED) && self.superseded(start) {
            task.end = Some(SUPERSEDED);
        }
        let undecided = |task: &Task| matches!(task.end, None | Some(SUCCEEDED | SIGNALLED));
        if undecided(task) && self.stopped(start, task.watches_from) {
            task.end = Some(CANCELLED);
        }
        let undecided = undecided(task);
        if undecided && start.lease.is_some() && self.lapsed(command, host_now) {
            task.end = Some(LEASE_EXPIRED);
        }
    }

    /// `Leases::hold`.
    fn hold_lease(&mut self, run: u64, start: &Start, task: &Task) {
        if let (Some(fence), Some(lease)) = (start.fence, start.lease) {
            let until = task.sent_at + lease;
            self.memory().lease = Some(Lease { run, fence, until });
        }
    }

    /// `fence::admissible`.
    fn may_start(&self, start: &Start) -> bool {
        self.fence
            .is_none_or(|mark| start.fence.is_some_and(|own| own > mark))
    }

    /// `Leases::lapsed`: also when the attempt holds no lease any more.
    fn lapsed(&self, run: u64, host_now: i64) -> bool {
        let lease = self.memory.as_ref().and_then(|m| m.lease);
        lease.is_none_or(|l| l.run != run || host_now >= l.until)
    }

    fn revoke_step(
        &mut self,
        context: Context<'_, '_>,
        command: u64,
        scope: &Scope,
        ticks: Option<i64>,
        task: &mut Task,
        now: i64,
    ) -> Result<Then> {
        let capability = matches!(scope, Scope::Capability(_));
        // Its file has a lock of its own then, which nobody waits for who has the gate.
        let gate_first = self.has(Repair::GateBeforeFile);
        let revoked = |task: &Task| {
            let (asked, until) = (task.asked_tick, task.until);
            Made::Revoked(scope.clone(), Term { asked, until })
        };
        Ok(match task.next {
            Step::ReadBook => {
                // The daemon reads its clock once, before it waits for the lock.
                if task.waiting_since.replace(now).is_none() {
                    task.asked_tick = now;
                    task.asked_at = now + self.clock;
                    task.until = ticks.map_or(i64::MAX, |t| task.asked_at + t);
                }
                if (!gate_first && *self.book_lock(capability)) || !self.alone() {
                    return Ok(Then::In(Step::ReadBook, 1));
                }
                if !gate_first {
                    *self.book_lock(capability) = true;
                }
                Then::Go(Step::RevokeRow)
            }
            Step::RevokeRow => {
                let row = match capability {
                    true => Row::CapabilityRevoked,
                    false => Row::Revoked,
                };
                if !self.row(context, command, row, task.clone()) {
                    if self.has(Repair::StopUnrecorded) {
                        self.memory().made.push(Made::Stopped(scope.clone()));
                        self.signal(context)?;
                    }
                    return Ok(self.revoke_fails(capability, task));
                }
                self.recorded.push((scope.clone(), task.until));
                if self.setup.watches_first {
                    return Ok(Then::Go(Step::TellRevoked));
                }
                if !self.setup.company {
                    self.memory().made.push(revoked(task));
                } else if self.has(Repair::NoteFirst) {
                    // In force for whoever is admitted from now on, too.
                    self.unfile(scope.clone(), task.until);
                    self.memory().made.push(revoked(task));
                    if !gate_first {
                        self.signal(context)?;
                    }
                    // Otherwise nobody is woken before the file is there. Until then a look at the usual time has to do.
                }
                if gate_first {
                    self.memory().gate_alone = false;
                    self.takes_the_file(capability, task);
                }
                Then::Go(Step::StoreBook)
            }
            Step::TellRevoked => {
                context.observe(Note::Told { command });
                if self.has(Repair::NoteFirst) {
                    self.unfile(scope.clone(), task.until);
                    self.memory().made.push(revoked(task));
                    if !gate_first {
                        self.signal(context)?;
                    }
                }
                if gate_first {
                    self.memory().gate_alone = false;
                    self.takes_the_file(capability, task);
                }
                Then::Go(Step::StoreBook)
            }
            Step::StoreBook => {
                if gate_first && !task.writes && !self.takes_the_file(capability, task) {
                    return Ok(Then::In(Step::StoreBook, 1));
                }
                let stored = self.records_writable;
                context.observe(Note::BookStored { command, stored });
                if !stored && !self.has(Repair::RowIsEnough) {
                    return Ok(self.revoke_fails(capability, task));
                }
                if stored && !self.has(Repair::KeepExpired) {
                    // What has expired is dropped with every write.
                    let asked_at = task.asked_at;
                    self.revocations.retain(|(_, until)| *until > asked_at);
                }
                if !self.has(Repair::NoteFirst) {
                    self.unfile(scope.clone(), task.until);
                }
                if stored {
                    self.file(capability);
                }
                if self.setup.company && !self.has(Repair::NoteFirst) {
                    // `note`, the last thing `revocation::revoke` and `delegation::revoke` do: the thread that ends
                    // sessions knows of the revocation only now.
                    self.memory().made.push(revoked(task));
                } else if self.setup.watches_first && !self.has(Repair::ToldOnce) && !capability {
                    // As `169912a` does it. Its own model does not: there nothing lies between a watch and an admission,
                    // so nobody could tell.
                    self.memory().made.push(revoked(task));
                }
                if gate_first {
                    *self.book_lock(capability) = false;
                }
                Then::Go(Step::Wake)
            }
            Step::Wake => {
                if !gate_first {
                    *self.book_lock(capability) = false;
                    self.memory().gate_alone = false;
                }
                self.signal(context)?;
                Then::Go(Step::Answer)
            }
            Step::Answer => self.answer_once(context, command, task),
            other => return state(format!("A revocation has no step {}", other.word())),
        })
    }

    /// The fence is in its file; now it ends what has a lower one, or none.
    fn tell_fence(&mut self, context: Context<'_, '_>, command: u64, fence: u64) -> Result<()> {
        if self.setup.tells_fence {
            context.observe(Note::FenceTaken { command, fence });
        }
        self.memory().made.push(Made::Fence(fence));
        self.signal(context)
    }

    /// `GateBeforeFile`: whether this revocation can write its file now. It keeps the lock until it has.
    fn takes_the_file(&mut self, capability: bool, task: &mut Task) -> bool {
        let lock = self.book_lock(capability);
        task.writes = !*lock;
        *lock = true;
        task.writes
    }

    /// Each of the two files has a lock of its own, from its reading to its writing.
    fn book_lock(&mut self, capability: bool) -> &mut bool {
        let memory = self.memory();
        match capability {
            true => &mut memory.revoking_capability,
            false => &mut memory.revoking,
        }
    }

    fn revoke_fails(&mut self, capability: bool, task: &mut Task) -> Then {
        // Before `gate-before-file` it has both, and since then the gate until its row and the lock after it.
        let gate_first = self.has(Repair::GateBeforeFile);
        if !gate_first || task.next == Step::StoreBook {
            *self.book_lock(capability) = false;
        }
        if !gate_first || task.next == Step::RevokeRow {
            self.memory().gate_alone = false;
        }
        task.reply = Reply::Error;
        Then::Go(Step::Answer)
    }

    /// The answer to a command that is not a start, unless it gets lost.
    fn answer_once(&mut self, context: Context<'_, '_>, command: u64, task: &Task) -> Then {
        let lost = std::mem::take(&mut self.lose_answer);
        if lost {
            context.observe(Note::AnswerLost { command });
        }
        let reply = if lost { Reply::Lost } else { task.reply };
        if let (Reply::Ok, Command::Renew { fence, .. }) = (reply, self.line(command)) {
            let here = context.self_id();
            self.scheduler.borrow_mut().extend(here, fence, task.until);
        }
        self.answer(context, command, reply);
        Then::Done
    }

    fn renew_step(
        &mut self,
        context: Context<'_, '_>,
        command: u64,
        fence: u64,
        ttl: i64,
        task: &mut Task,
        now: i64,
    ) -> Then {
        let host_now = now + self.clock;
        match task.next {
            Step::OfferLease => match self.held(fence, host_now) {
                Some(lease) => {
                    task.until = lease.until.max(host_now + ttl);
                    task.run = lease.run;
                    Then::Go(Step::RenewRow)
                }
                None => self.not_renewed(task),
            },
            Step::ExtendLease => {
                let row_first = self.has(Repair::RowBeforeLease);
                let held = self.held(fence, host_now);
                // After its row, only the lease that was offered.
                let Some(lease) = held.filter(|l| !row_first || l.run == task.run) else {
                    return self.not_renewed(task);
                };
                if !row_first {
                    (task.until, task.run) = (lease.until.max(host_now + ttl), lease.run);
                }
                let until = task.until.max(lease.until);
                self.memory().lease = Some(Lease { until, ..lease });
                let run = task.run;
                context.observe(Note::Extended {
                    command,
                    run,
                    until,
                });
                Then::Go(match row_first {
                    true => Step::Answer,
                    false => Step::RenewRow,
                })
            }
            Step::RenewRow => {
                let on_record = self.row(context, command, Row::Renewed, task.clone());
                if !on_record {
                    task.reply = Reply::Error;
                }
                Then::Go(match on_record && self.has(Repair::RowBeforeLease) {
                    true => Step::ExtendLease,
                    false => Step::Answer,
                })
            }
            _ => self.answer_once(context, command, task),
        }
    }

    /// The running attempt's lease, if it has that fence and has not lapsed.
    fn held(&self, fence: u64, host_now: i64) -> Option<Lease> {
        let lease = self.memory.as_ref().and_then(|m| m.lease);
        lease.filter(|l| l.fence == fence && host_now < l.until)
    }

    fn not_renewed(&self, task: &mut Task) -> Then {
        task.reply = Reply::Error;
        Then::Go(Step::Answer)
    }

    fn grant_step(
        &mut self,
        context: Context<'_, '_>,
        command: u64,
        attempt: &str,
        task: &mut Task,
        now: i64,
    ) -> Then {
        match task.next {
            Step::CheckGrant => {
                if self.memory().granting || !self.shared(command) {
                    return Then::In(Step::CheckGrant, 1);
                }
                let session = match self.setup.company {
                    true => self.asked(attempt),
                    false => self.session_of(attempt),
                };
                let pending = session.filter(|run| self.memory().pending.contains(run));
                let over = pending.filter(|run| {
                    self.has(Repair::GrantAsksOver) && self.over(*run, now + self.clock).is_some()
                });
                let allowed = pending.filter(|run| {
                    if over.is_some() {
                        return false;
                    }
                    let start = self.start_of(*run);
                    let scope = self.has(Repair::GrantRecheck)
                        && self.revoked_by_scope(&start, now + self.clock);
                    !scope && !self.revoked_capability(&start)
                });
                match allowed {
                    Some(run) => {
                        task.run = run;
                        self.memory().granting = true;
                        Then::Go(Step::GrantRow)
                    }
                    None => {
                        self.memory().gate_shared.remove(&command);
                        task.reply = Reply::Error;
                        Then::Go(Step::Answer)
                    }
                }
            }
            Step::GrantRow => {
                if self.row(context, command, Row::Granted, task.clone()) {
                    return Then::Go(Step::Grant);
                }
                self.memory().granting = false;
                self.memory().gate_shared.remove(&command);
                task.reply = Reply::Error;
                Then::Go(Step::Answer)
            }
            Step::Grant => {
                let run = task.run;
                self.memory().granting = false;
                self.memory().gate_shared.remove(&command);
                if self.memory().sessions.contains(&run) {
                    self.memory().pending.remove(&run);
                    context.observe(Note::Granted { command, run });
                } else {
                    task.reply = Reply::Error;
                }
                Then::Go(Step::Answer)
            }
            _ => self.answer_once(context, command, task),
        }
    }
}

impl NodeBehavior<SandboxAuthority> for Host {
    fn on_message(&mut self, _: Context<'_, '_>, _: &Message<Body>) -> Result<()> {
        state("The hosts send each other nothing")
    }

    fn on_input(&mut self, context: Context<'_, '_>, input: &Body) -> Result<()> {
        match *input {
            Body::Run(command) => return self.send(context, command),
            Body::LogWritable(yes) => {
                self.log_writable = yes;
                context.observe(Note::LogWritable(yes));
            }
            Body::RecordsWritable(yes) => {
                self.records_writable = yes;
                context.observe(Note::RecordsWritable(yes));
            }
            Body::LoseAnswer => self.lose_answer = true,
            Body::Clock { by } => {
                self.clock += by;
                context.observe(Note::ClockMoved { by });
            }
        }
        Ok(())
    }

    fn on_timer(&mut self, context: Context<'_, '_>, timer: &str) -> Result<()> {
        let of = |prefix: &str| timer.strip_prefix(prefix).and_then(|n| n.parse().ok());
        if let Some(command) = of(TASK) {
            return self.turn(context, command);
        }
        if let Some(command) = of(SEND) {
            return self.send(context, command);
        }
        if timer == ENFORCE {
            return self.enforce(context);
        }
        if let Some(run) = of(SERVE) {
            return self.start_server(context, run);
        }
        if let Some(run) = of(CALL) {
            return self.call_done(context, run);
        }
        let Some(run) = of(WORK) else {
            return state(format!("Unknown timer {timer}"));
        };
        self.exited(context, run)
    }
}
