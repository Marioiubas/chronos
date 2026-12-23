//! One writer: it runs its commands one after the other, one [`Step`] at a time, in the order of CodeProof's
//! `translog::append`, `Lock::acquire`, `Drop for Lock`, and `run_gate`.

use super::file::{floor, revocations, Host, LockText};
use super::{Body, CodeProofLog, Command, Entry, Note, State, Step, When, Why, POLL};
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
    Kill { at: i64, when: When, step: Step },
    Pause { at: i64, before: Step, ticks: i64 },
}

/// The process of the command being run.
#[derive(Debug)]
struct Process {
    command: u64,
    line: Command,
    next: Step,
    /// When it first tried the lock.
    waiting_since: Option<i64>,
    /// The lock text it decided to take over.
    holder: LockText,
    entry: Option<Rc<Entry>>,
    result: (i64, Why),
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

    fn schedule(&self, context: &mut NodeContext<'_, CodeProofLog>) -> Result<()> {
        let more = match self.jitter {
            0 => 0,
            jitter => context.draw(jitter + 1)?,
        };
        context.start_timer(STEP, 1 + more)
    }

    fn start_next(&mut self, context: &mut NodeContext<'_, CodeProofLog>) -> Result<()> {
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
                Command::Append(_) => Step::CreateLock,
                Command::Gate(..) => Step::GateRead,
                Command::Verify => Step::VerifyRead,
            },
            line,
            waiting_since: None,
            holder: LockText::Empty,
            entry: None,
            result: (0, Why::Done),
        });
        self.schedule(context)
    }

    /// Takes the first kill that strikes here, if there is one.
    fn killed(&mut self, now: i64, whens: &[When], here: Step) -> Option<When> {
        let i = self.strikes.iter().position(|s| {
            matches!(s, Strike::Kill { at, when, step }
                if *at <= now && whens.contains(when) && *step == here)
        })?;
        match self.strikes.remove(i) {
            Strike::Kill { when, .. } => Some(when),
            Strike::Pause { .. } => unreachable!("a kill was found"),
        }
    }

    fn paused(&mut self, now: i64, here: Step) -> Option<i64> {
        let i = self.strikes.iter().position(
            |s| matches!(s, Strike::Pause { at, before, .. } if *at <= now && *before == here),
        )?;
        match self.strikes.remove(i) {
            Strike::Pause { ticks, .. } => Some(ticks),
            Strike::Kill { .. } => unreachable!("a pause was found"),
        }
    }

    /// The process is gone, its lock and its half-done work stay.
    fn die(
        &mut self,
        context: &mut NodeContext<'_, CodeProofLog>,
        command: u64,
        when: When,
        step: Step,
    ) -> Result<()> {
        context.observe(Note::Killed {
            command,
            when,
            step,
        });
        self.host.borrow_mut().end_process(command);
        self.process = None;
        self.start_next(context)
    }

    /// Does one step and says which comes next; `None` when the process has ended.
    fn perform(
        &self,
        context: &mut NodeContext<'_, CodeProofLog>,
        process: &mut Process,
        now: i64,
        whole: bool,
    ) -> Result<Option<Step>> {
        let command = process.command;
        let mut host = self.host.borrow_mut();
        // Ends the command with this result: at once, or, when it holds the lock, by way of `Drop for Lock`.
        let refuse = |process: &mut Process, why: Why, holds_lock: bool| {
            process.result = (2, why);
            if holds_lock {
                Step::RereadLock
            } else {
                Step::Exit
            }
        };
        let next = match process.next {
            Step::GateRead => {
                let read = host.log.read();
                context.observe(Note::GateRead {
                    command,
                    state: match &read {
                        _ if !host.log.exists() => State::None,
                        Ok(_) => State::Valid,
                        Err(state) => *state,
                    },
                });
                let record = process.line.record().expect("a gate has a record");
                match read {
                    Err(state) => refuse(process, Why::Log(state), false),
                    Ok(entries) => {
                        let key = record.key.as_deref();
                        let revoked =
                            key.is_some_and(|key| revocations(&entries).contains_key(key));
                        let old = record.layer.as_ref().is_some_and(|(name, serial)| {
                            floor(&entries, name, key).is_some_and(|floor| *serial < floor)
                        });
                        if revoked {
                            refuse(process, Why::Revoked, false)
                        } else if old {
                            refuse(process, Why::RolledBack, false)
                        } else {
                            Step::WriteDecision
                        }
                    }
                }
            }
            Step::WriteDecision => {
                context.observe(Note::DecisionWritten { command });
                Step::CreateLock
            }
            Step::CreateLock => {
                process.waiting_since.get_or_insert(now);
                let created = host.create_lock(command);
                context.observe(Note::LockTried { command, created });
                if created {
                    Step::WriteLock
                } else {
                    Step::ReadHolder
                }
            }
            Step::WriteLock => {
                host.write_lock(command, whole);
                context.observe(Note::LockWritten { command, whole });
                Step::ReadLog
            }
            Step::ReadHolder => {
                process.holder = host.lock_text();
                // Only a whole text names a process, and only on this host. Unreadable counts as alive.
                let holder = match process.holder {
                    LockText::Whole(holder) => Some(holder),
                    LockText::Empty | LockText::Half(_) => None,
                };
                let gone = holder.is_some_and(|holder| host.is_gone(holder));
                context.observe(Note::HolderRead {
                    command,
                    holder,
                    gone,
                });
                if gone {
                    Step::RereadHolder
                } else if now - process.waiting_since.unwrap_or(now) > self.lock_wait {
                    refuse(process, Why::Locked, false)
                } else {
                    context.start_timer(STEP, POLL)?;
                    return Ok(Some(Step::CreateLock));
                }
            }
            Step::RereadHolder => {
                let same = host.lock_text() == process.holder;
                context.observe(Note::HolderReread { command, same });
                if same {
                    Step::TakeOver
                } else {
                    Step::CreateLock
                }
            }
            Step::TakeOver => {
                // The file at the path now, which need not be the one that was read.
                let removed = host.remove_lock();
                context.observe(Note::TakenOver { command, removed });
                Step::CreateLock
            }
            Step::ReadLog => {
                let read = host.log.read();
                context.observe(Note::LogRead {
                    command,
                    state: match &read {
                        _ if !host.log.exists() => State::None,
                        Ok(_) => State::Valid,
                        Err(state) => *state,
                    },
                });
                let record = process.line.record().expect("an append has a record");
                match read {
                    Err(state) => refuse(process, Why::Log(state), true),
                    Ok(entries)
                        if record.kind != super::Kind::Revocation
                            && record
                                .key
                                .as_deref()
                                .is_some_and(|k| revocations(&entries).contains_key(k)) =>
                    {
                        refuse(process, Why::Revoked, true)
                    }
                    Ok(entries) => {
                        let last = entries.last();
                        process.entry = Some(Rc::new(Entry {
                            seq: last.map_or(0, |e| e.seq + 1),
                            at: now + self.clock,
                            parent: last.map(|e| e.command),
                            command,
                            record: record.clone(),
                        }));
                        Step::WriteEntry
                    }
                }
            }
            Step::WriteEntry => {
                let entry = process.entry.clone().expect("the log was read");
                host.log.write_entry(Rc::clone(&entry), whole);
                context.observe(Note::EntryWritten { entry, whole });
                Step::WriteNewline
            }
            Step::WriteNewline => {
                host.log.write_newline();
                context.observe(Note::NewlineWritten { command });
                Step::Sync
            }
            Step::Sync => {
                context.observe(Note::Synced { command });
                process.result = match &process.line {
                    Command::Gate(verdict, _) => (verdict.exit_code(), Why::Done),
                    _ => (0, Why::Done),
                };
                Step::RereadLock
            }
            Step::RereadLock => {
                let own = host.lock_text() == LockText::Whole(command);
                context.observe(Note::LockReread { command, own });
                if own {
                    Step::RemoveLock
                } else {
                    Step::Exit
                }
            }
            Step::RemoveLock => {
                let removed = host.remove_lock();
                context.observe(Note::LockRemoved { command, removed });
                Step::Exit
            }
            Step::VerifyRead => {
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
                host.end_process(command);
                return Ok(None);
            }
        };
        self.schedule(context)?;
        Ok(Some(next))
    }
}

