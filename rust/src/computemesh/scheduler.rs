//! A port of ComputeMesh 1.2.1's `src/scheduler.rs`: placement, completion with its lease fence, worker loss,
//! cancel, and restore. Every task takes one slot; memory, GPUs, tags, dependencies, and garbage collection are
//! left out (ADR-0047). The scheduler is a pure state machine: the coordinator persists and notes what it does.
//!
//! Services (ADR-0053 E4, read at `101532e`): a replica that exits is pending again after `restart_backoff`, with
//! no attempt limit; a lost replica has no loss bound; `set_replica_status` is lease-fenced; and `view` gives the
//! endpoints (running and ready) and `restarts`. What changed from rc.4 to rc.7 is asked of the version's [`Rules`]
//! (ADR-0063): which ends count as a restart, whether a dispatch is unsent until its `Assign` leaves, and where a run
//! is timed. A job without a service runs exactly as before, whatever the rules.

use super::{
    restart_backoff, Completion, LastResult, ReplicaState, Rules, RunEnd, RunTimed, Service,
    Status, Version, MAX_LOSSES, RETRY_WAIT, STABLE_RUN, UNSTARTED_RETRY,
};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ops::Bound;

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
    /// Services: the current run's health, as its worker last reported it.
    pub replica: Option<ReplicaState>,
    /// Services: exits in a row after short runs (not persisted).
    pub crash_streak: u32,
    /// Services: the tick of the current assignment, for [`RunTimed::SinceDispatch`].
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
            replica: None,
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

/// Pending tasks that failed on the same workers.
#[derive(Debug, Clone)]
struct Retries {
    queue: VecDeque<usize>,
    /// When one of them was last placed, or the first one queued.
    since: i64,
}

#[derive(Debug, Clone)]
pub struct Job {
    pub id: u64,
    pub max_attempts: u32,
    pub tasks: Vec<Task>,
    pub pending: VecDeque<usize>,
    pub cancelled: bool,
    /// 1.7.0's `Job::retries` ([`Rules::retries_elsewhere`]): pending batch tasks that already failed, by the workers
    /// they failed on, sorted. They are not in `pending`.
    retries: BTreeMap<Vec<u64>, Retries>,
    /// The workers each unfinished batch task has failed on, sorted. Not stored.
    failed_on: BTreeMap<usize, Vec<u64>>,
    /// Tasks holding resources on a worker.
    pub held: usize,
    pub finished: bool,
    pub service: Option<Service>,
}

/// `JobView`'s service fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    pub replicas: u32,
    pub ready: u32,
    pub restarts: u32,
    /// Leases of the replicas that are running and ready.
    pub endpoints: Vec<u64>,
}

