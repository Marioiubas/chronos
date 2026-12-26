//! A model of Sandbox's authority records (ADR-0070, S1), read from `code/crates/brokerd` and `code/crates/broker-cli`
//! at commit `b5bd38c`, at `5b294e4`, which repairs what the first reading found, at `4ede5de`, `main` with all the
//! repairs that followed, at `169912a`, which repairs what was found there, and at `5cf2305`, `main` after that
//! ([`Model`]). It is modeled behavior: a reading of the source, not the Sandbox code, and a run of it is a simulated
//! result, never a measurement of a real system. Whether the sandbox itself holds is not part of it.
//!
//! The parts are one or two hosts, each with one broker daemon, its audit log, its record files and its memory; one
//! workload with its attempts; a scheduler that starts, renews and hands over; and an operator who revokes and grants.
//! A host is a node. Commands reach the daemon as inputs, and the daemon works on several at once. **A tick is one
//! step, and a step is one write or one decision** ([`Step`]); ticks say in which order things happen. Leases, work and
//! revocations are given in ticks too, only so that their ends have a place in that order.
//!
//! Whether a policy allows a request is an input. The model knows only which version was asked for, checked and used.

pub mod check;
pub mod daemon;
pub mod outcome;
pub mod scenario;

#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod merged_tests;
#[cfg(test)]
mod once_tests;
#[cfg(test)]
mod over_tests;
#[cfg(test)]
mod repaired_tests;
#[cfg(test)]
mod row_on_tests;
#[cfg(test)]
mod tests;

use crate::network::{MessageBody, Protocol};
use std::fmt;

/// A commit of Sandbox that was read. What it has beyond the first one is its [`Repair`]s.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// `main` on 2026-12-23.
    B5bd38c,
    /// The repair of trials T1 to T6 (Sandbox's ADR-076), on a branch that is not published.
    R5b294e4,
    /// `main` on 2026-12-25: the repairs of trials T1 to T18 (its ADR-076 to ADR-082).
    M4ede5de,
    /// The repair of trials T19 to T21 (its ADR-088), on what was a draft pull request then and is merged now.
    R169912a,
    /// `main` on 2026-12-26: what runs is told of a revocation once (its ADR-088).
    M5cf2305,
}

impl Model {
    pub const ALL: [Model; 5] = [
        Model::B5bd38c,
        Model::R5b294e4,
        Model::M4ede5de,
        Model::R169912a,
        Model::M5cf2305,
    ];

    /// Its name in a `chronos-scenario/1` file.
    pub fn name(self) -> &'static str {
        match self {
            Model::B5bd38c => "sandbox-authority-b5bd38c",
            Model::R5b294e4 => "sandbox-authority-5b294e4",
            Model::M4ede5de => "sandbox-authority-4ede5de",
            Model::R169912a => "sandbox-authority-169912a",
            Model::M5cf2305 => "sandbox-authority-5cf2305",
        }
    }

    /// The source it was read from: a campaign research pin, never an acceptance pin.
    pub fn source(self) -> &'static str {
        match self {
            Model::B5bd38c => "sandbox@b5bd38c9d4ff192a63aa691b94394acd7ed85af7 (main, not tagged)",
            Model::R5b294e4 => {
                "sandbox@5b294e4d905a3ffe57aa4fe83411f9487b05aa31 (local branch, not published)"
            }
            Model::M4ede5de => {
                "sandbox@4ede5de73e5de67222cb72b639e5b8c7723c0d80 (main, not tagged)"
            }
            Model::R169912a => {
                "sandbox@169912a132ebc407c009d09f58603424196153e9 (draft pull request 33, not merged)"
            }
            Model::M5cf2305 => {
                "sandbox@5cf2305a23fe4d47f4186bd23d6fedb1d0e45703 (main, not tagged)"
            }
        }
    }

    pub fn named(name: &str) -> Option<Model> {
        Model::ALL.into_iter().find(|m| m.name() == name)
    }

    /// In the order of [`Repair::ALL`]: a later commit keeps the repairs of the earlier ones.
    pub fn repairs(self) -> &'static [Repair] {
        match self {
            Model::B5bd38c => &Repair::ALL[..5],
            Model::R5b294e4 => &Repair::ALL[..12],
            Model::M4ede5de => &Repair::ALL[..18],
            Model::R169912a => &Repair::ALL[..26],
            Model::M5cf2305 => Repair::ALL,
        }
    }

    /// The repairs that Chronos proposed for what fails at `4ede5de`. No scenario of that model can name them; `169912a`
    /// has them, and more.
    pub fn proposed() -> &'static [Repair] {
        &Repair::ALL[18..21]
    }

    pub fn has_step(self, step: Step) -> bool {
        match step {
            Step::Decide | Step::OfferLease => self != Model::B5bd38c,
            Step::ReadProgram | Step::Register => self.has_company(),
            Step::TellFence => self.counts_by_terms(),
            Step::Watch | Step::TellRevoked => self == Model::M5cf2305,
            _ => true,
        }
    }

    /// Whether its scenarios may have callers that die and attempts that call an MCP server. The earlier models were
    /// written without them and stay as they are.
    pub fn has_company(self) -> bool {
        matches!(self, Model::M4ede5de | Model::R169912a | Model::M5cf2305)
    }

    /// Whether a revocation counts for what began after it was asked for only while it lasts, and a fence for what runs
    /// only once that is told (ADR-088).
    pub fn counts_by_terms(self) -> bool {
        matches!(self, Model::R169912a | Model::M5cf2305)
    }
}

