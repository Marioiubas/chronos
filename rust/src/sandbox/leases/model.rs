//! The state of the two-host lease model and the configurations it is explored under.
//!
//! Correspondence (Sandbox at [`super::PIN`], ADR-068 and ADR-071):
//!
//! | Here | Sandbox |
//! |---|---|
//! | `assign`, `reassign` | the scheduler sends `broker.exec/v1` with a higher `fence` and `lease_expires_at` |
//! | `deliver` | the broker admits the start: refused `expired` if the lease is not after the host's now, refused `superseded` if the fence is not above the highest consumed; an older running attempt is ended first |
//! | `launch` | the newer attempt launches only after the older one is torn down |
//! | `renew` | `broker renew` / `exec.renew`: only the running attempt's own fence, never a lapsed lease, never shorter |
//! | `lapse` | the session loop's lease tick (wall clock): the attempt is killed, `expired`/`lease_expired` |
//! | `reap` | teardown completes; until then the attempt's processes may still run |
//! | `effect`, `land` | the attempt sends a request to an external system; it arrives later |
//!
//! Time is discrete. `now` is the scheduler's clock; each host's clock is `now` plus a fixed offset chosen at
//! the start (`clock` events), at most [`Config::actual_skew`] either way. Kill latency (the 250 ms tick) is
//! folded into [`TEARDOWN`]. The workload never finishes on its own: that is the worst case for exclusion.

pub use super::step::{enabled, step, Event};

pub const HOSTS: usize = 2;
/// The last instant explored.
pub const MAX_TIME: u8 = 10;
/// How long a lease (or a renewal) lasts, in steps.
pub const LEASE_TTL: u8 = 2;
/// The scheduler's assumed bound on clock skew between itself and any host.
pub const SKEW_BOUND: u8 = 1;
/// The longest teardown: an ended attempt's processes are gone at most this long after it is ended.
pub const TEARDOWN: u8 = 1;
pub const MAX_REASSIGNS: u8 = 2;
pub const MAX_EFFECTS: u8 = 1;
pub const MAX_PARTITIONS: u8 = 2;

/// When the scheduler may hand the workload to another host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Policy {
    /// ADR-071's rule: after the old lease, plus the skew bound, plus teardown.
    Rule,
    /// The rule without the skew margin.
    NoSkewMargin,
    /// The rule without the teardown margin.
    NoTeardownMargin,
    /// As soon as the old lease has passed by the scheduler's clock.
    AtExpiry,
}

impl Policy {
    /// The scheduler reassigns only when `now > lease + margin`.
    pub fn margin(self) -> u8 {
        match self {
            Policy::Rule => SKEW_BOUND + TEARDOWN,
            Policy::NoSkewMargin => TEARDOWN,
            Policy::NoTeardownMargin => SKEW_BOUND,
            Policy::AtExpiry => 0,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Policy::Rule => "rule",
            Policy::NoSkewMargin => "no-skew-margin",
            Policy::NoTeardownMargin => "no-teardown-margin",
            Policy::AtExpiry => "early-reassign",
        }
    }
}

/// The system that receives an attempt's effects (an artifact store, a commit endpoint).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Receiver {
    /// Accepts every effect.
    Unchecked,
    /// Refuses an effect whose fence is not the scheduler's current one (a lease-fenced commit).
    FenceChecked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Config {
    pub policy: Policy,
    /// The real bound on any host's clock offset from the scheduler (the scheduler assumes [`SKEW_BOUND`]).
    pub actual_skew: u8,
    /// Whether a host ends an attempt when its lease lapses (ADR-071). Without it, only fences remain.
    pub host_lapse: bool,
    /// Whether a host refuses a start whose fence is not above the highest it consumed (ADR-068).
    pub host_fences: bool,
    pub receiver: Receiver,
}

impl Config {
    /// ADR-071 as specified: the rule, skew within the bound, hosts that fence and enforce lapse.
    pub const RULE: Config = Config {
        policy: Policy::Rule,
        actual_skew: SKEW_BOUND,
        host_lapse: true,
        host_fences: true,
        receiver: Receiver::Unchecked,
    };

