//! A model of ComputeMesh 1.2.1's coordination protocol (IntelligenceOS milestone I3, ADR-0047), also used under the
//! name `computemesh-1.3.0-rc.3`, whose batch rules a recorded re-read found unchanged (ADR-0053 E1, EXP-0053). Read from
//! `github.com/Marioiubas/computemesh` at `4108eea` and run on the Chronos network. It is modeled behavior: a reading of
//! the source, not the ComputeMesh code, and a run of it is a simulated result, never a measurement of a real system.
//!
//! Under a 1.3.0 name a scenario may also run services. There are two readings of them ([`Reading`]): rc.3's
//! (ADR-0053 E4, from `101532e`) has replicas that restart after a backoff, health reports, endpoints, and a
//! lease-fenced `replica_status`, checked in `service_check`; rc.4 to rc.9's has replicas and their `restarts`, checked
//! in `check`. What each version does differently is one row of the table in `version` (ADR-0063). Services appear only
//! in a run that has one, so a batch run's outputs are unchanged.
//!
//! One tick is 250 ms, so every 1.2.1 constant is a whole number of ticks. `n1` is the coordinator; `n2`, `n3`, … are
//! workers. Client submissions and cancels are inputs at `n1`.

pub mod check;
pub mod connection;
pub mod coordinator;
pub mod disk;
pub mod outcome;
pub mod persister;
pub mod restart_check;
pub mod scenario;
pub mod scheduler;
pub mod service_check;
pub mod sweep;
pub mod version;
pub mod worker;

#[cfg(test)]
mod control_tests;
#[cfg(test)]
mod rc9_m2_tests;
#[cfg(test)]
mod service_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod v1_3_0_tests;
#[cfg(test)]
mod v1_7_0_tests;

pub use version::{Reading, Rules, RunTimed, Version, MODEL, MODEL_SOURCE};

use crate::core::NodeId;
use crate::network::{MessageBody, Protocol};
use std::fmt;

/// `src/scheduler.rs`: a task lost this many times fails.
pub const MAX_LOSSES: u32 = 5;
/// `src/persist.rs`: leases are `epoch << 40 | counter`.
pub const LEASE_EPOCH_SHIFT: u32 = 40;
/// `src/persist.rs`: most batches merged into one transaction.
pub const MAX_GROUP: usize = 1024;
/// `src/storage.rs`: how long one attempt to write waits for a held database, SQLite's `busy_timeout` of 5 s.
pub const BUSY_TIMEOUT: i64 = 20;

/// 1.7.0's `RETRY_INTERVAL` (`src/persist.rs`): how often changes that could not be saved are tried again.
pub const SAVE_RETRY: i64 = 4;
/// 1.7.0's `RETRY_WAIT` (`src/scheduler.rs`): how long retries wait for a worker they have not failed on, 600 s.
pub const RETRY_WAIT: i64 = 2400;

/// Worker heartbeat, 3 s (`src/worker.rs`).
pub const WORKER_HEARTBEAT: i64 = 12;
/// A worker gives up on a silent coordinator after 20 s, checked at each heartbeat; in 1.7.0, when the time is up.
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

// ---- Services, read from `101532e` (ADR-0053 E4) and, for `restarts`, from rc.4 to rc.9: `src/scheduler.rs`,
// `src/service.rs`, `src/protocol.rs`, `docs/services.md`. Only the 1.3.0 names may submit one.

/// Ticks in one second.
pub const TICKS_PER_SECOND: i64 = 4;
/// `protocol::MAX_REPLICAS`.
pub const MAX_REPLICAS: u32 = 64;
/// `scheduler::STABLE_RUN`: a replica that ran 60 s or more restarts after the shortest wait.
pub const STABLE_RUN: i64 = 60 * TICKS_PER_SECOND;
/// rc.5's `UNSTARTED_RETRY`: the wait before a replica whose start record could not be committed is dispatched again.
pub const UNSTARTED_RETRY: i64 = TICKS_PER_SECOND;
/// `cmesh service run --max-backoff`'s default from rc.4 on, 300 s.
pub const MAX_BACKOFF_SECS: u64 = 300;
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
    /// The reading it runs under, which its messages and notes are worded by.
    pub reading: Reading,
}

impl Service {
    /// A service under [`Reading::Restarts`], which knows only its number of replicas.
    pub fn replicas_only(replicas: u32) -> Service {
        Service {
            replicas,
            max_backoff_secs: MAX_BACKOFF_SECS,
            health: None,
            run: None,
            reading: Reading::Restarts,
        }
    }