/// How often a session looks at its lease: 250 ms in the source.
pub const LEASE_CHECK: i64 = 3;
/// The longest lease a request or a renewal may ask for, `MAX_LEASE_SECS` in the source.
pub const MAX_LEASE: i64 = 300;
/// How long a start waits for the attempt it supersedes: 30 s in the source.
pub const SLOT_WAIT: i64 = 300;
/// How long an MCP server may go on after its attempt ended by itself, `AFTER_END`: 20 s in the source.
pub const AFTER_END: i64 = 200;

/// How an attempt ended, as `broker exec` reports it: the state and, unless it succeeded, the reason.
pub type End = &'static str;
pub const SUCCEEDED: End = "succeeded";
pub const REVOKED: End = "cancelled/revoked";
pub const SUPERSEDED: End = "cancelled/superseded";
pub const LEASE_EXPIRED: End = "expired/lease_expired";
/// Since `4ede5de`: stopped by a revocation that could not be recorded, or its caller went before its outputs were read.
pub const CANCELLED: End = "cancelled/cancelled";
/// Since `4ede5de`: killed because its caller went.
pub const SIGNALLED: End = "failed/signalled";
pub const UNAVAILABLE: End = "error/broker_unavailable";
pub const REFUSED_EXPIRED: End = "refused/expired";
pub const REFUSED_REVOKED: End = "refused/revoked";
pub const REFUSED_CAPABILITY: End = "refused/capability_invalid";
pub const REFUSED_SUPERSEDED: End = "refused/superseded";
pub const REFUSED_LEASE: End = "refused/lease_expired";
pub const REFUSED_CANCELLED: End = "refused/cancelled";
pub const REFUSED_POLICY: End = "refused/policy_mismatch";
pub const REFUSED_LAUNCH: End = "refused/launch_refused";
pub const REFUSED_UNAVAILABLE: End = "refused/broker_unavailable";

