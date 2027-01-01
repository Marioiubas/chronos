//! A model of CodeProof's transparency log after its repair (ADR-0077), read from `src/accept/log_lock.rs`,
//! `src/accept/translog.rs` and the log's part of `src/accept_cli.rs` at commit `8cf309c` (1.0.0-rc.14). It is modeled
//! behavior: a reading of the source, not the CodeProof code, and a run of it is a simulated result.
//!
//! The commands, the records and the log file are those of the older model ([`super`]). What is new is how a writer
//! comes to the log: the operating system holds a lock on the lock file, and lets it go when the writer ends. A writer
//! then looks whether that file is still the one at the path and whom it names. One entry is one write, and a write
//! that fails is taken back.

pub mod check;
pub mod host;
pub mod outcome;
pub mod scenario;
pub mod writer;

#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod tests;

use super::{Body, Command, Entry, State, When};
use crate::network::Protocol;
use std::fmt;
use std::rc::Rc;

/// The model's name in a `chronos-scenario/1` file.
pub const MODEL: &str = "codeproof-log-1.0.0-rc.14";
/// The source it was read from: a campaign research pin, never an acceptance pin.
pub const MODEL_SOURCE: &str =
    "codeproof@8cf309c6cac0bf36a20a95d7cdd84220ee82aae3 (1.0.0-rc.14, main on 2027-01-01)";

/// How many ticks a lock file must be seen to name nobody before a writer takes it: five seconds in the source, and
/// more than that passes.
pub const SETTLE: i64 = 500;
/// How many ticks a reader gives an incomplete last line that does not grow: one second in the source.
pub const TAIL: i64 = 100;

/// One operation of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The gate reads and verifies the log before it decides.
    GateRead,
    /// Is a lock file there, and does it name nobody?
    LookLock,
    /// `create_new` on the lock file, whether or not it succeeds.
    CreateLock,
    /// The name of the writer that created it.
    WriteLock,
    /// Opening the lock file that another writer created.
    OpenLock,
    /// `flock` on the open lock file.
    TakeLock,
    /// Is this file still the one at the path, and whom does it name?
    CheckLock,
    /// Putting its own name over a dead writer's.
    TakeOver,
    /// The append reads and verifies the log, under the lock.
    ReadLog,
    /// The clock against the last entry's time, and the time of the new entry.
    ReadClock,
    /// The gate looks at floors and revocations again, and makes the file it will put at `--decision-out`.
    PrepareDecision,
    /// Opening the log to append, which creates it.
    OpenLog,
    WriteEntry,
    /// The last byte of that same write. Only a kill can come between the two.
    WriteNewline,
    Sync,
    /// Cutting off what a failed write left.
    TakeBack,
    /// The prepared file gets its name, `--decision-out`.
    WriteDecision,
    /// Is the lock file at the path still this writer's own?
    RereadLock,
    RemoveLock,
    /// `verify-log` reads the log.
    VerifyRead,
    /// The process prints its result and ends.
    Exit,
}