    /// The `max_attempts` a service's job is stored with. No replica is limited by it; the two readings recorded
    /// different values.
    pub fn max_attempts(&self) -> u32 {
        match self.reading {
            Reading::Endpoints => 1,
            Reading::Restarts => 0,
        }
    }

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

/// `, service` for a service under [`Reading::Restarts`], and nothing otherwise.
fn restarts_service(service: &Option<Service>) -> &'static str {
    match service {
        Some(s) if s.reading == Reading::Restarts => ", service",
        _ => "",
    }
}

/// The service, if it is one under [`Reading::Endpoints`].
fn endpoints_service(service: &Option<Service>) -> Option<&Service> {
    service.as_ref().filter(|s| s.reading == Reading::Endpoints)
}

/// A replica's finished run, as its worker measured it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplicaRun {
    pub reading: Reading,
    /// Ticks from the process's start to its end; 0 for one that never started. The coordinator uses it only under
    /// [`RunTimed::AtWorker`], and only the [`Reading::Endpoints`] wording shows it.
    pub ran: i64,
}

/// How a run ended, as the scheduler takes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunEnd {
    pub success: bool,
    /// False only when the process is known never to have started (CM13-06).
    pub started: bool,
    /// Ticks from start to end as the worker measured them; used for a replica under [`RunTimed::AtWorker`].
    pub ran: i64,
}

impl RunEnd {
    /// A batch task's end: only its success matters.
    pub fn batch(success: bool) -> RunEnd {
        RunEnd {
            success,
            started: true,
            ran: 0,
        }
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
        /// The service whose replica this is; `None` for a batch task.
        service: Option<Service>,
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
        /// rc.7 (CM13-06): false only when the worker knows the task's process never started. The trace shows it only
        /// when false.
        started: bool,
        /// How long it ran, for a replica.
        replica: Option<ReplicaRun>,
    },
    /// `Msg::ReplicaStatus`: the port is not modelled; a replica's endpoint is its lease.
    ReplicaStatus {
        job: u64,
        slot: usize,
        lease: u64,
        state: ReplicaState,
    },
}

/// The replica's run, if it is one under [`Reading::Endpoints`].
fn endpoints_run(replica: &Option<ReplicaRun>) -> Option<i64> {
    replica
        .filter(|r| r.reading == Reading::Endpoints)
        .map(|r| r.ran)
}

