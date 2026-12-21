//! A model of ComputeMesh 1.2.1's coordination protocol (IntelligenceOS milestone I3, ADR-0047), also used under the
//! name `computemesh-1.3.0-rc.3`, whose batch rules a recorded re-read found unchanged (ADR-0053 E1, EXP-0053). Read from
//! `github.com/Marioiubas/computemesh` at `4108eea` and run on the Chronos network. It is modeled behavior: a reading of
//! the source, not the ComputeMesh code, and a run of it is a simulated result, never a measurement of a real system.
//!
//! Under `computemesh-1.3.0-rc.3` a scenario may also run services (ADR-0053 E4), read from `101532e`: replicas that
//! restart after a backoff, health reports, endpoints, and a lease-fenced `replica_status`. Their checks are in
//! `service_check`, and they appear only in a run that has a service, so a batch run's outputs are unchanged.
//!
//! One tick is 250 ms, so every 1.2.1 constant is a whole number of ticks. `n1` is the coordinator; `n2`, `n3`, … are
//! workers. Client submissions and cancels are inputs at `n1`.

pub mod check;
pub mod connection;
pub mod coordinator;
pub mod disk;
pub mod scenario;
pub mod scheduler;
pub mod service_check;
pub mod sweep;
pub mod worker;

#[cfg(test)]
mod service_tests;
#[cfg(test)]
mod tests;

use crate::core::NodeId;
use crate::network::{MessageBody, Protocol};
use std::fmt;

/// The model's name in a `chronos-scenario/1` file, for ComputeMesh 1.2.1.
pub const MODEL: &str = "computemesh-1.2.1";
/// The source the model was read from.
pub const MODEL_SOURCE: &str = "computemesh@4108eea9b005a4f7e371ad1a6b31079a436375e6 (v1.2.1)";
/// The model's name for ComputeMesh 1.3.0-rc.3 (ADR-0053 E1), a campaign research pin, never an acceptance pin.
pub const MODEL_RC3: &str = "computemesh-1.3.0-rc.3";
/// The source the 1.3.0-rc.3 reading was made from.
pub const MODEL_RC3_SOURCE: &str =
    "computemesh@101532e42e9cbb011858aa4f836abb805122bd1b (1.3.0-rc.3)";
/// Model revision 2 of the same 1.3.0-rc.3 reading (ADR-0054): s1 also judges the replicas a coordinator restart
/// stopped. Its source is `MODEL_RC3_SOURCE`; `computemesh-1.3.0-rc.3` stays as it was.
pub const MODEL_RC3_M2: &str = "computemesh-1.3.0-rc.3+m2";

/// Which ComputeMesh revision a scenario is read against (ADR-0053 E1).
///
/// Both versions run the same batch rules: every change from 1.2.1 to 1.3.0-rc.3 that touches scheduling, leases,
/// losses or cancellation is gated on a service spec or a non-native isolation tier, and the model has neither
/// (EXP-0053). The version names the revision a prediction claims to describe, so that `compare` accepts only
/// observations of that revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    V1_2_1,
    V1_3_0Rc3,
    /// Model revision 2 of 1.3.0-rc.3 (ADR-0054): the same target, the same trace, s1 judged at restarts.
    V1_3_0Rc3M2,
}

impl Version {
    /// Every version, oldest first.
    pub const ALL: [Version; 3] = [Version::V1_2_1, Version::V1_3_0Rc3, Version::V1_3_0Rc3M2];

    /// The name a scenario file gives as its `model`.
    pub fn name(self) -> &'static str {
        match self {
            Version::V1_2_1 => MODEL,
            Version::V1_3_0Rc3 => MODEL_RC3,
            Version::V1_3_0Rc3M2 => MODEL_RC3_M2,
        }
    }

    /// The source revision the model was read from.
    pub fn source(self) -> &'static str {
        match self {
            Version::V1_2_1 => MODEL_SOURCE,
            Version::V1_3_0Rc3 | Version::V1_3_0Rc3M2 => MODEL_RC3_SOURCE,
        }
    }

    /// Whether the version models services (ADR-0053 E4): the 1.3.0-rc.3 readings do, 1.2.1 does not.
    pub fn services(self) -> bool {
        self != Version::V1_2_1
    }

    /// Whether s1 judges the replicas a coordinator restart stopped (ADR-0054); only model revision 2 does.
    pub fn s1_at_restarts(self) -> bool {
        self == Version::V1_3_0Rc3M2
    }

    /// The version a model name stands for, if any.
    pub fn named(name: &str) -> Option<Version> {
        Version::ALL.into_iter().find(|v| v.name() == name)
    }
}