impl Job {
    fn new(id: u64, max_attempts: u32, tasks: Vec<Task>) -> Job {
        let pending = tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.status == Status::Pending)
            .map(|(slot, _)| slot)
            .collect();
        Job {
            id,
            max_attempts,
            tasks,
            pending,
            retries: BTreeMap::new(),
            failed_on: BTreeMap::new(),
            cancelled: false,
            held: 0,
            finished: false,
            service: None,
        }
    }

    /// `Job::view` for a service: `None` for a plain job. `restarts` is the sum of the replicas' attempts, and from
    /// rc.4 on of their losses too.
    pub fn view(&self, rules: &Rules) -> Option<View> {
        let service = self.service?;
        let endpoints: Vec<u64> = self
            .tasks
            .iter()
            .filter(|t| t.status == Status::Running && t.replica == Some(ReplicaState::Ready))
            .map(|t| t.lease)
            .collect();
        Some(View {
            replicas: service.replicas,
            ready: endpoints.len() as u32,
            restarts: self
                .tasks
                .iter()
                .map(|t| {
                    let losses = if rules.restarts_count_losses {
                        t.losses
                    } else {
                        0
                    };
                    t.attempts.saturating_add(losses)
                })
                .fold(0, u32::saturating_add),
            endpoints,
        })
    }

    pub fn count(&self, status: Status) -> usize {
        self.tasks.iter().filter(|t| t.status == status).count()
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

    /// 1.7.0's `Job::enqueue`: at the front for lost work, which has already waited once, else at the back. A task that
    /// never failed on a worker is in `pending`, as every task is under the earlier rules.
    fn enqueue(&mut self, slot: usize, front: bool, now: i64) {
        let queue = match self.failed_on.get(&slot) {
            None => &mut self.pending,
            Some(workers) => {
                let group = self.retries.entry(workers.clone());
                let new = || Retries {
                    queue: VecDeque::new(),
                    since: now,
                };
                &mut group.or_insert_with(new).queue
            }
        };
        if front {
            queue.push_front(slot);
        } else {
            queue.push_back(slot);
        }
    }

    fn has_queued(&self) -> bool {
        !self.pending.is_empty() || !self.retries.is_empty()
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

/// 1.7.0's `place`: the worker for a task that has failed on `failed_on` before, the one with the most free slots (then
/// the lowest id) that it has not failed on. If none of those is free, any other, but only if none could take the task
/// even once the batch work there has ended, or if the task is `overdue`. Every task takes one slot, so for a task that
/// never failed this is the earlier rule: the worker with the most free slots.
fn place(
    workers: &BTreeMap<u64, Worker>,
    services: &BTreeSet<u64>,
    failed_on: &[u64],
    overdue: bool,
) -> Option<u64> {
    let load = |w: &&Worker| (w.free_slots(), Reverse(w.id));
    let new = |w: &&Worker| !failed_on.contains(&w.id);
    let fits = || workers.values().filter(|w| w.free_slots() >= 1);
    if let Some(w) = fits().filter(new).max_by_key(load) {
        return Some(w.id);
    }
    let any = fits().max_by_key(load)?;
    let held = |w: &Worker| {
        w.inflight
            .keys()
            .filter(|(j, _)| services.contains(j))
            .count() as u32
    };
    let waits = !overdue && workers.values().any(|w| new(&w) && w.slots > held(w));
    (!waits).then_some(any.id)
}

/// One placement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assignment {
    pub worker: u64,
    pub job: u64,
    pub slot: usize,
    pub attempt: u32,
    pub lease: u64,
    pub service: Option<Service>,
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

#[derive(Debug, Clone)]
pub struct Scheduler {
    pub jobs: BTreeMap<u64, Job>,
    pub workers: BTreeMap<u64, Worker>,
    /// Jobs with pending work.
    ready: BTreeSet<u64>,
    next_job: u64,
    next_lease: u64,
    /// Service replicas waiting out their restart backoff: `(due tick, job, slot)`, pending but not queued.
    delayed: BTreeSet<(i64, u64, usize)>,
    /// rc.6's `InFlight::unsent`, by lease: service replicas whose `Assign` is still held (leases are unique). Always
    /// empty unless the rules leave an unsent dispatch uncounted.
    unsent: BTreeSet<u64>,
    rules: Rules,
}

impl Scheduler {
    /// `Scheduler::with_seeds`: ids and leases start at the given values, never below 1. The rules are 1.2.1's until
    /// [`Scheduler::under`] names others.
    pub fn with_seeds(next_job: u64, next_lease: u64) -> Scheduler {
        Scheduler {
            jobs: BTreeMap::new(),
            workers: BTreeMap::new(),
            ready: BTreeSet::new(),
            next_job: next_job.max(1),
            next_lease: next_lease.max(1),
            delayed: BTreeSet::new(),
            unsent: BTreeSet::new(),
            rules: Version::V1_2_1.rules(),
        }
    }

    /// The same scheduler under another version's rules.
    pub fn under(mut self, rules: Rules) -> Scheduler {
        self.rules = rules;
        self
    }

    /// rc.6's `Scheduler::mark_sent`: the held `Assign` under `lease` was sent, so losing its worker now counts. No
    /// effect on any other lease.
    pub fn mark_sent(&mut self, lease: u64) {
        self.unsent.remove(&lease);
    }

    /// Is the `Assign` under `lease` still held?
    pub fn unsent(&self, lease: u64) -> bool {
        self.unsent.contains(&lease)
    }

    /// 1.7.0's `retry_overdue`: have some retries waited so long for another worker that one may go back to a worker it
    /// failed on?
    pub fn retry_overdue(&self, now: i64) -> bool {
        let jobs = self.ready.iter().filter_map(|id| self.jobs.get(id));
        let mut groups = jobs.flat_map(|j| j.retries.values());
        groups.any(|r| now - r.since >= RETRY_WAIT)
    }

    /// The service's view under this scheduler's rules; `None` for a plain or unknown job.
    pub fn view(&self, job: u64) -> Option<View> {
        self.jobs.get(&job)?.view(&self.rules)
    }

    /// `next_restart_due`: when the next delayed replica restart is due, if any.
    pub fn next_restart_due(&self) -> Option<i64> {
        self.delayed.first().map(|&(at, _, _)| at)
    }

    /// `set_replica_status`: applies a worker's report on a replica's health only from the worker holding it
    /// under `lease`. Returns whether the fence let it through, and whether anything changed.
    pub fn set_replica_status(
        &mut self,
        from: u64,
        job: u64,
        slot: usize,
        lease: u64,
        state: ReplicaState,
    ) -> (bool, bool) {
        if !self.workers.contains_key(&from) {
            return (false, false);
        }
        let Some(j) = self.jobs.get_mut(&job) else {
            return (false, false);
        };
        if j.service.is_none() {
            return (false, false);
        }
        let Some(t) = j.tasks.get_mut(slot) else {
            return (false, false);
        };
        if t.worker != Some(from) || t.lease != lease || t.status != Status::Running {
            return (false, false);
        }
        let changed = t.replica != Some(state);
        t.replica = Some(state);
        (true, changed)
    }

    pub fn next_job_id(&self) -> u64 {
        self.next_job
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

    /// May the held `Assign` of `lease` on `worker` be sent? ComputeMesh's `running_lease`: the lease is in flight there
    /// and its task is still running. Rules without `held_start_rechecked` leave out the second condition.
    pub fn may_start(&self, worker: u64, lease: u64) -> bool {
        self.workers.get(&worker).is_some_and(|w| {
            w.inflight.iter().any(|(&(job, slot), &l)| {
                l == lease
                    && (!self.rules.held_start_rechecked
                        || self
                            .jobs
                            .get(&job)
                            .and_then(|j| j.tasks.get(slot))
                            .is_some_and(|t| t.status == Status::Running))
            })
        })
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
        cancelled: bool,
        stored: &[RestoredTask],
        service: Option<Service>,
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
            if self.rules.start_recorded
                && rt.status == Status::Running
                && !cancelled
                && service.is_some()
            {
                // rc.4 stores a running replica as running: it is started again, a restart like a lost worker.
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
        let mut job = Job::new(id, max_attempts, all);
        job.cancelled = cancelled;
        job.service = service;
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
        // Service replicas whose restart backoff has passed join the back of their queue.
        while let Some(&first) = self.delayed.first() {
            if first.0 > now {
                break;
            }
            self.delayed.pop_first();
            let (_, job_id, slot) = first;
            if let Some(job) = self.jobs.get_mut(&job_id) {
                if !job.cancelled && job.tasks[slot].status == Status::Pending {
                    job.enqueue(slot, false, now);
                    self.ready.insert(job_id);
                }
            }
        }
        let mut out = Vec::new();
        let services: BTreeSet<u64> = self
            .jobs
            .values()
            .filter(|j| j.service.is_some())
            .map(|j| j.id)
            .collect();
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
            // Tasks that never failed first, then, in 1.7.0, each group of retries.
            let mut group: Option<Vec<u64>> = None;
            loop {
                while free > 0 {
                    let mut retries = group.as_ref().and_then(|g| job.retries.get_mut(g));
                    let front = match &retries {
                        None => job.pending.front(),
                        Some(r) => r.queue.front(),
                    };
                    let Some(&slot) = front else {
                        break;
                    };
                    let overdue = retries
                        .as_ref()
                        .is_some_and(|r| now - r.since >= RETRY_WAIT);
                    let failed_on = group.as_deref().unwrap_or(&[]);
                    let Some(wid) = place(&self.workers, &services, failed_on, overdue) else {
                        break;
                    };
                    match &mut retries {
                        None => job.pending.pop_front(),
                        Some(r) => {
                            r.since = now;
                            r.queue.pop_front()
                        }
                    };
                    let lease = self.next_lease;
                    self.next_lease += 1;
                    let w = self.workers.get_mut(&wid).expect("the worker exists");
                    w.inflight.insert((job_id, slot), lease);
                    free -= 1;
                    job.tasks[slot].status = Status::Running;
                    job.held += 1;
                    let service = job.service;
                    if self.rules.unsent_uncounted && service.is_some() {
                        self.unsent.insert(lease);
                    }
                    let task = &mut job.tasks[slot];
                    task.worker = Some(wid);
                    task.lease = lease;
                    task.replica = None;
                    task.assigned_at = now;
                    out.push(Assignment {
                        worker: wid,
                        job: job_id,
                        slot,
                        attempt: task.attempts + task.losses + 1,
                        lease,
                        service,
                    });
                }
                let next = match &group {
                    None => job.retries.keys().next().cloned(),
                    Some(g) => {
                        let after = (Bound::Excluded(g.clone()), Bound::Unbounded);
                        job.retries.range(after).next().map(|(g, _)| g.clone())
                    }
                };
                if let Some(g) = &group {
                    if job.retries.get(g).is_some_and(|r| r.queue.is_empty()) {
                        job.retries.remove(g);
                    }
                }
                group = next;
                if group.is_none() || free == 0 {
                    break;
                }
            }
            if !job.has_queued() {
                self.ready.remove(&job_id);
            }
        }
        out
    }

    /// `complete`: applied only if the task is in flight on `from` under exactly `lease`; anything else is Stale
    /// and changes nothing.
    /// `now` is the tick of the result. A replica that exits, however it exits, is pending again once
    /// `restart_backoff` has passed; one whose process never started backs off too, counted as a restart or not by the
    /// rules (CM13-06).
    pub fn complete(
        &mut self,
        from: u64,
        job_id: u64,
        slot: usize,
        lease: u64,
        end: RunEnd,
        now: i64,
    ) -> Completion {
        let RunEnd {
            success,
            started,
            ran,
        } = end;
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
        if let Some(service) = job.service {
            let t = &mut job.tasks[slot];
            if started || !self.rules.unstarted_uncounted {
                t.attempts = t.attempts.saturating_add(1);
            }
            t.replica = None;
            let ran = match self.rules.run_timed {
                RunTimed::AtWorker => ran,
                RunTimed::SinceDispatch => now - t.assigned_at,
            };
            if ran >= STABLE_RUN {
                t.crash_streak = 0;
            } else {
                t.crash_streak = t.crash_streak.saturating_add(1);
            }
            let wait = restart_backoff(t.crash_streak.saturating_sub(1), service.max_backoff_secs);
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
                if self.rules.retries_elsewhere {
                    let on = job.failed_on.entry(slot).or_default();
                    if let Err(i) = on.binary_search(&from) {
                        on.insert(i, from);
                    }
                }
                job.enqueue(slot, false, now);
                self.ready.insert(job_id);
            }
        }
        if job.tasks[slot].status != Status::Pending {
            job.failed_on.remove(&slot);
        }
        job.tasks[slot].last = Some((lease, success));
        job.mark_finished_if_done();
        Completion::Accepted
    }

    /// `remove_worker`: its held tasks, highest key first; a running one is lost (requeued at the front, or failed
    /// at `MAX_LOSSES`, or cancelled with its job). Returns each held task after the removal, and the jobs that
    /// finished.
    pub fn remove_worker(&mut self, id: u64, now: i64) -> (Vec<Loss>, Vec<u64>) {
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
                job.tasks[slot].replica = None;
                // A service keeps its replicas whatever happens to workers.
                if job.tasks[slot].losses >= MAX_LOSSES && job.service.is_none() {
                    job.tasks[slot].status = Status::Failed;
                    job.failed_on.remove(&slot);
                } else if job.cancelled {
                    job.tasks[slot].status = Status::Cancelled;
                } else {
                    job.tasks[slot].status = Status::Pending;
                    job.enqueue(slot, true, now);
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
        if job.service.is_none() {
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
                self.delayed.insert((now + UNSTARTED_RETRY, job_id, slot));
                Unstarted::Retry
            }
            _ => Unstarted::Stale,
        }
    }

    /// `cancel`: pending tasks become Cancelled; running ones become Cancelled, keep their reservation, and get an
    /// abort. Returns the aborts (every task still held, as a repeated cancel re-reports them) and whether the job
    /// just finished; `None` for an unknown job.
    pub fn cancel(&mut self, id: u64) -> Option<(Vec<Abort>, bool)> {
        let job = self.jobs.get_mut(&id)?;
        job.cancelled = true;
        let retries = std::mem::take(&mut job.retries);
        let retries = retries.into_values().flat_map(|r| r.queue);
        for slot in std::mem::take(&mut job.pending).into_iter().chain(retries) {
            job.tasks[slot].status = Status::Cancelled;
        }
        job.failed_on.clear();
        if job.service.is_some() {
            // Replicas waiting out a restart backoff are pending but not queued.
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
