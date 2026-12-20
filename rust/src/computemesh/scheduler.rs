//! A port of ComputeMesh 1.2.1's `src/scheduler.rs`: placement, completion with its lease fence, worker loss,
//! cancel, and restore. Every task takes one slot; memory, GPUs, tags, dependencies, and garbage collection are
//! left out (ADR-0047). The scheduler is a pure state machine: the coordinator persists and notes what it does.

use super::{Completion, LastResult, Status, MAX_BACKOFF, MAX_LOSSES, RESTART_FIRST, STABLE_RUN};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub status: Status,
    /// Attempts that ran to completion with a failure.
    pub attempts: u32,
    /// Times the task was lost because its worker went away.
    pub losses: u32,
    /// The worker holding resources for it: set while Running, and while a Cancelled task's process is alive.
    pub worker: Option<u64>,
    /// Lease of the most recent assignment (0 = never assigned).
    pub lease: u64,
    pub last: LastResult,
    /// 1.3, services: quick exits in a row, which double the restart wait.
    pub crash_streak: u32,
    /// 1.3, services: the tick of the current assignment, for the replica's run time.
    pub assigned_at: i64,
}

impl Task {
    fn new() -> Task {
        Task {
            status: Status::Pending,
            attempts: 0,
            losses: 0,
            worker: None,
            lease: 0,
            last: None,
            crash_streak: 0,
            assigned_at: 0,
        }
    }

    /// True for a task that never left its initial state: storage keeps only the others.
    pub fn is_initial(&self) -> bool {
        self.status == Status::Pending
            && self.attempts == 0
            && self.losses == 0
            && self.last.is_none()
    }
}

/// A task as a storage layer gives it back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoredTask {
    pub slot: usize,
    pub status: Status,
    pub attempts: u32,
    pub losses: u32,
    pub last: LastResult,
}

#[derive(Debug, Clone)]
pub struct Job {
    pub id: u64,
    pub max_attempts: u32,
    /// 1.3: a service, whose replicas are restarted whatever happens to them.
    pub service: bool,
    pub tasks: Vec<Task>,
    pub pending: VecDeque<usize>,
    pub cancelled: bool,
    /// Tasks holding resources on a worker.
    pub held: usize,
    pub finished: bool,
}

impl Job {
    fn new(id: u64, max_attempts: u32, service: bool, tasks: Vec<Task>) -> Job {
        let pending = tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.status == Status::Pending)
            .map(|(slot, _)| slot)
            .collect();
        Job {
            id,
            max_attempts,
            service,
            tasks,
            pending,
            cancelled: false,
            held: 0,
            finished: false,
        }
    }

    fn count(&self, status: Status) -> usize {
        self.tasks.iter().filter(|t| t.status == status).count()
    }

    /// 1.3: a service's `restarts`, `Σ (attempts + losses)` (rc.4); 0 for a batch job.
    pub fn restarts(&self) -> u32 {
        if !self.service {
            return 0;
        }
        self.tasks
            .iter()
            .map(|t| t.attempts.saturating_add(t.losses))
            .fold(0, u32::saturating_add)
    }

    pub fn is_finished(&self) -> bool {
        self.count(Status::Pending) == 0 && self.count(Status::Running) == 0
    }

    pub fn statuses(&self) -> Vec<Status> {
        self.tasks.iter().map(|t| t.status).collect()
    }

    /// The tasks that left their initial state, as storage keeps them.
    pub fn snapshot_tasks(&self) -> Vec<RestoredTask> {
        self.tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.is_initial())
            .map(|(slot, t)| RestoredTask {
                slot,
                status: t.status,
                attempts: t.attempts,
                losses: t.losses,
                last: t.last,
            })
            .collect()
    }

    fn unhold(&mut self, slot: usize) {
        if self.tasks[slot].worker.take().is_some() {
            self.held -= 1;
        }
    }

    /// True on the transition to finished, exactly once per job.
    fn mark_finished_if_done(&mut self) -> bool {
        if !self.finished && self.is_finished() {
            self.finished = true;
            return true;
        }
        false
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Worker {
    pub id: u64,
    pub slots: u32,
    /// `(job, slot)` → lease.
    pub inflight: BTreeMap<(u64, usize), u64>,
}

impl Worker {
    pub fn free_slots(&self) -> u32 {
        self.slots.saturating_sub(self.inflight.len() as u32)
    }
}

/// rc.5's `Unstarted`: what [`Scheduler::unstarted`] did with a held dispatch whose `Assign` was never sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unstarted {
    /// The job was cancelled meanwhile: the slot is released.
    Released { finished: bool },
    /// The start record did not commit: the replica is pending again, dispatched after `UNSTARTED_RETRY`.
    Retry,
    /// The lease is no longer current: nothing changed.
    Stale,
}

