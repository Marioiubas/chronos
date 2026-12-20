//! The lifecycle state machine. Each [`Event`] is one atomic step of the real system as read at the pin; the
//! explorer interleaves them in every order, which is how the model reaches orderings tests rarely hit.
//!
//! Correspondence (Sandbox at [`super::PIN`]):
//!
//! | Event | Sandbox |
//! |---|---|
//! | `Start`, `Retry` | `exec::admit`: expiry, then the revocation book, then the tier (always `broker` here) |
//! | `Launch` | `Daemon::start` launches the sandbox before the session loop subscribes |
//! | `Check` | the loop's revocation branch; `mark_changed()` makes one check due at subscription |
//! | `Exit` | the workload ends (a kill ends it too); `Finish` is the loop observing it |
//! | `Finish` | result and teardown: `exec::result`, then `teardown` (kill, `approvals.unregister`, `session.stop`) |
//! | `Stop`, `Deadline` | `session.stop` (cancellation) and the `not_after` deadline |
//! | `Revoke` | `revocation::revoke`: the audit row, the book, then every loop is woken |
//! | `Ask`, `GrantRecord`, `GrantApply`, `Deny` | `Registry::request`, `grant_json` (row first, then `grant_until`), `deny_json` |
//! | `Crash`, `Restart` | `brokerd` killed (SIGKILL) and started again; the CLI reports `broker_unavailable` |
//!
//! The `select!` in the session loop is unbiased, so `Check` and `Finish` may both be enabled and either may
//! go first. Approvals and pending revocation checks live in memory and do not survive a crash; the book does.

pub use super::step::{enabled, owner, step, Event};
use std::hash::{Hash, Hasher};

/// Whether a sandbox dies with the daemon: Linux (`--die-with-parent`) or macOS (no parent-death signal).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Platform {
    Linux,
    Macos,
}

impl Platform {
    pub fn name(self) -> &'static str {
        match self {
            Platform::Linux => "linux",
            Platform::Macos => "macos",
        }
    }
}

/// One proposed fix (Sandbox ADR-063); a configuration applies any subset of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Fix {
    /// The CLI stops the session's processes before it reports a lost daemon.
    CliSweep,
    /// A starting daemon stops the processes of sessions an earlier instance left behind.
    StartSweep,
    /// A result written after a matching revocation was recorded reports the revocation.
    ResultRecheck,
    /// A grant checks revocation and takes effect in the same step as its audit row.
    AtomicGrant,
}

impl Fix {
    pub const ALL: [Fix; 4] = [
        Fix::CliSweep,
        Fix::StartSweep,
        Fix::ResultRecheck,
        Fix::AtomicGrant,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Fix::CliSweep => "cli-sweep",
            Fix::StartSweep => "start-sweep",
            Fix::ResultRecheck => "result-recheck",
            Fix::AtomicGrant => "atomic-grant",
        }
    }

    fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

/// Which semantics to explore: the platform, and which fixes apply (none is the semantics at the pin).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Config {
    pub platform: Platform,
    pub fixes: u8,
}

impl Config {
    pub const ALL_FIXES: u8 = 0b1111;

    pub fn has(self, f: Fix) -> bool {
        self.fixes & f.bit() != 0
    }

    pub fn without(self, f: Fix) -> Config {
        Config {
            fixes: self.fixes & !f.bit(),
            ..self
        }
    }

    pub fn name(self) -> String {
        let p = self.platform.name();
        match self.fixes {
            0 => format!("{p}-pin"),
            Config::ALL_FIXES => format!("{p}-fixed"),
            f => {
                let missing: Vec<&str> = Fix::ALL
                    .iter()
                    .filter(|x| f & x.bit() == 0)
                    .map(|x| x.name())
                    .collect();
                format!("{p}-fixed-without-{}", missing.join("+"))
            }
        }
    }

    pub fn all() -> [Config; 4] {
        [
            Config {
                platform: Platform::Linux,
                fixes: 0,
            },
            Config {
                platform: Platform::Macos,
                fixes: 0,
            },
            Config {
                platform: Platform::Linux,
                fixes: Config::ALL_FIXES,
            },
            Config {
                platform: Platform::Macos,
                fixes: Config::ALL_FIXES,
            },
        ]
    }
}

/// Bounds that keep the space finite. Times are abstract steps.
pub const MAX_TIME: u8 = 3;
pub const REVOKE_TTL: u8 = 2;
pub const APPROVAL_TTL: u8 = 2;
/// The request's `not_after`: admission refuses at or after it, and a run is ended there.
pub const NOT_AFTER: u8 = 3;
pub const ATTEMPTS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Scope {
    Attempt(u8),
    Workload,
    Session(u8),
}

impl Scope {
    /// `revocation::Scope::matches` for a session `session` of attempt `attempt`.
    pub fn matches(self, attempt: u8, session: u8) -> bool {
        match self {
            Scope::Attempt(a) => a == attempt,
            Scope::Workload => true,
            Scope::Session(s) => s == session,
        }
    }

