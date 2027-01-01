//! One writer: it runs its commands one after the other, one [`Step`] at a time, in the order of CodeProof's
//! `translog::append_then`, `Name::acquire`, `Drop for Name`, and `run_gate`.

use super::super::file::{floor, revocations, LogFile};
use super::super::{Body, Command, Entry, Kind, State, When, POLL};
use super::host::{Host, LockId, LockText};
use super::{Judged, Note, Part, RepairedLog, Step, Why, SETTLE, TAIL};
use crate::error::{state, Result};
use crate::network::{Message, NodeBehavior, NodeContext};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

/// The one timer of a writer: its next step.
const STEP: &str = "step";

/// A fault that strikes one command of this writer: the first to reach the step from tick `at` on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Strike {
    Kill {
        at: i64,
        when: When,
        step: Step,
    },
    Pause {
        at: i64,
        before: Step,
        ticks: i64,
    },
    /// The disk reports an error at this step. A write has put half its text into the file by then.
    Fail {
        at: i64,
        step: Step,
    },
}

/// The process of the command being run.
#[derive(Debug)]
struct Process {
    command: u64,
    line: Command,
    next: Step,
    /// When its patience began: it waits for the lock and for its clock, `lock_wait` in all.
    waiting_since: Option<i64>,
    /// The lock file that names nobody, and since when this writer has seen it so.
    nameless: Option<((LockId, i64), i64)>,
    settled: bool,
    /// The lock file it has open, and whether it created it.
    file: Option<LockId>,
    made: bool,
    /// The log's entries, as read under the lock.
    entries: Vec<Rc<Entry>>,
    entry: Option<Rc<Entry>>,
    /// The log as it was before this writer's entry.
    before: Option<LogFile>,
    clock_noted: bool,
    /// What a reader last saw of the log's length, and since when.
    tail: Option<(u64, i64)>,
    result: (i64, Why),
}

/// What a fault makes of the step that is being done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Struck {
    Not,
    /// The writer is killed when this much is written.
    CutShort(Part),
    Refused,
}

pub struct Writer {
    host: Rc<RefCell<Host>>,
    lock_wait: i64,
    /// A step takes one tick and up to this many more, drawn for each.
    jitter: i64,
    strikes: Vec<Strike>,
    clock: i64,
    queue: VecDeque<(u64, Command)>,
    process: Option<Process>,
}

impl Writer {
    pub fn new(
        host: Rc<RefCell<Host>>,
        lock_wait: i64,
        jitter: i64,
        strikes: Vec<Strike>,
    ) -> Writer {
        Writer {
            host,
            lock_wait,
            jitter,
            strikes,
            clock: 0,
            queue: VecDeque::new(),
            process: None,
        }
    }

    fn schedule(&self, context: &mut NodeContext<'_, RepairedLog>) -> Result<()> {
        let more = match self.jitter {
            0 => 0,
            jitter => context.draw(jitter + 1)?,
        };
        context.start_timer(STEP, 1 + more)
    }

    fn start_next(&mut self, context: &mut NodeContext<'_, RepairedLog>) -> Result<()> {
        let Some((command, line)) = self.queue.pop_front() else {
            return Ok(());
        };
        context.observe(Note::Started {
            command,
            line: line.clone(),
        });
        self.process = Some(Process {
            command,
            next: match line {
                Command::Append(_) => Step::LookLock,
                Command::Gate(..) => Step::GateRead,
                Command::Verify => Step::VerifyRead,
            },
            line,
            waiting_since: None,
            nameless: None,
            settled: false,
            file: None,
            made: false,
            entries: Vec::new(),
            entry: None,
            before: None,
            clock_noted: false,
            tail: None,
            result: (0, Why::Done),
        });
        self.schedule(context)
    }

    /// Takes the first fault that strikes here, if there is one.
    fn struck(&mut self, here: impl Fn(&Strike) -> bool) -> Option<Strike> {
        let i = self.strikes.iter().position(here)?;
        Some(self.strikes.remove(i))
    }

    /// The process is gone. The system lets go of its locks; its files and its half-done work stay.
    fn die(
        &mut self,
        context: &mut NodeContext<'_, RepairedLog>,
        command: u64,
        when: When,
        step: Step,
    ) -> Result<()> {
        context.observe(Note::Killed {
            command,
            when,
            step,
        });
        self.host.borrow_mut().let_go(command);
        self.process = None;
        self.start_next(context)
    }

