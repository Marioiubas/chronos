//! A model of ComputeMesh 1.2.1's coordination protocol (IntelligenceOS milestone I3, ADR-0047), read from
//! `github.com/Marioiubas/computemesh` at `4108eea` and run on the Chronos network. It is modeled behavior: a reading of
//! the source, not the ComputeMesh code, and a run of it is a simulated result, never a measurement of a real system.
//!
//! One tick is 250 ms, so every 1.2.1 constant is a whole number of ticks. `n1` is the coordinator; `n2`, `n3`, … are
//! workers. Client submissions and cancels are inputs at `n1`.

pub mod check;
pub mod connection;
pub mod coordinator;
pub mod disk;
pub mod scenario;
pub mod scheduler;
pub mod worker;

#[cfg(test)]
mod tests;

use crate::core::NodeId;
use crate::network::{MessageBody, Protocol};
use std::fmt;

/// The model's name in a `chronos-scenario/1` file.
pub const MODEL: &str = "computemesh-1.2.1";
/// The source the model was read from.
pub const MODEL_SOURCE: &str = "computemesh@4108eea9b005a4f7e371ad1a6b31079a436375e6 (v1.2.1)";

/// A ComputeMesh revision the model is pinned to: the name a scenario file gives and the source it was read from
/// (ADR-0052 §2). A prediction carries the pin's source, and `compare` refuses an observation of another revision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pin {
    pub name: &'static str,
    pub source: &'static str,
}

/// ComputeMesh 1.2.1, the model of ADR-0047.
pub const V1_2_1: Pin = Pin {
    name: MODEL,
    source: MODEL_SOURCE,
};

/// ComputeMesh 1.3.0-rc.3 (ADR-0053 E1). Its batch-job rules are 1.2.1's: the re-read of `v1.2.1..101532e`,
/// recorded in ADR-0053 ("E1: the batch reading"), found every change in the files this model
/// reads gated on services or non-native isolation, neither of which this model has. Services are E4.
pub const V1_3_0_RC3: Pin = Pin {
    name: "computemesh-1.3.0-rc.3",
    source: "computemesh@101532e42e9cbb011858aa4f836abb805122bd1b (1.3.0-rc.3)",
};

/// ComputeMesh 1.3.0-rc.4 (ADR-0054). Its batch-job rules are 1.2.1's: the re-read of `101532e..0ed3df1`, recorded in
/// ADR-0054, found its only changes in the files this model reads (dispatch persisting a service replica's start, a
/// running replica stored as running, a restored running replica counted as a loss, `restarts` adding losses) gated
/// on a service, which this model does not yet have.
pub const V1_3_0_RC4: Pin = Pin {
    name: "computemesh-1.3.0-rc.4",
    source: "computemesh@0ed3df1a42be0f71a21c2c16446e9127dac5c575 (1.3.0-rc.4)",
};

/// ComputeMesh 1.3.0-rc.5 (ADR-0055): rc.4 with the CM13-04 fix, a service replica's `Assign` held until its start
/// record commits.
pub const V1_3_0_RC5: Pin = Pin {
    name: "computemesh-1.3.0-rc.5",
    source: "computemesh@7dfe920a9c07eb8a6747f9e0a356aeb78317a27b (1.3.0-rc.5)",
};

/// ComputeMesh 1.3.0-rc.6 (ADR-0056): rc.5 with the CM13-05 fix, a worker lost before a held replica's `Assign` was
/// sent counts no restart.
pub const V1_3_0_RC6: Pin = Pin {
    name: "computemesh-1.3.0-rc.6",
    source: "computemesh@f5f01e22b87cca1e3b07bdcba2b449b331be98ba (1.3.0-rc.6)",
};

/// ComputeMesh 1.3.0-rc.7 (ADR-0057): rc.6 with the CM13-06 fix, a service replica attempt whose process never
/// started (`TaskResult.started: false`) counts no restart; it still backs off.
pub const V1_3_0_RC7: Pin = Pin {
    name: "computemesh-1.3.0-rc.7",
    source: "computemesh@aceac04239ef3ecf24b111331f604a01ceb236d6 (1.3.0-rc.7)",
};

/// ComputeMesh 1.3.0-rc.9 (ADR-0062): rc.7's code (`git diff aceac04 e4a7c96 -- src` changes comments only) under
/// rc.9's documentation, which counts a restart when it becomes due and so bounds `restarts` in two levels.
pub const V1_3_0_RC9: Pin = Pin {
    name: "computemesh-1.3.0-rc.9",
    source: "computemesh@e4a7c96a4b9391d2a5e4ded294b9ef702e910cd9 (1.3.0-rc.9)",
};