/// One placement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    pub worker: u64,
    pub job: u64,
    pub slot: usize,
    pub attempt: u32,
    pub lease: u64,
}

/// An abort to send for a running task of a cancelled job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Abort {
    pub worker: u64,
    pub job: u64,
    pub slot: usize,
    pub lease: u64,
}

/// A held task of a removed worker, after the removal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loss {
    pub job: u64,
    pub slot: usize,
    pub lease: u64,
    pub status: Status,
    pub losses: u32,
}

#[derive(Debug, Clone)]
pub struct Scheduler {
    pub jobs: BTreeMap<u64, Job>,
    pub workers: BTreeMap<u64, Worker>,
    /// Jobs with pending work.
    ready: BTreeSet<u64>,
    next_job: u64,
    next_lease: u64,
    /// 1.3: replicas waiting out a restart backoff, `(due tick, job, slot)`; pending but not queued.
    delayed: BTreeSet<(i64, u64, usize)>,
    /// rc.6 (CM13-05): whether a service replica's dispatch is tracked as unsent until [`Scheduler::mark_sent`]. Off
    /// for every earlier pin, whose `remove_worker` counts a loss for any running task.
    track_unsent: bool,
    /// rc.6's `InFlight::unsent`, by lease: service replicas whose `Assign` is still held (leases are unique).
    unsent: BTreeSet<u64>,
}

/// 1.3 `restart_backoff`: 1 s doubling `n` times, at most `MAX_BACKOFF`.
fn restart_backoff(n: u32) -> i64 {
    RESTART_FIRST
        .saturating_mul(1i64.checked_shl(n.min(30)).unwrap_or(i64::MAX))
        .min(MAX_BACKOFF)
}

impl Scheduler {
    /// `Scheduler::with_seeds`: ids and leases start at the given values, never below 1.
    pub fn with_seeds(next_job: u64, next_lease: u64) -> Scheduler {
        Scheduler {
            jobs: BTreeMap::new(),
            workers: BTreeMap::new(),
            ready: BTreeSet::new(),
            next_job: next_job.max(1),
            next_lease: next_lease.max(1),
            delayed: BTreeSet::new(),
            track_unsent: false,
            unsent: BTreeSet::new(),
        }
    }

    /// rc.6 (CM13-05): from now on a service replica's dispatch is unsent until [`Scheduler::mark_sent`], and losing
    /// its worker meanwhile counts no loss.
    pub fn track_unsent(&mut self) {
        self.track_unsent = true;
    }

    /// rc.6's `Scheduler::mark_sent`: the held `Assign` under `lease` was sent, so losing its worker now counts. No
    /// effect on any other lease.
    pub fn mark_sent(&mut self, lease: u64) {
        self.unsent.remove(&lease);
    }

    pub fn next_job_id(&self) -> u64 {
        self.next_job
    }

    /// 1.3 `next_restart_due`.
    pub fn next_restart_due(&self) -> Option<i64> {
        self.delayed.first().map(|&(at, _, _)| at)
    }

    pub fn next_lease(&self) -> u64 {
        self.next_lease
    }

    pub fn job(&self, id: u64) -> Option<&Job> {
        self.jobs.get(&id)
    }

    pub fn add_worker(&mut self, id: u64, slots: u32) {
        self.workers.insert(
            id,
            Worker {
                id,
                slots,
                inflight: BTreeMap::new(),
            },
        );
    }

    /// The worker holding `lease`, if any.
    pub fn lease_holder(&self, lease: u64) -> Option<u64> {
        self.workers
            .values()
            .find(|w| w.inflight.values().any(|&l| l == lease))
            .map(|w| w.id)
    }