impl Msg {
    /// The message's name in a trace. A replica's `Assign` and `TaskDone` under [`Reading::Endpoints`] have names of
    /// their own.
    pub fn name(&self) -> &'static str {
        match self {
            Msg::Hello { .. } => "Hello",
            Msg::Welcome { .. } => "Welcome",
            Msg::Assign { service, .. } if endpoints_service(service).is_some() => "AssignReplica",
            Msg::Assign { .. } => "Assign",
            Msg::Abort { .. } => "Abort",
            Msg::Heartbeat { .. } => "Heartbeat",
            Msg::TaskDone { replica, .. } if endpoints_run(replica).is_some() => "ReplicaDone",
            Msg::TaskDone { .. } => "TaskDone",
            Msg::ReplicaStatus { .. } => "ReplicaStatus",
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
                service,
            } => {
                let what = match endpoints_service(service) {
                    Some(service) => format!(", {}", service.fields()),
                    None => restarts_service(service).to_string(),
                };
                format!("job={job}, slot={slot}, attempt={attempt}, lease={lease}{what}")
            }
            Msg::Abort { job, slot, lease } => format!("job={job}, slot={slot}, lease={lease}"),
            Msg::Heartbeat { running } => format!("running={running}"),
            Msg::TaskDone {
                job,
                slot,
                attempt,
                lease,
                success,
                started,
                replica,
            } => match endpoints_run(replica) {
                Some(ran) => {
                    format!("job={job}, slot={slot}, lease={lease}, success={success}, ran={ran}")
                }
                None => format!(
                    "job={job}, slot={slot}, attempt={attempt}, lease={lease}, success={success}{}",
                    if *started { "" } else { ", started=false" }
                ),
            },
            Msg::ReplicaStatus {
                job,
                slot,
                lease,
                state,
            } => format!(
                "job={job}, slot={slot}, lease={lease}, state={}",
                state.word()
            ),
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
    /// A client's submission, at the coordinator: a batch job, or with `service` a `cmesh service run` of `tasks`
    /// replicas.
    Submit {
        tasks: u32,
        max_attempts: u32,
        service: Option<Service>,
    },
    /// A client's cancel, at the coordinator.
    Cancel { job: u64 },
    /// The operating system closed every connection to `peer`, whose process died (modeled from the fault schedule).
    Eof { peer: NodeId },
    /// The process of replica `(job, slot)` dies (`kill -9`), at every worker; the one running it notices.
    ReplicaExit {
        job: u64,
        slot: usize,
        reading: Reading,
    },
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
                service,
            } => match endpoints_service(service) {
                Some(service) => write!(f, "SubmitService[{}]", service.fields()),
                None => write!(
                    f,
                    "Submit[tasks={tasks}, max_attempts={max_attempts}{}]",
                    restarts_service(service)
                ),
            },
            Body::Cancel { job } => write!(f, "Cancel[job={job}]"),
            Body::Eof { peer } => write!(f, "Eof[peer={peer}]"),
            Body::ReplicaExit { job, slot, reading } => {
                let name = match reading {
                    Reading::Endpoints => "ReplicaExit",
                    Reading::Restarts => "Exit",
                };
                write!(f, "{name}[job={job}, slot={slot}]")
            }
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
        service: Option<Service>,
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
    /// A submission acknowledged after its commit: a batch job, or a service (`cmesh service run`).
    Submitted {
        job: u64,
        tasks: u32,
        max_attempts: u32,
        service: Option<Service>,
    },
    /// rc.5: a held replica's `Assign` sent, its start record having committed (`send_assign` after `held_dispatches`).
    AssignSent {
        job: u64,
        slot: usize,
        lease: u64,
        worker: u64,
    },
    /// rc.5: a held dispatch undone without sending its `Assign` (`Scheduler::unstarted`): `released` when its job was
    /// cancelled meanwhile, `retry` when its start record did not commit. Its slot is freed and nothing counts.
    Unstarted {
        job: u64,
        slot: usize,
        lease: u64,
        worker: u64,
        how: &'static str,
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
    /// The disk is held, so a group of `batches` waits: as one transaction, or `alone`, batch by batch after that failed
    /// (ADR-0065).
    CommitBlocked {
        batches: usize,
        alone: bool,
    },
    /// 1.7.0: after a round of saving, `batches` changes that already happened in memory are still unsaved. They are
    /// tried again (ADR-0078).
    Kept {
        batches: usize,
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
    /// What `cmesh service list` would show of `restarts` under [`Reading::Restarts`], recorded whenever it or the
    /// number of running replicas changes.
    Restarts {
        job: u64,
        restarts: u32,
        running: usize,
        replicas: usize,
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
        reading: Reading,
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
            Note::RestoredJob { job, max_attempts, service, cancelled, finished, statuses, lasts } => write!(
                f,
                "RestoredJob[job={job}, max_attempts={max_attempts}{}, cancelled={cancelled}, finished={finished}, statuses={}, lasts={}]",
                restarts_service(service),
                letters(statuses),
                lasts.iter().map(last_text).collect::<Vec<_>>().join(" ")
            ),
            Note::Reconciled { republished, released, dropped } => write!(
                f,
                "Reconciled[republished={republished}, released={released}, dropped={dropped}]"
            ),
            Note::Submitted { job, tasks, max_attempts, service } => match endpoints_service(service) {
                Some(service) => write!(f, "ServiceSubmitted[job={job}, {}]", service.fields()),
                None => write!(
                    f,
                    "Submitted[job={job}, tasks={tasks}, max_attempts={max_attempts}{}]",
                    restarts_service(service)
                ),
            },
            Note::AssignSent { job, slot, lease, worker } => write!(
                f,
                "AssignSent[job={job}, slot={slot}, lease={lease}, worker={worker}]"
            ),
            Note::Unstarted { job, slot, lease, worker, how } => write!(
                f,
                "Unstarted[job={job}, slot={slot}, lease={lease}, worker={worker}, how={how}]"
            ),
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
            Note::CommitBlocked { batches, alone } => {
                write!(f, "CommitBlocked[batches={batches}, alone={alone}]")
            }
            Note::Kept { batches } => write!(f, "Kept[batches={batches}]"),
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
            Note::Restarts { job, restarts, running, replicas } => write!(
                f,
                "Restarts[job={job}, restarts={restarts}, running={running}, replicas={replicas}]"
            ),
            Note::ReplicaStarted { job, slot, lease, attempt, until, reading } => {
                let (name, until) = match (reading, until) {
                    (Reading::Endpoints, Some(until)) => ("ReplicaStarted", until.to_string()),
                    (Reading::Endpoints, None) => ("ReplicaStarted", "-".to_string()),
                    // This wording has no sign for "until it is stopped".
                    (Reading::Restarts, until) => {
                        ("TaskStarted", until.unwrap_or(i64::MAX).to_string())
                    }
                };
                write!(
                    f,
                    "{name}[job={job}, slot={slot}, lease={lease}, attempt={attempt}, until={until}]"
                )
            }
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
    /// ADR-0057: every replica `Assign` a worker receives before this tick fails before its process starts (no port,
    /// workspace or inputs, a failed spawn); 0, the default, never. Only names with [`Rules::rc4_spellings`] may set it.
    pub start_fails_until: i64,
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
            start_fails_until: 0,
        }
    }
}