    pub fn label(self) -> String {
        match self {
            Scope::Attempt(a) => format!("attempt:a{}", a + 1),
            Scope::Workload => "workload".into(),
            Scope::Session(s) => format!("session:{s}"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Outcome {
    Succeeded,
    Cancelled,
    Revoked,
    Expired,
    BrokerUnavailable,
    RefusedRevoked,
    RefusedExpired,
}

impl Outcome {
    pub fn name(self) -> &'static str {
        match self {
            Outcome::Succeeded => "succeeded",
            Outcome::Cancelled => "cancelled",
            Outcome::Revoked => "cancelled/revoked",
            Outcome::Expired => "expired",
            Outcome::BrokerUnavailable => "error/broker_unavailable",
            Outcome::RefusedRevoked => "refused/revoked",
            Outcome::RefusedExpired => "refused/expired",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Phase {
    Idle,
    Admitted,
    Running,
    Reported,
    /// No result: the daemon and the CLI both died. The scheduler's lease lapses and it may send the attempt again.
    Lost,
}

/// One attempt as the scheduler and the daemon see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Run {
    pub phase: Phase,
    /// The session of the current (or last) launch; 0 before any.
    pub session: u8,
    pub exited: bool,
    pub check_due: bool,
    pub ended_by: Option<Outcome>,
}

impl Run {
    pub(super) const IDLE: Run = Run {
        phase: Phase::Idle,
        session: 0,
        exited: false,
        check_due: false,
        ended_by: None,
    };
}

/// A live process: its attempt, its session, and whether a daemon still supervises it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Proc {
    pub attempt: u8,
    pub session: u8,
    pub orphan: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Approval {
    None,
    Pending {
        session: u8,
        created: u8,
    },
    /// `approval.granted` is on record and `grant_until` has not run yet (the pin only).
    Recorded {
        session: u8,
        created: u8,
    },
    Granted {
        session: u8,
    },
    Denied,
    /// A granted row whose grant never took effect.
    Void,
}

/// An audit row, in record order; `at` is the time it was written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Row {
    Revoked {
        scope: Scope,
        at: u8,
        not_after: u8,
    },
    Started {
        attempt: u8,
        session: u8,
        admitted_at: u8,
    },
    Result {
        attempt: u8,
        session: u8,
        outcome: Outcome,
        at: u8,
    },
    Granted {
        session: u8,
        at: u8,
    },
    Denied {
        session: u8,
    },
}

#[derive(Clone, Debug)]
pub struct State {
    pub now: u8,
    pub daemon_up: bool,
    pub launches: u8,
    pub book: Vec<(Scope, u8)>,
    pub runs: [Run; ATTEMPTS],
    /// When each attempt was last admitted.
    pub admitted_at: [u8; ATTEMPTS],
    pub procs: Vec<Proc>,
    pub approval: Approval,
    /// The audit record, for reports only: the invariants read the facts below, so two states that differ only
    /// in row order or timestamps are one state.
    pub audit: Vec<Row>,
    /// Every revocation ever recorded: scope, time, expiry.
    pub revocations: Vec<(Scope, u8, u8)>,
    /// The attempt of each session (index = session id).
    pub owners: [u8; 8],
    /// Sessions with a result (bit = session id).
    pub reported: u16,
    /// Sessions with an `approval.denied` row.
    pub denied: u16,
    /// Properties violated so far (bit = index in `check::PROPERTIES`); sticky.
    pub flags: u16,
    pub revokes_left: u8,
    pub retries_left: u8,
    pub crashes_left: u8,
    pub asks_left: u8,
    pub stops_left: u8,
}

/// How much each actor may do in one exploration.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub revokes: u8,
    pub retries: u8,
    pub crashes: u8,
    pub asks: u8,
    pub stops: u8,
}

impl Budget {
    pub const DEFAULT: Budget = Budget {
        revokes: 1,
        retries: 1,
        crashes: 1,
        asks: 1,
        stops: 1,
    };
}

impl State {
    pub fn initial(b: Budget) -> State {
        State {
            now: 0,
            daemon_up: true,
            launches: 0,
            book: Vec::new(),
            runs: [Run::IDLE; ATTEMPTS],
            admitted_at: [0; ATTEMPTS],
            procs: Vec::new(),
            approval: Approval::None,
            audit: Vec::new(),
            revocations: Vec::new(),
            owners: [0; 8],
            reported: 0,
            denied: 0,
            flags: 0,
            revokes_left: b.revokes,
            retries_left: b.retries,
            crashes_left: b.crashes,
            asks_left: b.asks,
            stops_left: b.stops,
        }
    }

    /// `revocation::is_revoked` for a session of `attempt` (0 before a launch).
    pub fn revoked(&self, attempt: u8, session: u8) -> bool {
        self.book
            .iter()
            .any(|&(scope, not_after)| not_after > self.now && scope.matches(attempt, session))
    }

    pub(super) fn registered(&self, session: u8) -> bool {
        self.daemon_up
            && self
                .runs
                .iter()
                .any(|r| r.phase == Phase::Running && r.session == session)
    }

    fn key(&self) -> impl Hash + Eq + '_ {
        (
            (
                self.now,
                self.daemon_up,
                self.launches,
                &self.book,
                self.runs,
                self.admitted_at,
                &self.procs,
            ),
            (
                self.approval,
                &self.revocations,
                self.owners,
                self.reported,
                self.denied,
                self.flags,
            ),
            (
                self.revokes_left,
                self.retries_left,
                self.crashes_left,
                self.asks_left,
                self.stops_left,
            ),
        )
    }

    pub(super) fn kill_session(&mut self, session: u8) {
        self.procs.retain(|p| p.session != session);
    }
}

impl PartialEq for State {
    fn eq(&self, other: &State) -> bool {
        self.key() == other.key()
    }
}

impl Eq for State {}

impl Hash for State {
    fn hash<H: Hasher>(&self, h: &mut H) {
        self.key().hash(h)
    }
}