    /// The writer did not get the lock. It goes on until its patience is at an end.
    fn wait(
        &self,
        context: &mut NodeContext<'_, RepairedLog>,
        process: &mut Process,
        now: i64,
    ) -> Result<Step> {
        if self.patience(process, now) == 0 {
            process.result = (2, Why::Locked);
            self.schedule(context)?;
            return Ok(Step::Exit);
        }
        context.start_timer(STEP, POLL)?;
        Ok(Step::LookLock)
    }

    fn patience(&self, process: &Process, now: i64) -> i64 {
        (self.lock_wait - (now - process.waiting_since.unwrap_or(now))).max(0)
    }

    /// Whether the record relies on a key that the log revokes.
    fn revoked(process: &Process) -> bool {
        let record = process.line.record().expect("it has a record");
        let key = record.key.as_deref();
        record.kind != Kind::Revocation
            && key.is_some_and(|k| revocations(&process.entries).contains_key(k))
    }

    /// Whether the log has a newer serial for the gate's layer.
    fn rolled_back(process: &Process) -> bool {
        let record = process.line.record().expect("it has a record");
        record.layer.as_ref().is_some_and(|(name, serial)| {
            floor(&process.entries, name, record.key.as_deref())
                .is_some_and(|floor| *serial < floor)
        })
    }

    /// Whether a reader without the lock waits for the rest of the last line: nobody adds to it when the log has not
    /// grown for a second.
    fn waits_for_tail(host: &Host, process: &mut Process, now: i64) -> bool {
        let unfinished = host.log.is_open() && host.log.read().err() == Some(State::Unreadable);
        let (seen, since) = process.tail.get_or_insert((host.writes, now));
        if *seen != host.writes {
            (*seen, *since) = (host.writes, now);
        }
        unfinished && now - *since < TAIL
    }

