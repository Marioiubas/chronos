//! A model of CodeProof's transparency log (ADR-0069, L1), read from `src/accept/translog.rs` and the log's part of
//! `src/accept_cli.rs` at commit `17f3220` (1.0.0-rc.5, not tagged). It is modeled behavior: a reading of the source,
//! not the CodeProof code, and a run of it is a simulated result, never a measurement of a real system.
//!
//! The parts are one log file, one lock file beside it, and one to three writers on one host. A writer is a node that
//! runs commands one after the other, each in a process of its own. **A tick is one step, and a step is one operation
//! on a file** ([`Step`]); ticks say in which order things happen and never how long they take. The commands are
//! `audit append` (with a revocation as one of its records), `gate --log`, and `audit verify-log`.
//!
//! Hashes and signatures are assumed to work: an entry names the entry it links to, and the key a record relies on is a
//! word.

pub mod check;
pub mod file;
pub mod outcome;
pub mod repaired;
pub mod scenario;
pub mod writer;

#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod tests;

use crate::network::{MessageBody, Protocol};
use std::fmt;
use std::rc::Rc;

/// The model's name in a `chronos-scenario/1` file.
pub const MODEL: &str = "codeproof-log-1.0.0-rc.5";
/// The source it was read from: a campaign research pin, never an acceptance pin.
pub const MODEL_SOURCE: &str =
    "codeproof@17f32201b9972f4e4c2ec7331f5786f0f3831b12 (1.0.0-rc.5, not tagged)";

/// How many ticks a writer sleeps before it tries a held lock again: 20 ms in the source, there many times a step.
pub const POLL: i64 = 10;

/// What a logged record is, `KINDS` in the source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Decision,
    Approval,
    Policy,
    Revocation,
}

impl Kind {
    pub const ALL: [Kind; 4] = [
        Kind::Decision,
        Kind::Approval,
        Kind::Policy,
        Kind::Revocation,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Kind::Decision => "decision",
            Kind::Approval => "approval",
            Kind::Policy => "policy",
            Kind::Revocation => "revocation",
        }
    }
}

/// A record, reduced to what the log's rules read in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub kind: Kind,
    /// The key whose signature it relies on; for a revocation, the key it revokes.
    pub key: Option<String>,
    /// The policy layer a decision used and that layer's serial. The layer is signed with `key`.
    pub layer: Option<(String, u64)>,
}

impl fmt::Display for Record {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.kind.word())?;
        if let Some(key) = &self.key {
            write!(f, " key {key}")?;
        }
        if let Some((name, serial)) = &self.layer {
            write!(f, " layer {name}@{serial}")?;
        }
        Ok(())
    }
}

/// What a gate decides about the change, before it logs the decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Accept,
    Block,
    Escalate,
}

impl Verdict {
    pub const ALL: [Verdict; 3] = [Verdict::Accept, Verdict::Block, Verdict::Escalate];

    pub fn word(self) -> &'static str {
        match self {
            Verdict::Accept => "accept",
            Verdict::Block => "block",
            Verdict::Escalate => "escalate",
        }
    }

    /// `docs/EXIT_CODES.md`.
    pub fn exit_code(self) -> i64 {
        match self {
            Verdict::Accept => 0,
            Verdict::Block => 1,
            Verdict::Escalate => 3,
        }
    }
}

/// One command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `audit append`.
    Append(Record),
    /// `gate --log`: its record is a decision.
    Gate(Verdict, Record),
    /// `audit verify-log`, which takes no lock.
    Verify,
}

impl Command {
    /// The record it wants in the log.
    pub fn record(&self) -> Option<&Record> {
        match self {
            Command::Append(record) | Command::Gate(_, record) => Some(record),
            Command::Verify => None,
        }
    }
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Command::Append(record) => write!(f, "append {record}"),
            Command::Gate(verdict, record) => write!(f, "gate {} {record}", verdict.word()),
            Command::Verify => write!(f, "verify"),
        }
    }
}

/// A line of the log. Entries are told apart by the command that wrote them, which stands for the hash: two entries
/// have the same `parent` or not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub seq: u64,
    /// The writer's wall clock when it read the log.
    pub at: i64,
    /// The entry it links to; `None` is the source's `GENESIS`.
    pub parent: Option<u64>,
    pub command: u64,
    pub record: Record,
}

/// One operation of a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The gate reads and verifies the log before it decides.
    GateRead,
    /// `--decision-out`.
    WriteDecision,
    /// `create_new` on the lock file, whether or not it succeeds.
    CreateLock,
    /// Pid, host, time and namespace, with the file's sync.
    WriteLock,
    /// A held lock's text, and whether its process still exists.
    ReadHolder,
    /// The same text again, just before the lock is removed.
    RereadHolder,
    /// Removing a dead writer's lock.
    TakeOver,
    /// The append reads and verifies the log, under the lock. It reads its clock here.
    ReadLog,
    WriteEntry,
    WriteNewline,
    Sync,
    /// Is the lock still this writer's own?
    RereadLock,
    RemoveLock,
    /// `verify-log` reads the log.
    VerifyRead,
    /// The process prints its result and ends.
    Exit,
}