/// Gives an enum of plain cases its words, the list of its cases, and the way back.
macro_rules! words {
    ($(#[$meta:meta])* $name:ident { $($(#[$doc:meta])* $case:ident => $word:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
        pub enum $name { $($(#[$doc])* $case,)+ }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$case,)+];

            pub fn word(self) -> &'static str {
                match self { $($name::$case => $word,)+ }
            }

            pub fn named(word: &str) -> Option<$name> {
                $name::ALL.iter().copied().find(|c| c.word() == word)
            }
        }
    };
}

words! {
    /// One write or one decision of the daemon for one command.
    Step {
        /// `exec::admit_on`: the lease, the revocations, the fence and the policy's digest.
        Admit => "admit",
        /// `fence::claim`: the fence is checked again and `fences.json` replaced, under one lock.
        ClaimFence => "claim-fence",
        /// `slots::wait_alone`.
        WaitAlone => "wait-alone",
        /// Since `4ede5de` a step of its own: the program's file has been read, while the daemon asked whether that still
        /// matters.
        ReadProgram => "read-program",
        /// The `session.start` row.
        StartRow => "start-row",
        /// The sandbox runs.
        Launch => "launch",
        /// The `session.ready` row; then the caller hears the session's id.
        ReadyRow => "ready-row",
        /// Since `4ede5de` a step of its own: approvals can be granted into the session, and the caller hears its id.
        Register => "register",
        /// One round of the session's loop.
        Supervise => "supervise",
        /// `exec::settle` and the lease's last check: how the attempt ended is decided here.
        Settle => "settle",
        /// The digests of the declared outputs.
        ReadOutputs => "read-outputs",
        /// The session leaves the approvals' registry.
        EndSession => "end-session",
        /// Since `5b294e4`: the last look, after the outputs. It is one step with the row and the answer for every revocation.
        Decide => "decide",
        /// The `session.stop` row, with the result.
        StopRow => "stop-row",
        /// The `launch_refused` row.
        RefuseRow => "refuse-row",
        /// The caller hears the result.
        Answer => "answer",
        /// The revocations are read, under their lock.
        ReadBook => "read-book",
        /// The `session.revoked` or `capability.revoked` row.
        RevokeRow => "revoke-row",
        /// `session-revocations.json` or `capabilities.json` is replaced.
        StoreBook => "store-book",
        /// Running sessions are told to look at the revocations.
        Wake => "wake",
        /// Since `5b294e4`: whether the lease may be renewed. Nothing changes yet.
        OfferLease => "offer-lease",
        /// The lease in the daemon's memory gets its new end.
        ExtendLease => "extend-lease",
        /// The `lease.renewed` row.
        RenewRow => "renew-row",
        CheckGrant => "check-grant",
        /// The `approval.granted` row.
        GrantRow => "grant-row",
        /// The approval takes effect in the session's policy.
        Grant => "grant",
        /// Since `169912a` a step of its own: the claimed fence is in its file, and what runs is told of it, under the
        /// gate.
        TellFence => "tell-fence",
        /// Since `5cf2305` a step of its own, the first of a start: `revocation::watch`. What is told of from here on
        /// reaches the attempt. In the source the directory it runs in is resolved between this and its admission.
        Watch => "watch",
        /// Since `5cf2305` a step of its own: a revocation on record gets into the daemon's memory, and what runs is told
        /// of it, under the gate.
        TellRevoked => "tell-revoked",
    }
}

words! {
    /// What an audit row says.
    Row {
        Start => "session.start",
        Ready => "session.ready",
        Stop => "session.stop",
        Refused => "launch_refused",
        Revoked => "session.revoked",
        CapabilityRevoked => "capability.revoked",
        Renewed => "lease.renewed",
        Granted => "approval.granted",
    }
}

words! {
    /// One of Sandbox's repairs. A scenario can take one away. The first five followed chronos#3 (its ADR-063), the next
    /// seven trials T1 to T6 (its ADR-076), the
    /// next six T5 again and T7 to T13 (its ADR-077 to ADR-082), the next three T19 to T21, as Chronos had proposed them
    /// ([`Model::proposed`]), the next five came with them (its ADR-088, but for `asks-before-fence`), and the last one
    /// after them.
    Repair {
        /// A CLI that lost its daemon stops what is left of the session before it reports.
        CliSweep => "cli-sweep",
        /// A starting daemon stops what an earlier one left.
        StartSweep => "start-sweep",
        /// The revocations are read once more before the result.
        ResultRecheck => "result-recheck",
        /// A grant looks at revocations by scope, not only at the capability.
        GrantRecheck => "grant-recheck",
        /// A session cannot end between a grant's row and its effect.
        AtomicGrant => "atomic-grant",
        /// A revocation on record is in force even if its file cannot be replaced.
        RowIsEnough => "row-is-enough",
        /// A starting daemon puts the revocations on record in force.
        ReadTheLog => "read-the-log",
        /// A revocation and a claimed fence exclude an attempt's last look with its row and answer, and a grant.
        OneStep => "one-step",
        /// A revocation counts for an attempt that was there when it was made, even if it runs out before the result.
        Watch => "watch",
        /// Expired revocations are dropped by number, not by age.
        KeepExpired => "keep-expired",
        /// A lease is extended after its row, not before.
        RowBeforeLease => "row-before-lease",
        /// An attempt whose `session.stop` row cannot be written did not succeed.
        NoRowNoSuccess => "no-row-no-success",
        /// A revocation that cannot be recorded still stops what runs in its scope (T5).
        StopUnrecorded => "stop-unrecorded",
        /// A thread of its own ends sessions from their launch on, whatever their connection waits for (T7).
        Enforcer => "enforcer",
        /// No approval is granted to an attempt that is over, for whatever reason (T10).
        GrantAsksOver => "grant-asks-over",
        /// An attempt's MCP servers end with its authority, and the next attempt waits for them (T9).
        ServersToo => "servers-too",
        /// A session whose caller died while it started is supervised and recorded like any other (T11).
        CallerSeen => "caller-seen",
        /// Outputs are read only while the attempt can still succeed (T13).
        StopReading => "stop-reading",
        /// A revocation is in force, and noted for what runs, right after its row and not after its file (T20).
        NoteFirst => "note-first",
        /// An attempt refused after its launch did not end normally, so its MCP server ends with it (T19).
        RefusedEndsServers => "refused-ends-servers",
        /// No approval is granted before the attempt's session is there to take it (T21).
        GrantAsksRegistered => "grant-asks-registered",
        /// The gate is released before a revocation's file is written, so nothing that ends waits for that file.
        GateBeforeFile => "gate-before-file",
        /// Every launch, of an attempt and of an MCP server, asks once more after its first row whether it is over.
        AsksBeforeLaunch => "asks-before-launch",
        /// A start asks whether it is over right before it takes its workload's fence. It came with the fleet's list of
        /// revocations (ADR-086), which is not modeled.
        AsksBeforeFence => "asks-before-fence",
        /// A claimed fence waits for the gate only once it is in its file.
        FenceFileFirst => "fence-file-first",
        /// A revocation counts for what began after it was asked for only while it lasts.
        OnlyWhileItLasts => "only-while-it-lasts",
        /// What runs is told of a revocation once, right after its row, and not again after its file.
        ToldOnce => "told-once",
    }
}

words! {
    /// Who ended an attempt's processes.
    Ender {
        Itself => "itself",
        Daemon => "daemon",
        /// Since `4ede5de`: the daemon's enforcing thread.
        Enforcer => "enforcer",
        /// Linux: the sandbox dies with the daemon that forked it.
        DaemonsDeath => "daemons-death",
        CliSweep => "cli-sweep",
        StartSweep => "start-sweep",
    }
}

/// What a revocation names. There is one workload, so its name is not needed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Workload,
    Attempt(String),
    Capability(String),
}

impl Scope {
    pub fn covers(&self, start: &Start) -> bool {
        match self {
            Scope::Workload => true,
            Scope::Attempt(attempt) => *attempt == start.attempt,
            Scope::Capability(capability) => start.capability.as_ref() == Some(capability),
        }
    }
}

/// `broker exec`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    pub attempt: String,
    pub fence: Option<u64>,
    /// How far ahead of the request its lease ends, by the scheduler's clock.
    pub lease: Option<i64>,
    /// How long the workload runs if nothing ends it.
    pub work: i64,
    /// How long the digests of its outputs take.
    pub outputs: i64,
    /// The policy version it was authorised against.
    pub policy: u64,
    pub capability: Option<String>,
    /// How long its call to an MCP server takes, 0 for no call. The server starts for this attempt alone.
    pub mcp: i64,
    /// How long the daemon takes to start that server once it has decided to: 0 for one step.
    pub mcp_start: i64,
    /// The scheduler sends it only once it believes that every lease on another host is over.
    pub hand_over: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Start(Start),
    /// `broker revoke`, or `broker capability revoke`, which never runs out.
    Revoke {
        scope: Scope,
        ticks: Option<i64>,
    },
    /// `broker renew`.
    Renew {
        fence: u64,
        ttl: i64,
    },
    /// The attempt asks for an approval.
    Ask {
        attempt: String,
    },
    /// `broker approve`.
    Grant {
        attempt: String,
    },
    /// Someone changes the host's policy file.
    Policy {
        version: u64,
    },
}