impl Step {
    pub const ALL: [Step; 21] = [
        Step::GateRead,
        Step::LookLock,
        Step::CreateLock,
        Step::WriteLock,
        Step::OpenLock,
        Step::TakeLock,
        Step::CheckLock,
        Step::TakeOver,
        Step::ReadLog,
        Step::ReadClock,
        Step::PrepareDecision,
        Step::OpenLog,
        Step::WriteEntry,
        Step::WriteNewline,
        Step::Sync,
        Step::TakeBack,
        Step::WriteDecision,
        Step::RereadLock,
        Step::RemoveLock,
        Step::VerifyRead,
        Step::Exit,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Step::GateRead => "gate-read",
            Step::LookLock => "look-lock",
            Step::CreateLock => "create-lock",
            Step::WriteLock => "write-lock",
            Step::OpenLock => "open-lock",
            Step::TakeLock => "take-lock",
            Step::CheckLock => "check-lock",
            Step::TakeOver => "take-over",
            Step::ReadLog => "read-log",
            Step::ReadClock => "read-clock",
            Step::PrepareDecision => "prepare-decision",
            Step::OpenLog => "open-log",
            Step::WriteEntry => "write-entry",
            Step::WriteNewline => "write-newline",
            Step::Sync => "sync",
            Step::TakeBack => "take-back",
            Step::WriteDecision => "write-decision",
            Step::RereadLock => "reread-lock",
            Step::RemoveLock => "remove-lock",
            Step::VerifyRead => "verify-read",
            Step::Exit => "exit",
        }
    }

    pub fn named(word: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.word() == word)
    }

    /// Whether the step writes text that a writer killed during it leaves cut short.
    pub fn is_cut_short(self) -> bool {
        matches!(self, Step::WriteLock | Step::TakeOver | Step::WriteEntry)
    }

    /// Whether the disk can refuse the step in this model.
    pub fn can_fail(self) -> bool {
        matches!(
            self,
            Step::WriteLock
                | Step::TakeOver
                | Step::PrepareDecision
                | Step::WriteEntry
                | Step::Sync
                | Step::TakeBack
        )
    }
}

/// How much of an entry's one write is in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Half,
    /// All but the last byte.
    NoNewline,
    All,
}

impl Part {
    pub fn word(self) -> &'static str {
        match self {
            Part::Half => "half",
            Part::NoNewline => "no-newline",
            Part::All => "all",
        }
    }
}

/// What a writer makes of a lock file that it has locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judged {
    /// Another file is at the path, or none.
    Elsewhere,
    /// It is the writer's own.
    Own,
    /// It names a writer, which has let go of it.
    Dead(u64),
    /// It names nobody, and has for long enough.
    Settled,
    /// It names nobody, and somebody may still be about to write a name.
    Unsettled,
}

impl fmt::Display for Judged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Judged::Elsewhere => write!(f, "elsewhere"),
            Judged::Own => write!(f, "own"),
            Judged::Dead(owner) => write!(f, "dead-{owner}"),
            Judged::Settled => write!(f, "nameless-settled"),
            Judged::Unsettled => write!(f, "nameless"),
        }
    }
}

/// Why a command ended as it did: what it prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    Done,
    /// The lock stayed held for the whole wait.
    Locked,
    /// The log does not verify, cannot be read, or, for `verify-log`, is not there.
    Log(State),
    /// The record or the gate relies on a key revoked in the log.
    Revoked,
    /// The gate was given an older policy layer than the log has.
    RolledBack,
    /// The clock is behind the last entry, by more than the writer may still wait.
    ClockBehind,
    /// The disk refused, and nothing of the record is in the log.
    NotLogged,
    /// The disk refused, and refused to take back what was written. The message says what is left.
    LeftInLog,
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Why::Done => write!(f, "done"),
            Why::Locked => write!(f, "locked"),
            Why::Log(state) => write!(f, "log-{}", state.word()),
            Why::Revoked => write!(f, "revoked-key"),
            Why::RolledBack => write!(f, "rolled-back-layer"),
            Why::ClockBehind => write!(f, "clock-behind"),
            Why::NotLogged => write!(f, "not-logged"),
            Why::LeftInLog => write!(f, "left-in-log"),
        }
    }
}