/// `src/scheduler.rs`: a task lost this many times fails.
pub const MAX_LOSSES: u32 = 5;
/// `src/persist.rs`: leases are `epoch << 40 | counter`.
pub const LEASE_EPOCH_SHIFT: u32 = 40;
/// `src/persist.rs`: most batches merged into one transaction.
pub const MAX_GROUP: usize = 1024;

/// Worker heartbeat, 3 s (`src/worker.rs`).
pub const WORKER_HEARTBEAT: i64 = 12;
/// A worker gives up on a silent coordinator after 20 s, checked at each heartbeat.
pub const WORKER_IDLE: i64 = 80;
/// A worker waits 10 s for `Welcome`.
pub const WELCOME_WAIT: i64 = 40;
/// Reconnect backoff: 0.5 s doubling to 10 s.
pub const BACKOFF_FIRST: i64 = 2;
pub const BACKOFF_MAX: i64 = 40;
/// The coordinator pings each worker every min(15 s / 3, 5 s).
pub const COORDINATOR_PING: i64 = 20;
/// The coordinator drops a session silent for more than 15 s, checked every 3.75 s.
pub const EVICTION: i64 = 60;
pub const HOUSEKEEPING: i64 = 15;
/// The connection's retransmission timer: 1 tick, doubling to 120 s.
pub const RTO_FIRST: i64 = 1;
pub const RTO_MAX: i64 = 480;

/// The coordinator.
pub const COORDINATOR: NodeId = NodeId::of(1);

// ---- Services (ADR-0053 E4), read from `101532e`: `src/scheduler.rs`, `src/service.rs`, `src/protocol.rs`,
// `docs/services.md`. Only `computemesh-1.3.0-rc.3` scenarios may submit one.

/// Ticks in one second.
pub const TICKS_PER_SECOND: i64 = 4;
/// `protocol::MAX_REPLICAS`.
pub const MAX_REPLICAS: u32 = 64;
/// `scheduler::STABLE_RUN`: a replica that ran 60 s or more restarts after the shortest wait.
pub const STABLE_RUN: i64 = 60 * TICKS_PER_SECOND;
/// `service::check_health`: a starting replica is checked every second (or at its interval, if shorter).
pub const STARTING_CHECK: i64 = TICKS_PER_SECOND;

/// `scheduler::restart_backoff`, in ticks: 1 s, 2 s, 4 s, … up to `max_secs` (at least 1 s).
pub fn restart_backoff(streak: u32, max_secs: u64) -> i64 {
    let secs = 1u64.checked_shl(streak.min(20)).unwrap_or(u64::MAX);
    let secs = secs.min(max_secs.max(1)).min(1 << 40);
    secs as i64 * TICKS_PER_SECOND
}

/// `protocol::HealthCheck`, in ticks, without the probe itself: the probe's outcome at each check is a fault the
/// scenario schedules (`health-fail`, `health-pass`), because the probe is worker-local OS behaviour. The probe's
/// own timeout is not modelled: a probe answers at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Health {
    pub interval: i64,
    pub threshold: u32,
    pub start_period: i64,
}

/// `protocol::ServiceSpec` as the model needs it, plus how each run of a replica behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Service {
    pub replicas: u32,
    pub max_backoff_secs: u64,
    pub health: Option<Health>,
    /// Ticks after which each run exits by itself with a failure (a replica command that exits 1); `None` runs
    /// until it is killed, stopped, or its worker goes.
    pub run: Option<i64>,
}

impl Service {
    fn fields(&self) -> String {
        let health = match self.health {
            None => "-".to_string(),
            Some(h) => format!("{}/{}/{}", h.interval, h.threshold, h.start_period),
        };
        format!(
            "replicas={}, max_backoff={}, health={health}, run={}",
            self.replicas,
            self.max_backoff_secs,
            self.run.map_or("-".to_string(), |r| r.to_string())
        )
    }
}