    /// Is `lease` in flight on `worker`?
    pub fn running(&self, worker: u64, lease: u64) -> bool {
        self.workers
            .get(&worker)
            .is_some_and(|w| w.inflight.values().any(|&l| l == lease))
    }

    /// `reserve_job`: an id for a submission that is created only once its commit succeeds.
    pub fn reserve_job(&mut self) -> u64 {
        let id = self.next_job;
        self.next_job += 1;
        id
    }

    /// `restore_job`: a job from storage, or a fresh submission with no stored tasks.
    pub fn restore_job(
        &mut self,
        id: u64,
        tasks: usize,
        max_attempts: u32,
        service: bool,
        cancelled: bool,
        stored: &[RestoredTask],
    ) -> Result<(), String> {
        if self.jobs.contains_key(&id) {
            return Err(format!("job {id} already exists"));
        }
        if tasks == 0 {
            return Err(format!("job {id} has no tasks"));
        }
        let mut all: Vec<Task> = (0..tasks).map(|_| Task::new()).collect();
        let mut seen = vec![false; tasks];
        let mut max_lease = 0;
        for rt in stored {
            let Some(t) = all.get_mut(rt.slot) else {
                return Err(format!("job {id}: task slot {} out of range", rt.slot));
            };
            if std::mem::replace(&mut seen[rt.slot], true) {
                return Err(format!("job {id}: task slot {} listed twice", rt.slot));
            }
            t.status = match rt.status {
                Status::Running | Status::Pending if cancelled => Status::Cancelled,
                Status::Running => Status::Pending,
                s => s,
            };
            t.attempts = rt.attempts;
            t.losses = rt.losses;
            if rt.status == Status::Running && !cancelled && service {
                // rc.4: the replica is started again, a restart like a lost worker.
                t.losses = t.losses.saturating_add(1);
            }
            if let Some((lease, _)) = rt.last {
                max_lease = max_lease.max(lease);
            }
            t.last = rt.last;
        }
        if cancelled {
            for t in all.iter_mut().filter(|t| t.status == Status::Pending) {
                t.status = Status::Cancelled;
            }
        }
        let mut job = Job::new(id, max_attempts, service, all);
        job.cancelled = cancelled;
        // A restored job that is already done is finished; its finish time is not modeled.
        job.finished = job.is_finished();
        if !job.pending.is_empty() {
            self.ready.insert(id);
        }
        self.jobs.insert(id, job);
        self.next_job = self.next_job.max(id.saturating_add(1));
        self.next_lease = self.next_lease.max(max_lease.saturating_add(1));
        Ok(())
    }

    /// `schedule`: as many queued tasks as capacity allows, jobs oldest first, tasks in queue order, each to the
    /// worker with the most free slots (ties to the lowest id).
    pub fn schedule(&mut self, now: i64) -> Vec<Assignment> {
        // 1.3: replicas whose restart backoff has passed join their queue first.
        while let Some(&first) = self.delayed.first() {
            if first.0 > now {
                break;
            }
            self.delayed.pop_first();
            let (_, job_id, slot) = first;
            if let Some(job) = self.jobs.get_mut(&job_id) {
                if !job.cancelled && job.tasks[slot].status == Status::Pending {
                    job.pending.push_back(slot);
                    self.ready.insert(job_id);
                }
            }
        }
        let mut out = Vec::new();
        let mut free: u64 = self.workers.values().map(|w| w.free_slots() as u64).sum();
        let mut cursor: Option<u64> = None;
        while free > 0 {
            let next = match cursor {
                None => self.ready.iter().next().copied(),
                Some(c) => self.ready.range(c + 1..).next().copied(),
            };
            let Some(job_id) = next else {
                break;
            };
            cursor = Some(job_id);
            let Some(job) = self.jobs.get_mut(&job_id) else {
                self.ready.remove(&job_id);
                continue;
            };
            while free > 0 {
                let Some(&slot) = job.pending.front() else {
                    break;
                };
                let best = self
                    .workers
                    .values()
                    .filter(|w| w.free_slots() >= 1)
                    .max_by_key(|w| (w.free_slots(), std::cmp::Reverse(w.id)))
                    .map(|w| w.id);
                let Some(wid) = best else {
                    break;
                };
                job.pending.pop_front();
                let lease = self.next_lease;
                self.next_lease += 1;
                let w = self.workers.get_mut(&wid).expect("the worker exists");
                w.inflight.insert((job_id, slot), lease);
                free -= 1;
                job.tasks[slot].status = Status::Running;
                job.held += 1;
                if self.track_unsent && job.service {
                    self.unsent.insert(lease);
                }
                let task = &mut job.tasks[slot];
                task.worker = Some(wid);
                task.lease = lease;
                task.assigned_at = now;
                out.push(Assignment {
                    worker: wid,
                    job: job_id,
                    slot,
                    attempt: task.attempts + task.losses + 1,
                    lease,
                });
            }
            if job.pending.is_empty() {
                self.ready.remove(&job_id);
            }
        }
        out
    }

