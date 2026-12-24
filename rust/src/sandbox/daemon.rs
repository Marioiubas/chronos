//! One host: its broker daemon, which works on several commands at once, one [`Step`] at a time each, in the order of
//! `session.rs`, `server.rs`, `revocation.rs`, `lease.rs`, `fence.rs` and `approvals.rs`; and what outlives the daemon,
//! which is the record files, the audit log and, on macOS, the sandboxes. Also what the scheduler believes.

use super::{
    Body, Command, End, Ender, Note, Repair, Reply, Row, SandboxAuthority, Scope, Start, Step,
    LEASE_CHECK, LEASE_EXPIRED, MAX_LEASE, REFUSED_CAPABILITY, REFUSED_EXPIRED, REFUSED_LAUNCH,
    REFUSED_POLICY, REFUSED_REVOKED, REFUSED_SUPERSEDED, REFUSED_UNAVAILABLE, REVOKED, SLOT_WAIT,
    SUCCEEDED, SUPERSEDED, UNAVAILABLE,
};
use crate::core::NodeId;
use crate::error::{state, Result};
use crate::network::{Message, NodeBehavior, NodeContext};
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
    Kill { after: bool },
    Pause { ticks: i64 },
    Slow { ticks: i64 },
}

/// What every host of a run shares.
#[derive(Debug, Clone)]
pub struct Setup {
    /// A step takes one tick and up to this many more, drawn for each.
    pub jitter: i64,
    /// Linux: `--die-with-parent`. macOS has nothing like it.
    pub dies_with_daemon: bool,
    /// Sandbox's repairs that this run does without.
    pub without: BTreeSet<Repair>,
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
    /// A revocation's or a renewed lease's end, by the host's clock.
    until: i64,
    reply: Reply,
    run: u64,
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
    /// `Slots`: the sessions of the workload, from a start's admission to its teardown.
    slots: BTreeSet<u64>,
    revoking: bool,
    revoking_capability: bool,
    granting: bool,
}