    /// Does one step and says which comes next; `None` when the process has ended.
    fn perform(
        &self,
        context: &mut NodeContext<'_, RepairedLog>,
        process: &mut Process,
        now: i64,
        struck: Struck,
    ) -> Result<Option<Step>> {
        let command = process.command;
        let mut host = self.host.borrow_mut();
        let host = &mut *host;
        let whole = struck == Struck::Not;
        // Ends the command with this result: at once, or, when it has the lock, by way of `Drop for Name`.
        let refuse = |process: &mut Process, why: Why, has_lock: bool| {
            process.result = (2, why);
            if has_lock {
                Step::RereadLock
            } else {
                Step::Exit
            }
        };
        let state_of = |host: &Host| match host.log.read() {
            _ if !host.log.exists() => State::None,
            Ok(_) => State::Valid,
            Err(state) => state,
        };
        if struck == Struck::Refused {
            context.observe(Note::Failed {
                command,
                step: process.next,
            });
        }
        let next = match process.next {
            Step::GateRead => {
                if Self::waits_for_tail(host, process, now) {
                    context.start_timer(STEP, POLL)?;
                    return Ok(Some(Step::GateRead));
                }
                let state = state_of(host);
                context.observe(Note::GateRead { command, state });
                match host.log.read() {
                    Err(state) => refuse(process, Why::Log(state), false),
                    Ok(entries) => {
                        process.entries = entries;
                        if Self::revoked(process) {
                            refuse(process, Why::Revoked, false)
                        } else if Self::rolled_back(process) {
                            refuse(process, Why::RolledBack, false)
                        } else {
                            Step::LookLock
                        }
                    }
                }
            }
            Step::LookLock => {
                process.waiting_since.get_or_insert(now);
                process.nameless = match (host.nameless(), process.nameless) {
                    (Some(file), Some((seen, since))) if file == seen => Some((seen, since)),
                    (file, _) => file.map(|file| (file, now)),
                };
                process.settled = process
                    .nameless
                    .is_some_and(|(_, since)| now - since > SETTLE);
                Step::CreateLock
            }
            Step::CreateLock => {
                process.file = host.create_lock(now);
                process.made = process.file.is_some();
                context.observe(Note::LockTried {
                    command,
                    created: process.made,
                });
                if process.made {
                    Step::WriteLock
                } else {
                    Step::OpenLock
                }
            }
            Step::WriteLock | Step::TakeOver => {
                let over = process.next == Step::TakeOver;
                let file = process.file.expect("a lock file is open");
                let text = match struck {
                    Struck::Not => LockText::Whole(command),
                    Struck::CutShort(_) => LockText::Half(command),
                    // A part of a name is taken out again.
                    Struck::Refused => LockText::Empty,
                };
                host.name_lock(file, text, now);
                context.observe(Note::LockNamed {
                    command,
                    over,
                    whole,
                });
                if over {
                    Step::ReadLog
                } else {
                    Step::TakeLock
                }
            }
            Step::OpenLock => {
                process.file = host.at_path();
                if process.file.is_some() {
                    Step::TakeLock
                } else {
                    return self.wait(context, process, now).map(Some);
                }
            }
            Step::TakeLock => {
                let taken = host.take_lock(process.file.expect("a lock file is open"), command);
                context.observe(Note::LockTaken { command, taken });
                if !taken {
                    return self.wait(context, process, now).map(Some);
                }
                Step::CheckLock
            }
            Step::CheckLock => {
                let file = process.file.expect("a lock file is open");
                let judged = match host.text(file) {
                    _ if host.at_path() != Some(file) => Judged::Elsewhere,
                    LockText::Whole(owner) if owner == command => Judged::Own,
                    LockText::Empty if process.made => Judged::Own,
                    LockText::Whole(owner) => Judged::Dead(owner),
                    _ if process.settled => Judged::Settled,
                    _ => Judged::Unsettled,
                };
                context.observe(Note::LockJudged { command, judged });
                match judged {
                    Judged::Own => Step::ReadLog,
                    Judged::Dead(_) | Judged::Settled => Step::TakeOver,
                    Judged::Elsewhere => {
                        host.let_go(command);
                        Step::LookLock
                    }
                    Judged::Unsettled => {
                        host.let_go(command);
                        return self.wait(context, process, now).map(Some);
                    }
                }
            }
            Step::ReadLog => {
                let state = state_of(host);
                context.observe(Note::LogRead { command, state });
                match host.log.read() {
                    Err(state) => refuse(process, Why::Log(state), true),
                    Ok(entries) => {
                        process.entries = entries;
                        Step::ReadClock
                    }
                }
            }
            Step::ReadClock => {
                let (last, time) = (process.entries.last(), now + self.clock);
                let behind = last.map_or(0, |e| e.at - time);
                if behind > 0 {
                    if behind > self.patience(process, now) {
                        let next = refuse(process, Why::ClockBehind, true);
                        self.schedule(context)?;
                        return Ok(Some(next));
                    }
                    if !process.clock_noted {
                        process.clock_noted = true;
                        context.observe(Note::ClockBehind {
                            command,
                            by: behind,
                        });
                    }
                    context.start_timer(STEP, behind.min(POLL))?;
                    return Ok(Some(Step::ReadClock));
                }
                process.entry = Some(Rc::new(Entry {
                    seq: last.map_or(0, |e| e.seq + 1),
                    at: time,
                    parent: last.map(|e| e.command),
                    command,
                    record: process.line.record().expect("it has a record").clone(),
                }));
                match process.line {
                    Command::Gate(..) => Step::PrepareDecision,
                    _ if Self::revoked(process) => refuse(process, Why::Revoked, true),
                    _ => Step::OpenLog,
                }
            }
            Step::PrepareDecision => {
                if whole {
                    context.observe(Note::DecisionPrepared { command });
                }
                if Self::rolled_back(process) {
                    refuse(process, Why::RolledBack, true)
                } else if !whole {
                    refuse(process, Why::NotLogged, true)
                } else if Self::revoked(process) {
                    refuse(process, Why::Revoked, true)
                } else {
                    Step::OpenLog
                }
            }
            Step::OpenLog => {
                let created = !host.log.exists();
                host.log.create();
                context.observe(Note::LogOpened { command, created });
                Step::WriteEntry
            }
            Step::WriteEntry => {
                let entry = process.entry.clone().expect("the clock was read");
                let fresh = host.log.is_open();
                let part = match struck {
                    Struck::Not => Part::All,
                    Struck::CutShort(part) => part,
                    Struck::Refused => Part::Half,
                };
                process.before = Some(host.log.clone());
                host.write_entry(&entry, fresh, part);
                context.observe(Note::EntryWritten { entry, fresh, part });
                if whole {
                    Step::Sync
                } else {
                    Step::TakeBack
                }
            }
            Step::WriteNewline => unreachable!("it is the end of write-entry"),
            Step::Sync => {
                if whole {
                    context.observe(Note::Synced { command });
                    match &process.line {
                        Command::Gate(verdict, _) => {
                            process.result = (verdict.exit_code(), Why::Done);
                            Step::WriteDecision
                        }
                        _ => Step::RereadLock,
                    }
                } else {
                    Step::TakeBack
                }
            }
            Step::TakeBack => {
                if whole {
                    host.take_back(process.before.take().expect("something was written"));
                    context.observe(Note::TakenBack { command });
                    refuse(process, Why::NotLogged, true)
                } else {
                    refuse(process, Why::LeftInLog, true)
                }
            }
            Step::WriteDecision => {
                context.observe(Note::DecisionWritten { command });
                Step::RereadLock
            }
            Step::RereadLock => {
                let own = process.file.is_some() && host.at_path() == process.file;
                context.observe(Note::LockReread { command, own });
                if own {
                    Step::RemoveLock
                } else {
                    host.let_go(command);
                    Step::Exit
                }
            }
            Step::RemoveLock => {
                let removed = host.remove_lock();
                host.let_go(command);
                context.observe(Note::LockRemoved { command, removed });
                Step::Exit
            }
            Step::VerifyRead => {
                if Self::waits_for_tail(host, process, now) {
                    context.start_timer(STEP, POLL)?;
                    return Ok(Some(Step::VerifyRead));
                }
                let state = host.log.verify();
                context.observe(Note::Verified { command, state });
                process.result = match state {
                    State::Valid => (0, Why::Done),
                    State::Invalid => (1, Why::Log(state)),
                    State::None | State::Unreadable => (2, Why::Log(state)),
                };
                Step::Exit
            }
            Step::Exit => {
                let (code, why) = process.result;
                context.observe(Note::Exited { command, code, why });
                return Ok(None);
            }
        };
        self.schedule(context)?;
        Ok(Some(next))
    }
}