/// `protocol::ReplicaState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReplicaState {
    Starting,
    Ready,
    Unhealthy,
}

impl ReplicaState {
    pub fn word(self) -> &'static str {
        match self {
            ReplicaState::Starting => "starting",
            ReplicaState::Ready => "ready",
            ReplicaState::Unhealthy => "unhealthy",
        }
    }
}

/// The protocol: one body type for frames and inputs, one note type.
#[derive(Debug)]
pub struct ComputeMesh;

impl Protocol for ComputeMesh {
    type Body = Body;
    type Note = Note;
}

/// One application message on a session (`src/protocol.rs`), reduced to the fields the model needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Hello {
        slots: u32,
    },
    Welcome {
        worker: u64,
    },
    Assign {
        job: u64,
        slot: usize,
        attempt: u32,
        lease: u64,
    },
    Abort {
        job: u64,
        slot: usize,
        lease: u64,
    },
    /// Both directions: the worker's carries its running count; the coordinator's is a ping.
    Heartbeat {
        running: u32,
    },
    TaskDone {
        job: u64,
        slot: usize,
        attempt: u32,
        lease: u64,
        success: bool,
    },
    /// An `Assign` whose task spec carries a service (E4).
    AssignReplica {
        job: u64,
        slot: usize,
        attempt: u32,
        lease: u64,
        service: Service,
    },
    /// `Msg::ReplicaStatus`: the port is not modelled; a replica's endpoint is its lease.
    ReplicaStatus {
        job: u64,
        slot: usize,
        lease: u64,
        state: ReplicaState,
    },
    /// A replica's `TaskDone`, with the run's duration in ticks (`TaskResult::duration_ms`).
    ReplicaDone {
        job: u64,
        slot: usize,
        lease: u64,
        success: bool,
        ran: i64,
    },
}

impl Msg {
    pub fn name(&self) -> &'static str {
        match self {
            Msg::Hello { .. } => "Hello",
            Msg::Welcome { .. } => "Welcome",
            Msg::Assign { .. } => "Assign",
            Msg::Abort { .. } => "Abort",
            Msg::Heartbeat { .. } => "Heartbeat",
            Msg::TaskDone { .. } => "TaskDone",
            Msg::AssignReplica { .. } => "AssignReplica",
            Msg::ReplicaStatus { .. } => "ReplicaStatus",
            Msg::ReplicaDone { .. } => "ReplicaDone",
        }
    }

    fn fields(&self) -> String {
        match self {
            Msg::Hello { slots } => format!("slots={slots}"),
            Msg::Welcome { worker } => format!("worker={worker}"),
            Msg::Assign {
                job,
                slot,
                attempt,
                lease,
            } => {
                format!("job={job}, slot={slot}, attempt={attempt}, lease={lease}")
            }
            Msg::Abort { job, slot, lease } => format!("job={job}, slot={slot}, lease={lease}"),
            Msg::Heartbeat { running } => format!("running={running}"),
            Msg::TaskDone {
                job,
                slot,
                attempt,
                lease,
                success,
            } => {
                format!(
                    "job={job}, slot={slot}, attempt={attempt}, lease={lease}, success={success}"
                )
            }
            Msg::AssignReplica {
                job,
                slot,
                attempt,
                lease,
                service,
            } => format!(
                "job={job}, slot={slot}, attempt={attempt}, lease={lease}, {}",
                service.fields()
            ),
            Msg::ReplicaStatus {
                job,
                slot,
                lease,
                state,
            } => format!(
                "job={job}, slot={slot}, lease={lease}, state={}",
                state.word()
            ),
            Msg::ReplicaDone {
                job,
                slot,
                lease,
                success,
                ran,
            } => format!("job={job}, slot={slot}, lease={lease}, success={success}, ran={ran}"),
        }
    }
}