pub struct Host {
    setup: Setup,
    scheduler: Rc<RefCell<Scheduler>>,
    strikes: Vec<Strike>,
    memory: Option<Memory>,
    /// The sandboxes that run, by the command that started them.
    sandboxes: BTreeSet<u64>,
    /// `session-revocations.json`: what is revoked, and until when.
    revocations: Vec<(Scope, i64)>,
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
            revocations: Vec::new(),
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
        !self.setup.without.contains(&repair)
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
        self.revocations.iter().any(covers)
    }

    fn revoked_capability(&self, start: &Start) -> bool {
        let revoked = |c: &String| self.capabilities.contains(c);
        start.capability.as_ref().is_some_and(revoked)
    }

    fn superseded(&self, start: &Start) -> bool {
        self.fence
            .is_some_and(|mark| start.fence.is_none_or(|own| mark > own))
    }

    fn revoked_now(&self, start: &Start, host_now: i64) -> bool {
        self.revoked_capability(start)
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
                Step::Admit
            }
            Command::Revoke { .. } => Step::ReadBook,
            Command::Renew { fence, ttl } => {
                if scheduler.counts_asked {
                    scheduler.extend(here, *fence, now + ttl);
                }
                Step::ExtendLease
            }
            Command::Grant { .. } => Step::CheckGrant,
            // No command to the daemon: the policy file, and the attempt's own request.
            Command::Policy { version } => {
                self.policy = *version;
                return Ok(());
            }
            Command::Ask { attempt } => {
                if let Some(run) = self.session_of(attempt) {
                    self.memory().pending.insert(run);
                }
                return Ok(());
            }
        };
        drop(scheduler);
        if self.memory.is_none() {
            context.observe(Note::DaemonStarted);
            self.memory = Some(Memory::default());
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
            until: 0,
            reply: Reply::Ok,
            run: 0,
        };
        self.memory().tasks.insert(command, task);
        let ticks = self.a_step(context)?;
        self.arm(context, command, ticks)
    }

    /// The newest registered session of an attempt.
    fn session_of(&self, attempt: &str) -> Option<u64> {
        let sessions = &self.memory.as_ref()?.sessions;
        let own = |run: &&u64| self.start_of(**run).attempt == attempt;
        sessions.iter().rev().find(own).copied()
    }

    /// Ends a sandbox that still runs.
    fn end(&mut self, context: Context<'_, '_>, run: u64, by: Ender) -> Result<()> {
        if self.sandboxes.remove(&run) {
            context.cancel_timer(&format!("{WORK}{run}"))?;
            context.observe(Note::Ended { run, by });
        }
        Ok(())
    }

    fn end_all(&mut self, context: Context<'_, '_>, by: Ender) -> Result<()> {
        for run in self.sandboxes.clone() {
            self.end(context, run, by)?;
        }
        Ok(())
    }

    /// `SIGKILL` for the daemon. Its callers lose their connections.
    fn die(&mut self, context: Context<'_, '_>) -> Result<()> {
        let memory = self.memory.take().expect("the daemon runs");
        self.paused_until = 0;
        if self.setup.dies_with_daemon {
            self.end_all(context, Ender::DaemonsDeath)?;
        }
        for (command, task) in memory.tasks {
            context.cancel_timer(&format!("{TASK}{command}"))?;
            let is_start = self.line(command).start().is_some();
            // Without the session's id the CLI cannot find what is left of it.
            if is_start && task.known && self.has(Repair::CliSweep) {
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
        Ok(())
    }

    /// The faults that strike the command at this step. Takes the first that does.
    fn struck(&mut self, now: i64, here: Step, after: bool) -> Option<Blow> {
        let i = self.strikes.iter().position(|s| {
            let kills_after = s.what == Blow::Kill { after: true };
            s.at <= now && s.step == here && kills_after == after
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
        match self.struck(now, here, false) {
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
        let line = self.line(command);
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
        if let Some(Blow::Kill { after }) = self.struck(now, here, true) {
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
            Step::Admit => {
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
                self.memory().slots.insert(command);
                Then::Go(Step::ClaimFence)
            }
            Step::ClaimFence => {
                if !self.may_start(start) {
                    return refuse(task, REFUSED_SUPERSEDED);
                }
                let Some(fence) = start.fence else {
                    return Ok(Then::Go(Step::StartRow));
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
                self.signal(context)?;
                Then::Go(Step::WaitAlone)
            }
            Step::WaitAlone => {
                let since = *task.waiting_since.get_or_insert(now);
                if self.superseded(start) {
                    return refuse(task, REFUSED_SUPERSEDED);
                }
                if self.memory().slots.iter().all(|slot| *slot == command) {
                    Then::Go(Step::StartRow)
                } else if now - since >= SLOT_WAIT {
                    return refuse(task, REFUSED_UNAVAILABLE);
                } else {
                    Then::In(Step::WaitAlone, 1)
                }
            }
            Step::StartRow => {
                if !self.row(context, command, Row::Start, task.clone()) {
                    return refuse(task, REFUSED_LAUNCH);
                }
                self.memory().sessions.insert(command);
                Then::Go(Step::Launch)
            }
            Step::Launch => {
                self.sandboxes.insert(command);
                // The policy's bytes were read once, at admission.
                context.observe(Note::Launched {
                    command,
                    policy: start.policy,
                });
                context.start_timer(&format!("{WORK}{command}"), start.work)?;
                Then::Go(Step::ReadyRow)
            }
            Step::ReadyRow => {
                if !self.row(context, command, Row::Ready, task.clone()) {
                    self.end(context, command, Ender::Daemon)?;
                    return refuse(task, REFUSED_LAUNCH);
                }
                task.known = true;
                // The loop looks at the revocations once at its start.
                task.signalled = true;
                if let (Some(fence), Some(lease)) = (start.fence, start.lease) {
                    let until = task.sent_at + lease;
                    let run = command;
                    self.memory().lease = Some(Lease { run, fence, until });
                }
                Then::Go(Step::Supervise)
            }
            Step::Supervise => {
                if self.sandboxes.contains(&command) {
                    if std::mem::take(&mut task.signalled) && self.revoked_now(start, host_now) {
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
                let rechecked = self.has(Repair::ResultRecheck) && task.end != Some(REVOKED);
                if rechecked && self.revoked_now(start, host_now) {
                    task.end = Some(REVOKED);
                }
                if task.end == Some(REVOKED) && self.superseded(start) {
                    task.end = Some(SUPERSEDED);
                }
                if task.end.is_none() && start.lease.is_some() && self.lapsed(command, host_now) {
                    task.end = Some(LEASE_EXPIRED);
                }
                let end = *task.end.get_or_insert(SUCCEEDED);
                context.observe(Note::Settled { command, end });
                match end {
                    SUCCEEDED if start.outputs > 0 => Then::Go(Step::ReadOutputs),
                    _ => Then::Go(Step::EndSession),
                }
            }
            Step::ReadOutputs => Then::In(Step::EndSession, start.outputs),
            Step::EndSession => {
                if self.memory().granting && self.has(Repair::AtomicGrant) {
                    return Ok(Then::In(Step::EndSession, 1));
                }
                self.memory().sessions.remove(&command);
                self.memory().pending.remove(&command);
                Then::Go(Step::StopRow)
            }
            Step::StopRow => {
                // `let _ =` in the source: a row that cannot be written changes nothing.
                self.row(context, command, Row::Stop, task.clone());
                self.memory().slots.remove(&command);
                Then::Go(Step::Answer)
            }
            Step::RefuseRow => {
                self.memory().slots.remove(&command);
                self.memory().sessions.remove(&command);
                self.row(context, command, Row::Refused, task.clone());
                Then::Go(Step::Answer)
            }
            Step::Answer => {
                if self.memory().lease.is_some_and(|l| l.run == command) {
                    self.memory().lease = None;
                }
                let end = task.end.expect("an ended start has a result");
                self.answer(context, command, Reply::End(end));
                Then::Done
            }
            other => return state(format!("A start has no step {}", other.word())),
        })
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
        Ok(match task.next {
            Step::ReadBook => {
                // The daemon reads its clock once, before it waits for the lock.
                if task.waiting_since.replace(now).is_none() {
                    task.asked_at = now + self.clock;
                    task.until = ticks.map_or(i64::MAX, |t| task.asked_at + t);
                }
                if std::mem::replace(self.book_lock(capability), true) {
                    return Ok(Then::In(Step::ReadBook, 1));
                }
                Then::Go(Step::RevokeRow)
            }
            Step::RevokeRow => {
                let row = match capability {
                    true => Row::CapabilityRevoked,
                    false => Row::Revoked,
                };
                if !self.row(context, command, row, task.clone()) {
                    return Ok(self.revoke_fails(capability, task));
                }
                Then::Go(Step::StoreBook)
            }
            Step::StoreBook => {
                let stored = self.records_writable;
                context.observe(Note::BookStored { command, stored });
                if !stored {
                    return Ok(self.revoke_fails(capability, task));
                }
                match scope {
                    Scope::Capability(name) => {
                        self.capabilities.insert(name.clone());
                    }
                    _ => {
                        // What has expired is dropped with every write.
                        let asked_at = task.asked_at;
                        self.revocations.retain(|(_, until)| *until > asked_at);
                        self.revocations.push((scope.clone(), task.until));
                    }
                }
                Then::Go(Step::Wake)
            }
            Step::Wake => {
                *self.book_lock(capability) = false;
                self.signal(context)?;
                Then::Go(Step::Answer)
            }
            Step::Answer => self.answer_once(context, command, task),
            other => return state(format!("A revocation has no step {}", other.word())),
        })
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
        *self.book_lock(capability) = false;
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
        match task.next {
            Step::ExtendLease => {
                let host_now = now + self.clock;
                let lease = self.memory().lease.as_mut();
                match lease.filter(|l| l.fence == fence && host_now < l.until) {
                    Some(lease) => {
                        lease.until = lease.until.max(host_now + ttl);
                        (task.until, task.run) = (lease.until, lease.run);
                        context.observe(Note::Extended {
                            command,
                            run: task.run,
                            until: task.until,
                        });
                        Then::Go(Step::RenewRow)
                    }
                    None => {
                        task.reply = Reply::Error;
                        Then::Go(Step::Answer)
                    }
                }
            }
            Step::RenewRow => {
                if !self.row(context, command, Row::Renewed, task.clone()) {
                    task.reply = Reply::Error;
                }
                Then::Go(Step::Answer)
            }
            _ => self.answer_once(context, command, task),
        }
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
                if self.memory().granting {
                    return Then::In(Step::CheckGrant, 1);
                }
                let session = self.session_of(attempt);
                let pending = session.filter(|run| self.memory().pending.contains(run));
                let allowed = pending.filter(|run| {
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
                task.reply = Reply::Error;
                Then::Go(Step::Answer)
            }
            Step::Grant => {
                let run = task.run;
                self.memory().granting = false;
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
        let Some(run) = of(WORK) else {
            return state(format!("Unknown timer {timer}"));
        };
        self.sandboxes.remove(&run);
        context.observe(Note::Ended {
            run,
            by: Ender::Itself,
        });
        // Its session's loop sees the exit, if a daemon is there and the loop has begun.
        let now = context.now()?.ticks() as i64;
        let task = self.memory.as_ref().and_then(|m| m.tasks.get(&run));
        match task.filter(|t| t.next == Step::Supervise) {
            Some(task) => {
                let ticks = (task.held_until - now).max(1);
                self.arm(context, run, ticks)
            }
            None => Ok(()),
        }
    }
}