/// Every pin this build knows, oldest first. A pin is never edited or removed once a prediction names it.
pub const PINS: [Pin; 7] = [
    V1_2_1, V1_3_0_RC3, V1_3_0_RC4, V1_3_0_RC5, V1_3_0_RC6, V1_3_0_RC7, V1_3_0_RC9,
];

/// rc.5's `UNSTARTED_RETRY` (1 s): the wait before a replica whose start record could not be committed is dispatched
/// again.
pub const UNSTARTED_RETRY: i64 = 4;

/// The pin a scenario file's `model` names, if this build knows it.
pub fn pin(name: &str) -> Option<Pin> {
    PINS.into_iter().find(|p| p.name == name)
}

/// `src/scheduler.rs` (1.3): a replica that ran this long resets its crash streak, 60 s.
pub const STABLE_RUN: i64 = 240;
/// `src/scheduler.rs` (1.3): the first restart wait, 1 s, doubling with each quick exit.
pub const RESTART_FIRST: i64 = 4;
/// `cmesh service run --max-backoff`'s default, 300 s.
pub const MAX_BACKOFF: i64 = 1200;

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
        /// 1.3: the task is a service replica, which runs until it exits or is killed.
        service: bool,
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
        /// rc.7 (CM13-06): false only when the worker knows the task's process never started. The trace shows it
        /// only when false, so a trace without such an attempt reads as before.
        started: bool,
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
                format!(
                    "job={job}, slot={slot}, attempt={attempt}, lease={lease}{}",
                    service_text(*service)
                )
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
            } => {
                format!(
                    "job={job}, slot={slot}, attempt={attempt}, lease={lease}, success={success}{}",
                    if *started { "" } else { ", started=false" }
                )
            }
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
    Submit {
        tasks: u32,
        max_attempts: u32,
        /// 1.3: a service of `tasks` replicas (`cmesh service run`).
        service: bool,
    },
    /// 1.3: the process of replica `job`/`slot` exits (`kill -9` of it), at whichever worker runs it.
    Exit { job: u64, slot: usize },
    /// A client's cancel, at the coordinator.
    Cancel { job: u64 },
    /// The operating system closed every connection to `peer`, whose process died (modeled from the fault schedule).
    Eof { peer: NodeId },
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
            } => {
                write!(
                    f,
                    "Submit[tasks={tasks}, max_attempts={max_attempts}{}]",
                    service_text(*service)
                )
            }
            Body::Exit { job, slot } => write!(f, "Exit[job={job}, slot={slot}]"),
            Body::Cancel { job } => write!(f, "Cancel[job={job}]"),
            Body::Eof { peer } => write!(f, "Eof[peer={peer}]"),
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

/// `, service` for a service, and nothing for a batch job, so a batch trace reads as it did before 1.3.
fn service_text(service: bool) -> &'static str {
    if service {
        ", service"
    } else {
        ""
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
        service: bool,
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
        service: bool,
    },
    /// 1.3: a service's `restarts` as `cmesh service list` would show it (`Σ attempts + losses` in rc.4), with its
    /// replicas and how many of them run, noted whenever one of them changes.
    Restarts {
        job: u64,
        restarts: u32,
        running: usize,
        replicas: usize,
    },
    /// rc.5: a held service replica's `Assign` sent, its start record having committed (`send_assign` after
    /// `held_dispatches`).
    AssignSent {
        job: u64,
        slot: usize,
        lease: u64,
        worker: u64,
    },
    /// rc.5: a held dispatch undone without sending its `Assign` (`Scheduler::unstarted`): `released` when its job
    /// was cancelled meanwhile, `retry` when its start record did not commit. Its slot is freed and nothing counts.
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
                service_text(*service),
                letters(statuses),
                lasts.iter().map(last_text).collect::<Vec<_>>().join(" ")
            ),
            Note::Reconciled { republished, released, dropped } => write!(
                f,
                "Reconciled[republished={republished}, released={released}, dropped={dropped}]"
            ),
            Note::Submitted { job, tasks, max_attempts, service } => write!(
                f,
                "Submitted[job={job}, tasks={tasks}, max_attempts={max_attempts}{}]",
                service_text(*service)
            ),
            Note::Restarts { job, restarts, running, replicas } => write!(
                f,
                "Restarts[job={job}, restarts={restarts}, running={running}, replicas={replicas}]"
            ),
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
    /// ADR-0057: every service replica `Assign` a worker receives before this tick fails before its process starts
    /// (no port, workspace or inputs, a failed spawn); 0, the default, never.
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