/// What the trace records: each command's start, steps and end, and the faults that struck it. `command` is the
/// command's number in the workload, from 1, and stands for its process id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Started {
        command: u64,
        line: Command,
    },
    GateRead {
        command: u64,
        state: State,
    },
    LockTried {
        command: u64,
        created: bool,
    },
    /// Its name is in the lock file it created, or over the one it found.
    LockNamed {
        command: u64,
        over: bool,
        whole: bool,
    },
    LockTaken {
        command: u64,
        taken: bool,
    },
    LockJudged {
        command: u64,
        judged: Judged,
    },
    LogRead {
        command: u64,
        state: State,
    },
    /// It waits for its clock to reach the last entry's time.
    ClockBehind {
        command: u64,
        by: i64,
    },
    DecisionPrepared {
        command: u64,
    },
    LogOpened {
        command: u64,
        created: bool,
    },
    EntryWritten {
        entry: Rc<Entry>,
        /// It begins with the newline that the line before it did not have.
        fresh: bool,
        part: Part,
    },
    Synced {
        command: u64,
    },
    TakenBack {
        command: u64,
    },
    DecisionWritten {
        command: u64,
    },
    LockReread {
        command: u64,
        own: bool,
    },
    LockRemoved {
        command: u64,
        removed: bool,
    },
    Verified {
        command: u64,
        state: State,
    },
    Paused {
        command: u64,
        before: Step,
        ticks: i64,
    },
    /// The disk refuses this step.
    Failed {
        command: u64,
        step: Step,
    },
    Killed {
        command: u64,
        when: When,
        step: Step,
    },
    Exited {
        command: u64,
        code: i64,
        why: Why,
    },
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Note::Started { command, line } => write!(f, "Started[command={command}, line={line}]"),
            Note::GateRead { command, state } => {
                write!(f, "GateRead[command={command}, log={}]", state.word())
            }
            Note::LockTried { command, created } => {
                write!(f, "LockTried[command={command}, created={created}]")
            }
            Note::LockNamed {
                command,
                over,
                whole,
            } => write!(
                f,
                "LockNamed[command={command}, over={over}, whole={whole}]"
            ),
            Note::LockTaken { command, taken } => {
                write!(f, "LockTaken[command={command}, taken={taken}]")
            }
            Note::LockJudged { command, judged } => {
                write!(f, "LockJudged[command={command}, file={judged}]")
            }
            Note::LogRead { command, state } => {
                write!(f, "LogRead[command={command}, log={}]", state.word())
            }
            Note::ClockBehind { command, by } => {
                write!(f, "ClockBehind[command={command}, by={by}]")
            }
            Note::DecisionPrepared { command } => write!(f, "DecisionPrepared[command={command}]"),
            Note::LogOpened { command, created } => {
                write!(f, "LogOpened[command={command}, created={created}]")
            }
            Note::EntryWritten { entry, fresh, part } => {
                write!(
                    f,
                    "EntryWritten[command={}, seq={}, clock={}, parent=",
                    entry.command, entry.seq, entry.at
                )?;
                match entry.parent {
                    Some(parent) => write!(f, "{parent}")?,
                    None => write!(f, "none")?,
                }
                write!(
                    f,
                    ", record={}, fresh={fresh}, part={}]",
                    entry.record,
                    part.word()
                )
            }
            Note::Synced { command } => write!(f, "Synced[command={command}]"),
            Note::TakenBack { command } => write!(f, "TakenBack[command={command}]"),
            Note::DecisionWritten { command } => write!(f, "DecisionWritten[command={command}]"),
            Note::LockReread { command, own } => {
                write!(f, "LockReread[command={command}, own={own}]")
            }
            Note::LockRemoved { command, removed } => {
                write!(f, "LockRemoved[command={command}, removed={removed}]")
            }
            Note::Verified { command, state } => {
                write!(f, "Verified[command={command}, log={}]", state.word())
            }
            Note::Paused {
                command,
                before,
                ticks,
            } => write!(
                f,
                "Paused[command={command}, before={}, ticks={ticks}]",
                before.word()
            ),
            Note::Failed { command, step } => {
                write!(f, "Failed[command={command}, step={}]", step.word())
            }
            Note::Killed {
                command,
                when,
                step,
            } => write!(
                f,
                "Killed[command={command}, {}={}]",
                when.word(),
                step.word()
            ),
            Note::Exited { command, code, why } => {
                write!(f, "Exited[command={command}, code={code}, why={why}]")
            }
        }
    }
}

/// The model's messages and notes on the Chronos network.
#[derive(Debug)]
pub struct RepairedLog;

impl Protocol for RepairedLog {
    type Body = Body;
    type Note = Note;
}