    /// `complete`: applied only if the task is in flight on `from` under exactly `lease`; anything else is Stale
    /// and changes nothing.
    #[allow(clippy::too_many_arguments)]
    pub fn complete(
        &mut self,
        from: u64,
        job_id: u64,
        slot: usize,
        lease: u64,
        success: bool,
        counts: bool,
        now: i64,
    ) -> Completion {
        let key = (job_id, slot);
        let Some(w) = self.workers.get_mut(&from) else {
            return Completion::Stale;
        };
        match w.inflight.get(&key) {
            Some(&l) if l == lease => {}
            _ => return Completion::Stale,
        }
        let Some(job) = self.jobs.get_mut(&job_id) else {
            return Completion::Stale;
        };
        let Some(task) = job.tasks.get(slot) else {
            return Completion::Stale;
        };
        if task.worker != Some(from)
            || task.lease != lease
            || !matches!(task.status, Status::Running | Status::Cancelled)
        {
            return Completion::Stale;
        }
        w.inflight.remove(&key);
        job.unhold(slot);
        if job.tasks[slot].status == Status::Cancelled {
            job.tasks[slot].last = Some((lease, success));
            return Completion::Released;
        }
        if job.service {
            // 1.3: a replica that exits, however it exits, is started again after a backoff (rc.4 counts the exit
            // as an attempt). rc.7 (CM13-06): an attempt whose process never started (`counts` false) is not counted,
            // but backs off all the same.
            let t = &mut job.tasks[slot];
            if counts {
                t.attempts = t.attempts.saturating_add(1);
            }
            if now - t.assigned_at >= STABLE_RUN {
                t.crash_streak = 0;
            } else {
                t.crash_streak = t.crash_streak.saturating_add(1);
            }
            let wait = restart_backoff(t.crash_streak.saturating_sub(1));
            t.last = Some((lease, success));
            t.status = Status::Pending;
            self.delayed.insert((now + wait, job_id, slot));
            return Completion::Accepted;
        }
        if success {
            job.tasks[slot].status = Status::Succeeded;
        } else {
            job.tasks[slot].attempts += 1;
            if job.cancelled {
                job.tasks[slot].status = Status::Cancelled;
            } else if job.tasks[slot].attempts >= job.max_attempts.max(1) {
                job.tasks[slot].status = Status::Failed;
            } else {
                job.tasks[slot].status = Status::Pending;
                job.pending.push_back(slot);
                self.ready.insert(job_id);
            }
        }
        job.tasks[slot].last = Some((lease, success));
        job.mark_finished_if_done();
        Completion::Accepted
    }