impl NodeBehavior<CodeProofLog> for Writer {
    fn on_message(
        &mut self,
        context: &mut NodeContext<'_, CodeProofLog>,
        _message: &Message<Body>,
    ) -> Result<()> {
        state(format!("{} was sent a message", context.self_id()))
    }

    fn on_input(
        &mut self,
        context: &mut NodeContext<'_, CodeProofLog>,
        input: &Body,
    ) -> Result<()> {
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

    fn on_timer(
        &mut self,
        context: &mut NodeContext<'_, CodeProofLog>,
        _timer: &str,
    ) -> Result<()> {
        let now = context.now()?.ticks() as i64;
        let Some(mut process) = self.process.take() else {
            return state(format!(
                "{} has no command to go on with",
                context.self_id()
            ));
        };
        let (command, step) = (process.command, process.next);
        if let Some(ticks) = self.paused(now, step) {
            context.observe(Note::Paused {
                command,
                before: step,
                ticks,
            });
            self.process = Some(process);
            return context.start_timer(STEP, ticks);
        }
        let mut when = self.killed(now, &[When::Before, When::During], step);
        if when != Some(When::Before) {
            let whole = when.is_none();
            let next = self.perform(context, &mut process, now, whole)?;
            when = when.or_else(|| self.killed(now, &[When::After], step));
            match next {
                // Ended by itself, so there is nothing left to kill.
                None => return self.start_next(context),
                Some(next) => process.next = next,
            }
        }
        match when {
            Some(when) => {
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