impl NodeBehavior<RepairedLog> for Writer {
    fn on_message(
        &mut self,
        context: &mut NodeContext<'_, RepairedLog>,
        _message: &Message<Body>,
    ) -> Result<()> {
        state(format!("{} was sent a message", context.self_id()))
    }

    fn on_input(&mut self, context: &mut NodeContext<'_, RepairedLog>, input: &Body) -> Result<()> {
        match input {
            Body::Clock { by } => {
                self.clock += by;
                Ok(())
            }
            Body::Run { command, line } => {
                self.queue.push_back((*command, line.clone()));
                match self.process {
                    None => self.start_next(context),
                    Some(_) => Ok(()),
                }
            }
        }
    }

    fn on_timer(&mut self, context: &mut NodeContext<'_, RepairedLog>, _timer: &str) -> Result<()> {
        let now = context.now()?.ticks() as i64;
        let Some(mut process) = self.process.take() else {
            return state(format!(
                "{} has no command to go on with",
                context.self_id()
            ));
        };
        let (command, here) = (process.command, process.next);
        let paused = self.struck(
            |s| matches!(s, Strike::Pause { at, before, .. } if *at <= now && *before == here),
        );
        if let Some(Strike::Pause { before, ticks, .. }) = paused {
            context.observe(Note::Paused {
                command,
                before,
                ticks,
            });
            self.process = Some(process);
            return context.start_timer(STEP, ticks);
        }
        // The end of the one write is a step only for a kill.
        let writes = here == Step::WriteEntry;
        let killed = self.struck(|s| {
            matches!(s, Strike::Kill { at, when, step } if *at <= now
                && (*step == here && *when != When::After
                    || writes && *step == Step::WriteNewline && *when == When::Before))
        });
        let mut kill = match killed {
            Some(Strike::Kill { when, step, .. }) => Some((when, step)),
            _ => None,
        };
        if kill != Some((When::Before, here)) {
            let struck = match kill {
                Some((_, Step::WriteNewline)) => Struck::CutShort(Part::NoNewline),
                Some(_) => Struck::CutShort(Part::Half),
                None => match self.struck(
                    |s| matches!(s, Strike::Fail { at, step } if *at <= now && *step == here),
                ) {
                    Some(_) => Struck::Refused,
                    None => Struck::Not,
                },
            };
            let next = self.perform(context, &mut process, now, struck)?;
            if kill.is_none() {
                let after = self.struck(|s| {
                    matches!(s, Strike::Kill { at, when: When::After, step } if *at <= now && *step == here)
                });
                kill = after.map(|_| (When::After, here));
            }
            match next {
                // Ended by itself, so there is nothing left to kill.
                None => return self.start_next(context),
                Some(next) => process.next = next,
            }
        }
        match kill {
            Some((when, step)) => {
                context.cancel_timer(STEP)?;
                self.die(context, command, when, step)
            }
            None => {
                self.process = Some(process);
                Ok(())
            }
        }
    }
}