impl Step {
    pub const ALL: [Step; 15] = [
        Step::GateRead,
        Step::WriteDecision,
        Step::CreateLock,
        Step::WriteLock,
        Step::ReadHolder,
        Step::RereadHolder,
        Step::TakeOver,
        Step::ReadLog,
        Step::WriteEntry,
        Step::WriteNewline,
        Step::Sync,
        Step::RereadLock,
        Step::RemoveLock,
        Step::VerifyRead,
        Step::Exit,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Step::GateRead => "gate-read",
            Step::WriteDecision => "write-decision",
            Step::CreateLock => "create-lock",
            Step::WriteLock => "write-lock",
            Step::ReadHolder => "read-holder",
            Step::RereadHolder => "reread-holder",
            Step::TakeOver => "take-over",
            Step::ReadLog => "read-log",
            Step::WriteEntry => "write-entry",
            Step::WriteNewline => "write-newline",
            Step::Sync => "sync",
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
        matches!(self, Step::WriteLock | Step::WriteEntry)
    }
}

/// Where in a step a writer is killed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Before,
    /// Half the text is in the file.
    During,
    After,
}

impl When {
    pub const ALL: [When; 3] = [When::Before, When::During, When::After];

    pub fn word(self) -> &'static str {
        match self {
            When::Before => "before",
            When::During => "during",
            When::After => "after",
        }
    }
}

/// What a reader finds in the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// There is no file. An append then starts one.
    None,
    Valid,
    /// Every line is an entry, but they are not one chain.
    Invalid,
    /// A line is not an entry.
    Unreadable,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::None => "none",
            State::Valid => "valid",
            State::Invalid => "INVALID",
            State::Unreadable => "unreadable",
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
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Why::Done => write!(f, "done"),
            Why::Locked => write!(f, "locked"),
            Why::Log(state) => write!(f, "log-{}", state.word()),
            Why::Revoked => write!(f, "revoked-key"),
            Why::RolledBack => write!(f, "rolled-back-layer"),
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
    DecisionWritten {
        command: u64,
    },
    LockTried {
        command: u64,
        created: bool,
    },
    LockWritten {
        command: u64,
        whole: bool,
    },
    HolderRead {
        command: u64,
        holder: Option<u64>,
        gone: bool,
    },
    HolderReread {
        command: u64,
        same: bool,
    },
    TakenOver {
        command: u64,
        removed: bool,
    },
    LogRead {
        command: u64,
        state: State,
    },
    EntryWritten {
        entry: Rc<Entry>,
        whole: bool,
    },
    NewlineWritten {
        command: u64,
    },
    Synced {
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
            Note::DecisionWritten { command } => write!(f, "DecisionWritten[command={command}]"),
            Note::LockTried { command, created } => {
                write!(f, "LockTried[command={command}, created={created}]")
            }
            Note::LockWritten { command, whole } => {
                write!(f, "LockWritten[command={command}, whole={whole}]")
            }
            Note::HolderRead {
                command,
                holder,
                gone,
            } => {
                write!(f, "HolderRead[command={command}, holder=")?;
                match holder {
                    Some(holder) => write!(f, "{holder}")?,
                    None => write!(f, "unreadable")?,
                }
                write!(f, ", gone={gone}]")
            }
            Note::HolderReread { command, same } => {
                write!(f, "HolderReread[command={command}, same={same}]")
            }
            Note::TakenOver { command, removed } => {
                write!(f, "TakenOver[command={command}, removed={removed}]")
            }
            Note::LogRead { command, state } => {
                write!(f, "LogRead[command={command}, log={}]", state.word())
            }
            Note::EntryWritten { entry, whole } => {
                write!(
                    f,
                    "EntryWritten[command={}, seq={}, clock={}, parent=",
                    entry.command, entry.seq, entry.at
                )?;
                match entry.parent {
                    Some(parent) => write!(f, "{parent}")?,
                    None => write!(f, "none")?,
                }
                write!(f, ", record={}, whole={whole}]", entry.record)
            }
            Note::NewlineWritten { command } => write!(f, "NewlineWritten[command={command}]"),
            Note::Synced { command } => write!(f, "Synced[command={command}]"),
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

/// What reaches a writer from outside. Writers send each other nothing: they meet only in the two files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    Run {
        command: u64,
        line: Command,
    },
    /// The writer's wall clock moves.
    Clock {
        by: i64,
    },
}

impl fmt::Display for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Body::Run { command, line } => write!(f, "Run[command={command}, line={line}]"),
            Body::Clock { by } => write!(f, "Clock[by={by}]"),
        }
    }
}

impl MessageBody for Body {}

/// The model's messages and notes on the Chronos network.
#[derive(Debug)]
pub struct CodeProofLog;

impl Protocol for CodeProofLog {
    type Body = Body;
    type Note = Note;
}
