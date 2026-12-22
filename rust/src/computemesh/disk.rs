//! `state.db` as the model keeps it (ADR-0047): a list of committed transactions and how many of them are synced.
//! A process crash keeps every committed transaction. A power loss keeps the synced ones and a prefix, of drawn
//! length, of the rest, as SQLite's WAL with `synchronous=NORMAL` may. With `synchronous=FULL` every commit is synced.

use super::scheduler::RestoredTask;
use super::{LastResult, Service, Status};
use std::collections::BTreeMap;

/// One storage operation (`src/storage.rs`'s `Op`), reduced to what the model stores.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Epoch(u64),
    NextJob(u64),
    InsertJob {
        id: u64,
        tasks: usize,
        max_attempts: u32,
        /// The service of a service job, none for a batch job.
        service: Option<Service>,
    },
    /// A task row; a running task is stored as pending, a running service replica from rc.4 on as running.
    Task {
        job: u64,
        slot: usize,
        status: Status,
        attempts: u32,
        losses: u32,
        last: LastResult,
    },
    MarkCancelled(u64),
    MarkFinished(u64),
}

/// One job as the disk holds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRow {
    pub tasks: usize,
    pub max_attempts: u32,
    pub service: Option<Service>,
    pub cancelled: bool,
    pub finished: bool,
    pub rows: BTreeMap<usize, RestoredTask>,
}

impl JobRow {
    /// Every task's status as a restore would rebuild it: a task without a row is pending, a running one pending,
    /// and an unfinished task of a cancelled job cancelled.
    pub fn statuses(&self) -> Vec<Status> {
        (0..self.tasks)
            .map(|slot| {
                let stored = self.rows.get(&slot).map_or(Status::Pending, |r| r.status);
                match stored {
                    Status::Pending | Status::Running if self.cancelled => Status::Cancelled,
                    Status::Running => Status::Pending,
                    s => s,
                }
            })
            .collect()
    }

    pub fn restored(&self) -> Vec<RestoredTask> {
        self.rows.values().cloned().collect()
    }
}

/// What the committed transactions add up to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Image {
    pub epoch: u64,
    pub next_job: Option<u64>,
    pub jobs: BTreeMap<u64, JobRow>,
}

#[derive(Debug, Clone)]
pub struct Disk {
    transactions: Vec<Vec<Op>>,
    synced: usize,
    full_sync: bool,
    checkpoint: usize,
}

impl Disk {
    pub fn new(full_sync: bool, checkpoint: usize) -> Disk {
        Disk {
            transactions: Vec::new(),
            synced: 0,
            full_sync,
            checkpoint: checkpoint.max(1),
        }
    }

    pub fn transactions(&self) -> usize {
        self.transactions.len()
    }

    /// Committed transactions a power loss could lose now.
    pub fn unsynced(&self) -> usize {
        self.transactions.len() - self.synced
    }

    /// Commits one transaction; FULL syncs it, NORMAL syncs at each checkpoint.
    pub fn commit(&mut self, ops: Vec<Op>) {
        self.transactions.push(ops);
        if self.full_sync || self.unsynced() >= self.checkpoint {
            self.synced = self.transactions.len();
        }
    }

    /// A power loss that keeps `kept_unsynced` of the unsynced transactions (at most all of them). Returns the
    /// committed transactions lost.
    pub fn power_loss(&mut self, kept_unsynced: usize) -> usize {
        let keep = self.synced + kept_unsynced.min(self.unsynced());
        let lost = self.transactions.len() - keep;
        self.transactions.truncate(keep);
        self.synced = keep;
        lost
    }

    /// The disk's content: every committed transaction applied in order.
    pub fn image(&self) -> Image {
        let mut image = Image::default();
        for op in self.transactions.iter().flatten() {
            match op {
                Op::Epoch(epoch) => image.epoch = *epoch,
                Op::NextJob(next) => image.next_job = Some(*next),
                Op::InsertJob {
                    id,
                    tasks,
                    max_attempts,
                    service,
                } => {
                    image.jobs.insert(
                        *id,
                        JobRow {
                            tasks: *tasks,
                            max_attempts: *max_attempts,
                            service: *service,
                            cancelled: false,
                            finished: false,
                            rows: BTreeMap::new(),
                        },
                    );
                }
                Op::Task {
                    job,
                    slot,
                    status,
                    attempts,
                    losses,
                    last,
                } => {
                    if let Some(row) = image.jobs.get_mut(job) {
                        row.rows.insert(
                            *slot,
                            RestoredTask {
                                slot: *slot,
                                status: *status,
                                attempts: *attempts,
                                losses: *losses,
                                last: *last,
                            },
                        );
                    }
                }
                Op::MarkCancelled(id) => {
                    if let Some(row) = image.jobs.get_mut(id) {
                        row.cancelled = true;
                    }
                }
                Op::MarkFinished(id) => {
                    if let Some(row) = image.jobs.get_mut(id) {
                        row.finished = true;
                    }
                }
            }
        }
        image
    }
}