/// What travels on the network and what a client or the operating system hands a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// One message on connection `conn` (numbered by its worker), with its sequence number and the sender's
    /// cumulative acknowledgment.
    Frame {
        conn: u32,
        seq: u64,
        ack: u64,
        msg: Msg,
    },
    /// A bare acknowledgment.
    Ack { conn: u32, ack: u64 },
    /// No such connection here, as an RST is.
    Reset { conn: u32 },
    /// A client's submission, at the coordinator.
    Submit { tasks: u32, max_attempts: u32 },
    /// A client's cancel, at the coordinator.
    Cancel { job: u64 },
    /// The operating system closed every connection to `peer`, whose process died (modeled from the fault schedule).
    Eof { peer: NodeId },
    /// A client's `cmesh service run`, at the coordinator (E4).
    SubmitService { service: Service },
    /// The process of replica `(job, slot)` dies (`kill -9`), at every worker; the one running it notices.
    ReplicaExit { job: u64, slot: usize },
}

impl fmt::Display for Body {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Body::Frame {
                conn,
                seq,
                ack,
                msg,
            } => write!(
                f,
                "{}[conn={conn}, seq={seq}, ack={ack}, {}]",
                msg.name(),
                msg.fields()
            ),
            Body::Ack { conn, ack } => write!(f, "Ack[conn={conn}, ack={ack}]"),
            Body::Reset { conn } => write!(f, "Reset[conn={conn}]"),
            Body::Submit {
                tasks,
                max_attempts,
            } => {
                write!(f, "Submit[tasks={tasks}, max_attempts={max_attempts}]")
            }
            Body::Cancel { job } => write!(f, "Cancel[job={job}]"),
            Body::Eof { peer } => write!(f, "Eof[peer={peer}]"),
            Body::SubmitService { service } => write!(f, "SubmitService[{}]", service.fields()),
            Body::ReplicaExit { job, slot } => write!(f, "ReplicaExit[job={job}, slot={slot}]"),
        }
    }
}

impl MessageBody for Body {}

/// A task's status (`src/protocol.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Status {
    Pending,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

impl Status {
    pub fn letter(self) -> char {
        match self {
            Status::Pending => 'P',
            Status::Running => 'R',
            Status::Succeeded => 'S',
            Status::Failed => 'F',
            Status::Cancelled => 'C',
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Status::Pending => "pending",
            Status::Running => "running",
            Status::Succeeded => "succeeded",
            Status::Failed => "failed",
            Status::Cancelled => "cancelled",
        }
    }
}

/// The statuses of a job's tasks as one letter each.
pub fn letters(statuses: &[Status]) -> String {
    statuses.iter().map(|s| s.letter()).collect()
}

/// `src/scheduler.rs`'s `Completion`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    Accepted,
    Released,
    Stale,
}

impl Completion {
    pub fn word(self) -> &'static str {
        match self {
            Completion::Accepted => "accepted",
            Completion::Released => "released",
            Completion::Stale => "stale",
        }
    }
}

/// A task's last stored result: its lease and whether it succeeded.
pub type LastResult = Option<(u64, bool)>;

fn last_text(last: &LastResult) -> String {
    match last {
        None => "-".into(),
        Some((lease, true)) => format!("{lease}+"),
        Some((lease, false)) => format!("{lease}-"),
    }
}