    pub fn name(self) -> String {
        let mut n = self.policy.name().to_string();
        if self.actual_skew > SKEW_BOUND {
            n.push_str("+skew-beyond-bound");
        }
        match (self.host_lapse, self.host_fences) {
            (true, true) => {}
            (false, true) => n.push_str("+fences-only"),
            (true, false) => n.push_str("+no-host-fences"),
            (false, false) => n.push_str("+no-lapse-no-fences"),
        }
        if self.receiver == Receiver::FenceChecked {
            n.push_str("+fenced-receiver");
        }
        n
    }

    /// The five configurations whose results are committed.
    pub fn standard() -> [Config; 5] {
        let r = Config::RULE;
        [
            r,
            Config {
                receiver: Receiver::FenceChecked,
                ..r
            },
            Config {
                policy: Policy::AtExpiry,
                ..r
            },
            Config {
                actual_skew: SKEW_BOUND + 1,
                ..r
            },
            Config {
                host_lapse: false,
                ..r
            },
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Phase {
    /// Admitted, waiting for an older attempt on the host to be torn down.
    Waiting,
    Running,
    /// Ended; its processes are gone by `until` (scheduler time).
    Stopping {
        until: u8,
    },
}

/// One attempt on one host. `lease` is the host's `lease_expires_at`, in the scheduler's time base.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Proc {
    pub host: u8,
    pub fence: u8,
    pub lease: u8,
    pub phase: Phase,
}

impl Proc {
    /// Whether processes of the attempt may be running.
    pub fn alive(&self) -> bool {
        matches!(self.phase, Phase::Running | Phase::Stopping { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State {
    /// The scheduler's clock (true time).
    pub now: u8,
    /// Each host's clock offset from the scheduler, chosen before anything else happens.
    pub offset: [Option<i8>; HOSTS],
    /// The host the scheduler has given the workload to.
    pub holder: Option<u8>,
    /// The latest fence the scheduler issued (0: none yet).
    pub fence: u8,
    /// The latest `lease_expires_at` the scheduler sent for the holder's attempt (it never shortens).
    pub lease_sent: u8,
    pub reassigns: u8,
    pub partitions: u8,
    pub partitioned: [bool; HOSTS],
    /// A start in flight to each host: `(fence, lease_expires_at)`.
    pub pending: [Option<(u8, u8)>; HOSTS],
    /// The highest fence each host's broker consumed.
    pub high: [u8; HOSTS],
    /// Attempts on the hosts, sorted.
    pub procs: Vec<Proc>,
    pub effects: u8,
    /// Effects in flight to the receiver, by the sender's fence, sorted.
    pub in_flight: Vec<u8>,
    /// Properties violated (or witnesses reached) so far, by index in [`super::check::PROPERTIES`].
    pub flags: u16,
}

impl State {
    pub fn initial() -> State {
        State {
            now: 0,
            offset: [None; HOSTS],
            holder: None,
            fence: 0,
            lease_sent: 0,
            reassigns: 0,
            partitions: 0,
            partitioned: [false; HOSTS],
            pending: [None; HOSTS],
            high: [0; HOSTS],
            procs: Vec::new(),
            effects: 0,
            in_flight: Vec::new(),
            flags: 0,
        }
    }

    /// Host `h`'s clock.
    pub fn host_now(&self, h: u8) -> i16 {
        i16::from(self.now) + i16::from(self.offset[h as usize].unwrap_or(0))
    }

    /// Whether the lease of `p` has lapsed by its host's clock.
    pub fn lapsed(&self, p: &Proc) -> bool {
        self.host_now(p.host) >= i16::from(p.lease)
    }

    pub fn clocks_set(&self) -> bool {
        self.offset.iter().all(Option::is_some)
    }
}

pub fn host_label(h: u8) -> String {
    format!("h{}", h + 1)
}