    /// `remove_worker`: its held tasks, highest key first; a running one is lost (requeued at the front, or failed
    /// at `MAX_LOSSES`, or cancelled with its job). Returns each held task after the removal, and the jobs that
    /// finished.
    pub fn remove_worker(&mut self, id: u64) -> (Vec<Loss>, Vec<u64>) {
        let Some(w) = self.workers.remove(&id) else {
            return (Vec::new(), Vec::new());
        };
        let mut held: Vec<((u64, usize), u64)> = w.inflight.into_iter().collect();
        held.sort_unstable_by_key(|&(key, _)| std::cmp::Reverse(key));
        let mut losses = Vec::new();
        let mut finished = Vec::new();
        for ((job_id, slot), lease) in held {
            let Some(job) = self.jobs.get_mut(&job_id) else {
                continue;
            };
            let t = &job.tasks[slot];
            if t.worker != Some(id) || t.lease != lease {
                continue;
            }
            job.unhold(slot);
            // rc.6 (CM13-05): a replica whose `Assign` was never sent did not run; it is placed again without a loss.
            let unsent = self.unsent.remove(&lease);
            if job.tasks[slot].status == Status::Running {
                if !unsent {
                    job.tasks[slot].losses += 1;
                }
                // 1.3: a service keeps its replicas whatever happens to workers.
                if job.tasks[slot].losses >= MAX_LOSSES && !job.service {
                    job.tasks[slot].status = Status::Failed;
                } else if job.cancelled {
                    job.tasks[slot].status = Status::Cancelled;
                } else {
                    job.tasks[slot].status = Status::Pending;
                    job.pending.push_front(slot);
                    self.ready.insert(job_id);
                }
            }
            losses.push(Loss {
                job: job_id,
                slot,
                lease,
                status: job.tasks[slot].status,
                losses: job.tasks[slot].losses,
            });
            if job.mark_finished_if_done() {
                finished.push(job_id);
            }
        }
        (losses, finished)
    }

    /// `cancel`: pending tasks become Cancelled; running ones become Cancelled, keep their reservation, and get an
    /// abort. Returns the aborts (every task still held, as a repeated cancel re-reports them) and whether the job
    /// just finished; `None` for an unknown job.
    /// rc.5's `Scheduler::unstarted` (CM13-04): undoes a held service replica's dispatch under `lease` on `worker`,
    /// whose `Assign` was never sent. The worker never started it, so no counter changes.
    pub fn unstarted(
        &mut self,
        worker: u64,
        job_id: u64,
        slot: usize,
        lease: u64,
        retry: bool,
        now: i64,
    ) -> Unstarted {
        let key = (job_id, slot);
        let Some(w) = self.workers.get_mut(&worker) else {
            return Unstarted::Stale;
        };
        if w.inflight.get(&key) != Some(&lease) {
            return Unstarted::Stale;
        }
        let Some(job) = self.jobs.get_mut(&job_id) else {
            return Unstarted::Stale;
        };
        if !job.service {
            return Unstarted::Stale;
        }
        let Some(t) = job.tasks.get(slot) else {
            return Unstarted::Stale;
        };
        if t.worker != Some(worker) || t.lease != lease {
            return Unstarted::Stale;
        }
        match t.status {
            Status::Cancelled => {
                w.inflight.remove(&key);
                self.unsent.remove(&lease);
                job.unhold(slot);
                Unstarted::Released {
                    finished: job.mark_finished_if_done(),
                }
            }
            Status::Running if retry => {
                w.inflight.remove(&key);
                self.unsent.remove(&lease);
                job.unhold(slot);
                job.tasks[slot].status = Status::Pending;
                self.delayed
                    .insert((now + super::UNSTARTED_RETRY, job_id, slot));
                Unstarted::Retry
            }
            _ => Unstarted::Stale,
        }
    }

    pub fn cancel(&mut self, id: u64) -> Option<(Vec<Abort>, bool)> {
        let job = self.jobs.get_mut(&id)?;
        job.cancelled = true;
        while let Some(slot) = job.pending.pop_front() {
            job.tasks[slot].status = Status::Cancelled;
        }
        if job.service {
            // 1.3: replicas waiting out a backoff are pending but not queued.
            for t in job.tasks.iter_mut().filter(|t| t.status == Status::Pending) {
                t.status = Status::Cancelled;
            }
        }
        self.ready.remove(&id);
        let mut aborts = Vec::new();
        if job.held > 0 {
            for slot in 0..job.tasks.len() {
                let t = &job.tasks[slot];
                let Some(w) = t.worker else { continue };
                let lease = t.lease;
                if t.status == Status::Running {
                    job.tasks[slot].status = Status::Cancelled;
                }
                aborts.push(Abort {
                    worker: w,
                    job: id,
                    slot,
                    lease,
                });
            }
        }
        let finished = job.mark_finished_if_done();
        Some((aborts, finished))
    }
}