impl Command {
    pub fn start(&self) -> Option<&Start> {
        match self {
            Command::Start(start) => Some(start),
            _ => None,
        }
    }
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Command::Start(s) => {
                write!(f, "start {}", s.attempt)?;
                if let Some(fence) = s.fence {
                    write!(f, " fence {fence}")?;
                }
                if let Some(lease) = s.lease {
                    write!(f, " lease {lease}")?;
                }
                if let Some(capability) = &s.capability {
                    write!(f, " capability {capability}")?;
                }
                write!(f, " policy {}", s.policy)?;
                if s.mcp > 0 {
                    write!(f, " mcp {}", s.mcp)?;
                }
                if s.mcp_start > 0 {
                    write!(f, " mcp-start {}", s.mcp_start)?;
                }
                if s.hand_over {
                    write!(f, " hand-over")?;
                }
                Ok(())
            }
            Command::Revoke { scope, .. } => match scope {
                Scope::Workload => write!(f, "revoke workload"),
                Scope::Attempt(attempt) => write!(f, "revoke attempt {attempt}"),
                Scope::Capability(capability) => write!(f, "revoke capability {capability}"),
            },
            Command::Renew { fence, ttl } => write!(f, "renew fence {fence} for {ttl}"),
            Command::Ask { attempt } => write!(f, "ask {attempt}"),
            Command::Grant { attempt } => write!(f, "grant {attempt}"),
            Command::Policy { version } => write!(f, "policy {version}"),
        }
    }
}