/// What a node records. The checker (`check.rs`) reads these and nothing else of the model's state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    // The coordinator.
    /// A start: the epoch it committed, the first lease, and the committed transactions a power loss kept and lost.
    Epoch {
        epoch: u64,
        next_lease: u64,
        kept: usize,
        lost: usize,
    },
    /// One job as restored from the disk at a start.
    RestoredJob {
        job: u64,
        max_attempts: u32,
        cancelled: bool,
        finished: bool,
        statuses: Vec<Status>,
        lasts: Vec<LastResult>,
    },
    Reconciled {
        republished: usize,
        released: usize,
        dropped: usize,
    },
    Submitted {
        job: u64,
        tasks: u32,
        max_attempts: u32,
    },
    SubmitFailed {
        job: u64,
    },
    /// A cancel applied in memory (aborts sent).
    Cancelled {
        job: u64,
    },
    /// The cancel's `Ok`, after its commit.
    CancelOk {
        job: u64,
    },
    CancelFailed {
        job: u64,
        reason: &'static str,
    },
    WorkerAdded {
        worker: u64,
        node: NodeId,
        conn: u32,
        slots: u32,
    },
    WorkerRemoved {
        worker: u64,
        reason: &'static str,
    },
    Assigned {
        job: u64,
        slot: usize,
        attempt: u32,
        lease: u64,
        worker: u64,
    },
    Completed {
        job: u64,
        slot: usize,
        lease: u64,
        worker: u64,
        outcome: Completion,
        success: bool,
        status: Status,
        attempts: u32,
        losses: u32,
    },
    /// A held task of a removed worker.
    Lost {
        job: u64,
        slot: usize,
        lease: u64,
        worker: u64,
        status: Status,
        losses: u32,
    },
    /// One group commit: its transactions, its batches, the batches lost, and what the committed ones held.
    Committed {
        transactions: usize,
        batches: usize,
        lost: usize,
        jobs: Vec<u64>,
        cancels: Vec<u64>,
        finishes: Vec<u64>,
        tasks: usize,
    },
    /// A job flagged durable: its statuses in memory and on the disk at that moment.
    Durable {
        job: u64,
        memory: Vec<Status>,
        disk: Vec<Status>,
    },
    Pinned {
        owner: String,
        lease: u64,
        via: &'static str,
    },
    Unpinned {
        owner: String,
        lease: u64,
    },
    /// `cmesh service run`'s submission, acknowledged after its commit (E4).
    ServiceSubmitted {
        job: u64,
        service: Service,
    },
    /// A `ReplicaStatus` received, and whether its lease fence let it through.
    ReplicaReported {
        job: u64,
        slot: usize,
        lease: u64,
        worker: u64,
        state: ReplicaState,
        accepted: bool,
    },
    /// What `cmesh service list --json` would show, recorded whenever it changes: the replicas, the ready count,
    /// `restarts` (the sum of the replicas' attempts, as `Job::view` computes it), and the endpoints, as leases.
    ServiceView {
        job: u64,
        replicas: u32,
        ready: u32,
        restarts: u32,
        endpoints: Vec<u64>,
    },
    // A worker.
    Connected {
        conn: u32,
        worker: u64,
    },
    SessionEnded {
        conn: u32,
        reason: &'static str,
    },
    TaskStarted {
        job: u64,
        slot: usize,
        lease: u64,
        attempt: u32,
        until: i64,
    },
    TaskEnded {
        job: u64,
        slot: usize,
        lease: u64,
        how: &'static str,
    },
    /// A replica's run started; `until` is when it exits by itself, if it does.
    ReplicaStarted {
        job: u64,
        slot: usize,
        lease: u64,
        attempt: u32,
        until: Option<i64>,
    },
    /// A `ReplicaStatus` sent.
    ReplicaHealth {
        job: u64,
        slot: usize,
        lease: u64,
        state: ReplicaState,
    },
}