/// What a caller hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    End(End),
    Ok,
    Error,
    /// The connection ended without an answer.
    Lost,
}

impl Reply {
    pub fn word(self) -> &'static str {
        match self {
            Reply::End(end) => end,
            Reply::Ok => "ok",
            Reply::Error => "error",
            Reply::Lost => "lost",
        }
    }
}

/// What the trace records. `command` is the command's number in the workload, from 1; `run` is the command that
/// started the attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Sent {
        command: u64,
        line: Command,
    },
    /// A daemon started, for a command that found none.
    DaemonStarted,
    /// An audit row, or the failed attempt to write it.
    Row {
        command: u64,
        row: Row,
        written: bool,
        end: Option<End>,
        /// The host time a revocation or a lease ends.
        until: Option<i64>,
    },
    FenceStored {
        command: u64,
        fence: u64,
        stored: bool,
    },
    /// Since `169912a`: the fence counts from here on, for what runs too.
    FenceTaken {
        command: u64,
        fence: u64,
    },
    BookStored {
        command: u64,
        stored: bool,
    },
    /// Since `5cf2305`: a revocation on record was told of, a start has begun to watch, and later it was admitted.
    Told {
        command: u64,
    },
    Watching {
        command: u64,
    },
    Admitted {
        command: u64,
    },
    Launched {
        command: u64,
        policy: u64,
    },
    /// None of the attempt's processes runs any more.
    Ended {
        run: u64,
        by: Ender,
    },
    Settled {
        command: u64,
        end: End,
    },
    /// A running attempt's lease ends at the host time `until` now, in the daemon's memory.
    Extended {
        command: u64,
        run: u64,
        until: i64,
    },
    /// The approval is in force in the attempt's session.
    Granted {
        command: u64,
        run: u64,
    },
    Answered {
        command: u64,
        reply: Reply,
    },
    /// The daemon was killed around a step of this command.
    Killed {
        command: u64,
        after: bool,
        step: Step,
    },
    /// The whole daemon stands still before a step of this command.
    Paused {
        command: u64,
        before: Step,
        ticks: i64,
    },
    /// This command alone waits.
    Slowed {
        command: u64,
        before: Step,
        ticks: i64,
    },
    /// The daemon answered, and the caller does not hear it.
    AnswerLost {
        command: u64,
    },
    /// The caller of a start is gone; its daemon sees that only when it looks.
    CallerDied {
        command: u64,
    },
    /// The daemon begins to read the outputs, and stops.
    ReadingBegan {
        command: u64,
    },
    ReadingEnded {
        command: u64,
    },
    /// The daemon has decided to start the attempt's MCP server; it runs; and none of it runs any more.
    ServerAsked {
        run: u64,
    },
    ServerStarted {
        run: u64,
    },
    ServerEnded {
        run: u64,
        by: Ender,
    },
    LogWritable(bool),
    RecordsWritable(bool),
    ClockMoved {
        by: i64,
    },
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Note::Sent { command, line } => write!(f, "Sent[command={command}, line={line}]"),
            Note::DaemonStarted => write!(f, "DaemonStarted[]"),
            Note::Row {
                command,
                row,
                written,
                end,
                until,
            } => {
                write!(
                    f,
                    "Row[command={command}, row={}, written={written}",
                    row.word()
                )?;
                if let Some(end) = end {
                    write!(f, ", end={end}")?;
                }
                if let Some(until) = until {
                    write!(f, ", until={until}")?;
                }
                write!(f, "]")
            }
            Note::FenceStored {
                command,
                fence,
                stored,
            } => write!(
                f,
                "FenceStored[command={command}, fence={fence}, stored={stored}]"
            ),
            Note::FenceTaken { command, fence } => {
                write!(f, "FenceTaken[command={command}, fence={fence}]")
            }
            Note::BookStored { command, stored } => {
                write!(f, "BookStored[command={command}, stored={stored}]")
            }
            Note::Told { command } => write!(f, "Told[command={command}]"),
            Note::Watching { command } => write!(f, "Watching[command={command}]"),
            Note::Admitted { command } => write!(f, "Admitted[command={command}]"),
            Note::Launched { command, policy } => {
                write!(f, "Launched[command={command}, policy={policy}]")
            }
            Note::Ended { run, by } => write!(f, "Ended[run={run}, by={}]", by.word()),
            Note::Settled { command, end } => write!(f, "Settled[command={command}, end={end}]"),
            Note::Extended {
                command,
                run,
                until,
            } => write!(f, "Extended[command={command}, run={run}, until={until}]"),
            Note::Granted { command, run } => write!(f, "Granted[command={command}, run={run}]"),
            Note::Answered { command, reply } => {
                write!(f, "Answered[command={command}, reply={}]", reply.word())
            }
            Note::Killed {
                command,
                after,
                step,
            } => {
                let when = if *after { "after" } else { "before" };
                write!(f, "Killed[command={command}, {when}={}]", step.word())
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
            Note::Slowed {
                command,
                before,
                ticks,
            } => write!(
                f,
                "Slowed[command={command}, before={}, ticks={ticks}]",
                before.word()
            ),
            Note::AnswerLost { command } => write!(f, "AnswerLost[command={command}]"),
            Note::CallerDied { command } => write!(f, "CallerDied[command={command}]"),
            Note::ReadingBegan { command } => write!(f, "ReadingBegan[command={command}]"),
            Note::ReadingEnded { command } => write!(f, "ReadingEnded[command={command}]"),
            Note::ServerAsked { run } => write!(f, "ServerAsked[run={run}]"),
            Note::ServerStarted { run } => write!(f, "ServerStarted[run={run}]"),
            Note::ServerEnded { run, by } => write!(f, "ServerEnded[run={run}, by={}]", by.word()),
            Note::LogWritable(yes) => write!(f, "LogWritable[yes={yes}]"),
            Note::RecordsWritable(yes) => write!(f, "RecordsWritable[yes={yes}]"),
            Note::ClockMoved { by } => write!(f, "ClockMoved[by={by}]"),
        }
    }
}

/// What reaches a host from outside.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// The command with this number.
    Run(u64),
    LogWritable(bool),
    RecordsWritable(bool),
    /// The next answer to a command that is not a start gets lost.
    LoseAnswer,
    Clock {
        by: i64,
    },
}

impl fmt::Display for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Body::Run(command) => write!(f, "Run[command={command}]"),
            Body::LogWritable(yes) => write!(f, "LogWritable[yes={yes}]"),
            Body::RecordsWritable(yes) => write!(f, "RecordsWritable[yes={yes}]"),
            Body::LoseAnswer => write!(f, "LoseAnswer[]"),
            Body::Clock { by } => write!(f, "Clock[by={by}]"),
        }
    }
}

impl MessageBody for Body {}

/// The model's inputs and notes on the Chronos network.
#[derive(Debug)]
pub struct SandboxAuthority;

impl Protocol for SandboxAuthority {
    type Body = Body;
    type Note = Note;
}