fn list(values: &[u64]) -> String {
    values
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(" ")
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Note::Epoch { epoch, next_lease, kept, lost } => write!(
                f,
                "Epoch[epoch={epoch}, next_lease={next_lease}, kept={kept}, lost={lost}]"
            ),
            Note::RestoredJob { job, max_attempts, cancelled, finished, statuses, lasts } => write!(
                f,
                "RestoredJob[job={job}, max_attempts={max_attempts}, cancelled={cancelled}, finished={finished}, statuses={}, lasts={}]",
                letters(statuses),
                lasts.iter().map(last_text).collect::<Vec<_>>().join(" ")
            ),
            Note::Reconciled { republished, released, dropped } => write!(
                f,
                "Reconciled[republished={republished}, released={released}, dropped={dropped}]"
            ),
            Note::Submitted { job, tasks, max_attempts } => {
                write!(f, "Submitted[job={job}, tasks={tasks}, max_attempts={max_attempts}]")
            }
            Note::SubmitFailed { job } => write!(f, "SubmitFailed[job={job}]"),
            Note::Cancelled { job } => write!(f, "Cancelled[job={job}]"),
            Note::CancelOk { job } => write!(f, "CancelOk[job={job}]"),
            Note::CancelFailed { job, reason } => write!(f, "CancelFailed[job={job}, reason={reason}]"),
            Note::WorkerAdded { worker, node, conn, slots } => write!(
                f,
                "WorkerAdded[worker={worker}, node={node}, conn={conn}, slots={slots}]"
            ),
            Note::WorkerRemoved { worker, reason } => {
                write!(f, "WorkerRemoved[worker={worker}, reason={reason}]")
            }
            Note::Assigned { job, slot, attempt, lease, worker } => write!(
                f,
                "Assigned[job={job}, slot={slot}, attempt={attempt}, lease={lease}, worker={worker}]"
            ),
            Note::Completed { job, slot, lease, worker, outcome, success, status, attempts, losses } => write!(
                f,
                "Completed[job={job}, slot={slot}, lease={lease}, worker={worker}, outcome={}, success={success}, status={}, attempts={attempts}, losses={losses}]",
                outcome.word(),
                status.word()
            ),
            Note::Lost { job, slot, lease, worker, status, losses } => write!(
                f,
                "Lost[job={job}, slot={slot}, lease={lease}, worker={worker}, status={}, losses={losses}]",
                status.word()
            ),
            Note::Committed { transactions, batches, lost, jobs, cancels, finishes, tasks } => write!(
                f,
                "Committed[transactions={transactions}, batches={batches}, lost={lost}, jobs=[{}], cancels=[{}], finishes=[{}], tasks={tasks}]",
                list(jobs),
                list(cancels),
                list(finishes)
            ),
            Note::Durable { job, memory, disk } => write!(
                f,
                "Durable[job={job}, memory={}, disk={}]",
                letters(memory),
                letters(disk)
            ),
            Note::Pinned { owner, lease, via } => {
                write!(f, "Pinned[owner={owner}, lease={lease}, via={via}]")
            }
            Note::Unpinned { owner, lease } => write!(f, "Unpinned[owner={owner}, lease={lease}]"),
            Note::Connected { conn, worker } => write!(f, "Connected[conn={conn}, worker={worker}]"),
            Note::SessionEnded { conn, reason } => {
                write!(f, "SessionEnded[conn={conn}, reason={reason}]")
            }
            Note::TaskStarted { job, slot, lease, attempt, until } => write!(
                f,
                "TaskStarted[job={job}, slot={slot}, lease={lease}, attempt={attempt}, until={until}]"
            ),
            Note::TaskEnded { job, slot, lease, how } => {
                write!(f, "TaskEnded[job={job}, slot={slot}, lease={lease}, how={how}]")
            }
            Note::ServiceSubmitted { job, service } => {
                write!(f, "ServiceSubmitted[job={job}, {}]", service.fields())
            }
            Note::ReplicaReported { job, slot, lease, worker, state, accepted } => write!(
                f,
                "ReplicaReported[job={job}, slot={slot}, lease={lease}, worker={worker}, state={}, accepted={accepted}]",
                state.word()
            ),
            Note::ServiceView { job, replicas, ready, restarts, endpoints } => write!(
                f,
                "ServiceView[job={job}, ready={ready}/{replicas}, restarts={restarts}, endpoints=[{}]]",
                list(endpoints)
            ),
            Note::ReplicaStarted { job, slot, lease, attempt, until } => write!(
                f,
                "ReplicaStarted[job={job}, slot={slot}, lease={lease}, attempt={attempt}, until={}]",
                until.map_or("-".to_string(), |u| u.to_string())
            ),
            Note::ReplicaHealth { job, slot, lease, state } => write!(
                f,
                "ReplicaHealth[job={job}, slot={slot}, lease={lease}, state={}]",
                state.word()
            ),
        }
    }
}

/// The model's settings: a scenario's `cluster` object with its defaults (ADR-0047).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub workers: u32,
    pub slots: u32,
    pub latency: i64,
    /// Ticks from the first queued batch to its group commit.
    pub commit: i64,
    /// `synchronous=FULL` when true, NORMAL otherwise.
    pub full_sync: bool,
    /// With NORMAL sync, the disk syncs after this many committed transactions.
    pub checkpoint: usize,
    /// Per mille: a batch that will fail its commit.
    pub batch_fail: i64,
    pub task_min: i64,
    pub task_max: i64,
    /// Per mille: a task run that fails.
    pub task_fail: i64,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            workers: 3,
            slots: 2,
            latency: 1,
            commit: 1,
            full_sync: false,
            checkpoint: 8,
            batch_fail: 0,
            task_min: 20,
            task_max: 60,
            task_fail: 0,
        }
    }
}
