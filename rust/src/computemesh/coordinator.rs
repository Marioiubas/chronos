//! The ComputeMesh coordinator (`src/coordinator.rs`, `src/persist.rs`, `src/hub.rs`) as the model runs it
//! (ADR-0047): the ported scheduler; a persister that group-commits queued batches, retries a failed group batch
//! by batch, and acknowledges after the outcome; the disk; the artifact hub's pins; and the start sequence of
//! `bump_epoch`, `restore`, and pin reconciliation. Every decision the checker needs is recorded as a [`Note`].

use super::connection::Link;
use super::disk::{Disk, Op};
use super::scheduler::{Assignment, Scheduler, Unstarted};
use super::{
    Body, Completion, ComputeMesh, Config, Msg, Note, Status, COORDINATOR_PING, EVICTION,
    HOUSEKEEPING, LEASE_EPOCH_SHIFT, MAX_GROUP,
};
use crate::core::NodeId;
use crate::error::Result;
use crate::network::{Message, NodeBehavior, NodeContext};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

const COMMIT: &str = "commit";
const HOUSEKEEP: &str = "housekeeping";
const PING: &str = "ping";

type Ctx<'a, 'b> = &'a mut NodeContext<'b, ComputeMesh>;
type ConnKey = (NodeId, u32);

/// What runs once a batch's commit has an outcome.
enum Ack {
    None,
    Submit {
        job: u64,
        tasks: u32,
        max_attempts: u32,
        service: bool,
    },
    Cancel {
        job: u64,
        finished: Vec<u64>,
    },
    /// `persist_and_publish`: publish (whatever the outcome), then flag durable (only on success).
    Persist {
        finished: Vec<u64>,
        pubs: Vec<(u64, u64)>,
    },
    /// rc.5 (CM13-04): service replica assignments held until their start records commit (`HeldDispatch`).
    Start {
        assigns: Vec<Assignment>,
    },
}

struct Batch {
    ops: Vec<Op>,
    bad: bool,
    ack: Ack,
}

struct Conn {
    link: Link,
    worker: u64,
    last_seen: i64,
    rto_armed: bool,
}

/// What a process holds in memory; lost at every crash.
struct Up {
    sched: Scheduler,
    /// `FinishMarks`: sent, and durable once their batch committed.
    sent_marks: BTreeSet<u64>,
    durable: BTreeSet<u64>,
    conns: BTreeMap<ConnKey, Conn>,
    workers: BTreeMap<u64, ConnKey>,
    next_worker: u64,
    queue: Vec<Batch>,
    commit_armed: bool,
    /// 1.3: each service's last noted `(restarts, running)`.
    noted: BTreeMap<u64, (u32, usize)>,
}

pub struct CoordinatorNode {
    config: Rc<Config>,
    /// Ticks of the coordinator's power losses, from the fault schedule.
    power_losses: Rc<Vec<i64>>,
    disk: Disk,
    /// `index.db` (synchronous FULL): owner → leases whose outputs it pins.
    hub: BTreeMap<String, BTreeSet<u64>>,
    last_callback: i64,
    up: Option<Up>,
    /// rc.5: hold a service replica's `Assign` until its start record commits (CM13-04's fix); rc.4 sends it first.
    held_starts: bool,
    /// rc.6 (CM13-05's fix): a held replica is `unsent` until its `Assign` goes, and a worker lost meanwhile counts no
    /// restart; rc.5 counts one.
    unsent_no_loss: bool,
    /// rc.7 (CM13-06's fix): a service replica's result that says its process never started counts no restart; rc.6
    /// ignores the flag (its workers never sent it), so the attempt counts.
    not_started_no_restart: bool,
}

fn candidate(lease: u64) -> String {
    format!("candidate:{lease}")
}

fn job_owner(job: u64) -> String {
    format!("job:{job}")
}

fn rto_timer(key: ConnKey) -> String {
    format!("rto:{}:{}", key.0.number(), key.1)
}

fn parse_rto_timer(name: &str) -> Option<ConnKey> {
    let mut parts = name.strip_prefix("rto:")?.split(':');
    let node: u32 = parts.next()?.parse().ok()?;
    let conn = parts.next()?.parse().ok()?;
    if node == 0 {
        return None;
    }
    Some((NodeId::of(node), conn))
}

impl CoordinatorNode {
    pub fn new(
        config: Rc<Config>,
        power_losses: Rc<Vec<i64>>,
        held_starts: bool,
        unsent_no_loss: bool,
        not_started_no_restart: bool,
    ) -> CoordinatorNode {
        let disk = Disk::new(config.full_sync, config.checkpoint);
        CoordinatorNode {
            config,
            power_losses,
            disk,
            hub: BTreeMap::new(),
            last_callback: 0,
            up: None,
            held_starts,
            unsent_no_loss,
            not_started_no_restart,
        }
    }

    fn up(&mut self) -> &mut Up {
        self.up.as_mut().expect("a coordinator in a callback is up")
    }

    fn touch(&mut self, ctx: Ctx) -> Result<i64> {
        let now = ctx.now()?.ticks() as i64;
        self.last_callback = now;
        Ok(now)
    }

    // ---- The artifact hub.

    fn pin(&mut self, ctx: Ctx, owner: String, lease: u64, via: &'static str) {
        if self.hub.entry(owner.clone()).or_default().insert(lease) {
            ctx.observe(Note::Pinned { owner, lease, via });
        }
    }

    fn unpin_owner(&mut self, ctx: Ctx, owner: &str) {
        if let Some(leases) = self.hub.remove(owner) {
            for lease in leases {
                ctx.observe(Note::Unpinned {
                    owner: owner.to_string(),
                    lease,
                });
            }
        }
    }

    // ---- The start sequence.

    fn start(&mut self, ctx: Ctx, kept: usize, lost: usize) -> Result<()> {
        let image = self.disk.image();
        let epoch = image.epoch + 1;
        self.disk.commit(vec![Op::Epoch(epoch)]);
        let max_id = image.jobs.keys().max().copied().unwrap_or(0);
        let next_job = image.next_job.unwrap_or(1).max(max_id + 1);
        let mut sched = Scheduler::with_seeds(next_job, (epoch << LEASE_EPOCH_SHIFT).max(1));
        if self.unsent_no_loss {
            sched.track_unsent();
        }
        let mut sent_marks = BTreeSet::new();
        let mut restored = Vec::new();
        for (&id, row) in &image.jobs {
            if sched
                .restore_job(
                    id,
                    row.tasks,
                    row.max_attempts,
                    row.service,
                    row.cancelled,
                    &row.restored(),
                )
                .is_err()
            {
                continue;
            }
            if row.finished {
                sent_marks.insert(id);
            }
            let job = sched.job(id).expect("just restored");
            restored.push(Note::RestoredJob {
                job: id,
                max_attempts: row.max_attempts,
                service: row.service,
                cancelled: row.cancelled,
                finished: row.finished,
                statuses: job.statuses(),
                lasts: job.tasks.iter().map(|t| t.last).collect(),
            });
        }
        ctx.observe(Note::Epoch {
            epoch,
            next_lease: sched.next_lease(),
            kept,
            lost,
        });
        for note in restored {
            ctx.observe(note);
        }
        // `reconcile_pins`: candidates of committed successes are published; every candidate is released; `job:`
        // pins of jobs that do not exist are dropped.
        let published: BTreeMap<u64, u64> = sched
            .jobs
            .values()
            .flat_map(|job| {
                job.tasks.iter().filter_map(move |t| match t.last {
                    Some((lease, true)) => Some((lease, job.id)),
                    _ => None,
                })
            })
            .collect();
        let (mut republished, mut released, mut dropped) = (0, 0, 0);
        let owners: Vec<String> = self.hub.keys().cloned().collect();
        for owner in owners.iter().filter(|o| o.starts_with("candidate:")) {
            let lease: Option<u64> = owner["candidate:".len()..].parse().ok();
            if let Some(&job) = lease.and_then(|l| published.get(&l)) {
                self.pin(ctx, job_owner(job), lease.expect("parsed"), "reconcile");
                republished += 1;
            }
            self.unpin_owner(ctx, owner);
            released += 1;
        }
        let owners: Vec<String> = self.hub.keys().cloned().collect();
        for owner in owners.iter().filter(|o| o.starts_with("job:")) {
            let exists = owner["job:".len()..]
                .parse::<u64>()
                .is_ok_and(|job| sched.job(job).is_some());
            if !exists {
                self.unpin_owner(ctx, owner);
                dropped += 1;
            }
        }
        ctx.observe(Note::Reconciled {
            republished,
            released,
            dropped,
        });
        self.up = Some(Up {
            sched,
            durable: sent_marks.clone(),
            sent_marks,
            conns: BTreeMap::new(),
            workers: BTreeMap::new(),
            next_worker: 1,
            queue: Vec::new(),
            commit_armed: false,
            noted: BTreeMap::new(),
        });
        self.note_services(ctx);
        ctx.start_timer(HOUSEKEEP, HOUSEKEEPING)?;
        ctx.start_timer(PING, COORDINATOR_PING)
    }

    // ---- The persister.

    fn enqueue(&mut self, ctx: Ctx, ops: Vec<Op>, ack: Ack) -> Result<()> {
        let bad = !ops.is_empty()
            && self.config.batch_fail > 0
            && ctx.draw_disk(1000)? < self.config.batch_fail;
        let commit = self.config.commit;
        let up = self.up();
        up.queue.push(Batch { ops, bad, ack });
        if !up.commit_armed {
            up.commit_armed = true;
            ctx.start_timer(COMMIT, commit)?;
        }
        Ok(())
    }

    fn commit(&mut self, ctx: Ctx) -> Result<()> {
        let up = self.up();
        up.commit_armed = false;
        let take = up.queue.len().min(MAX_GROUP);
        let group: Vec<Batch> = up.queue.drain(..take).collect();
        let mut outcomes = Vec::with_capacity(group.len());
        let mut transactions = 0;
        if group.iter().all(|b| !b.bad) {
            let all: Vec<Op> = group.iter().flat_map(|b| b.ops.iter().cloned()).collect();
            if !all.is_empty() {
                self.disk.commit(all);
                transactions = 1;
            }
            outcomes.resize(group.len(), true);
        } else {
            for batch in &group {
                if batch.bad {
                    outcomes.push(false);
                } else {
                    if !batch.ops.is_empty() {
                        self.disk.commit(batch.ops.clone());
                        transactions += 1;
                    }
                    outcomes.push(true);
                }
            }
        }
        let (mut jobs, mut cancels, mut finishes, mut tasks) =
            (Vec::new(), Vec::new(), Vec::new(), 0);
        for (batch, ok) in group.iter().zip(&outcomes) {
            if !ok {
                continue;
            }
            for op in &batch.ops {
                match op {
                    Op::InsertJob { id, .. } => jobs.push(*id),
                    Op::MarkCancelled(id) => cancels.push(*id),
                    Op::MarkFinished(id) => finishes.push(*id),
                    Op::Task { .. } => tasks += 1,
                    Op::Epoch(_) | Op::NextJob(_) => {}
                }
            }
        }
        ctx.observe(Note::Committed {
            transactions,
            batches: group.len(),
            lost: outcomes.iter().filter(|ok| !**ok).count(),
            jobs,
            cancels,
            finishes,
            tasks,
        });
        for (batch, ok) in group.into_iter().zip(outcomes) {
            self.acknowledge(ctx, batch.ack, ok)?;
        }
        let commit = self.config.commit;
        let up = self.up();
        if !up.queue.is_empty() && !up.commit_armed {
            up.commit_armed = true;
            ctx.start_timer(COMMIT, commit)?;
        }
        Ok(())
    }

    fn acknowledge(&mut self, ctx: Ctx, ack: Ack, ok: bool) -> Result<()> {
        match ack {
            Ack::None => Ok(()),
            Ack::Submit {
                job,
                tasks,
                max_attempts,
                service,
            } => {
                if !ok {
                    ctx.observe(Note::SubmitFailed { job });
                    return Ok(());
                }
                if self
                    .up()
                    .sched
                    .restore_job(job, tasks as usize, max_attempts, service, false, &[])
                    .is_err()
                {
                    ctx.observe(Note::SubmitFailed { job });
                    return Ok(());
                }
                ctx.observe(Note::Submitted {
                    job,
                    tasks,
                    max_attempts,
                    service,
                });
                self.dispatch(ctx)
            }
            Ack::Start { assigns } => self.held_dispatches(ctx, assigns, ok),
            Ack::Cancel { job, finished } => {
                if ok {
                    self.mark_durable(ctx, &finished);
                    ctx.observe(Note::CancelOk { job });
                } else {
                    ctx.observe(Note::CancelFailed {
                        job,
                        reason: "not committed",
                    });
                }
                Ok(())
            }
            Ack::Persist { finished, pubs } => {
                for (job, lease) in pubs {
                    self.pin(ctx, job_owner(job), lease, "result");
                    self.unpin_owner(ctx, &candidate(lease));
                }
                if ok {
                    self.mark_durable(ctx, &finished);
                }
                Ok(())
            }
        }
    }

    fn mark_durable(&mut self, ctx: Ctx, finished: &[u64]) {
        let image = self.disk.image();
        let up = self.up.as_mut().expect("up");
        for &id in finished {
            if !up.sent_marks.contains(&id) {
                continue;
            }
            up.durable.insert(id);
            let memory = up.sched.job(id).map(|j| j.statuses()).unwrap_or_default();
            let disk = image
                .jobs
                .get(&id)
                .map(|r| r.statuses())
                .unwrap_or_default();
            ctx.observe(Note::Durable {
                job: id,
                memory,
                disk,
            });
        }
    }

    /// `persist::task_op`: the task's durable row; a running batch task is stored as pending, a running service
    /// replica as running (rc.4).
    fn task_op(&mut self, job: u64, slot: usize) -> Option<Op> {
        let j = self.up().sched.job(job)?;
        let service = j.service;
        let t = j.tasks.get(slot)?.clone();
        let status = if t.status == Status::Running && !service {
            Status::Pending
        } else {
            t.status
        };
        Some(Op::Task {
            job,
            slot,
            status,
            attempts: t.attempts,
            losses: t.losses,
            last: t.last,
        })
    }

    /// `FinishMarks::check`.
    fn finish_check(&mut self, job: u64, ops: &mut Vec<Op>, done: &mut Vec<u64>) {
        let up = self.up();
        if up.sched.job(job).is_some_and(|j| j.is_finished()) && up.sent_marks.insert(job) {
            ops.push(Op::MarkFinished(job));
            done.push(job);
        }
    }

    /// `persist_and_publish`: unacknowledged unless something waits for the outcome.
    fn persist_and_publish(
        &mut self,
        ctx: Ctx,
        ops: Vec<Op>,
        finished: Vec<u64>,
        pubs: Vec<(u64, u64)>,
    ) -> Result<()> {
        if finished.is_empty() && pubs.is_empty() {
            if ops.is_empty() {
                return Ok(());
            }
            return self.enqueue(ctx, ops, Ack::None);
        }
        self.enqueue(ctx, ops, Ack::Persist { finished, pubs })
    }

    // ---- Sessions.

    fn transmit(&mut self, ctx: Ctx, key: ConnKey, msg: Msg) -> Result<()> {
        let Some(conn) = self.up().conns.get_mut(&key) else {
            return Ok(());
        };
        let frame = conn.link.send(msg);
        let rto = conn.link.rto();
        let arm = !conn.rto_armed;
        conn.rto_armed = true;
        ctx.send(key.0, frame)?;
        if arm {
            ctx.start_timer(&rto_timer(key), rto)?;
        }
        Ok(())
    }

    fn dispatch(&mut self, ctx: Ctx) -> Result<()> {
        let now = ctx.now()?.ticks() as i64;
        let assignments = self.up().sched.schedule(now);
        // rc.4: a service replica's start is persisted as `running`, after every assignment has been shipped.
        // rc.5: its `Assign` is held until that record commits.
        let mut ops = Vec::new();
        let mut held = Vec::new();
        for a in assignments {
            let service = self.up().sched.job(a.job).is_some_and(|j| j.service);
            if service {
                if let Some(op) = self.task_op(a.job, a.slot) {
                    ops.push(op);
                }
            }
            ctx.observe(Note::Assigned {
                job: a.job,
                slot: a.slot,
                attempt: a.attempt,
                lease: a.lease,
                worker: a.worker,
            });
            if service && self.held_starts {
                held.push(a);
                continue;
            }
            self.send_assign(ctx, &a, service)?;
        }
        if !held.is_empty() {
            self.enqueue(ctx, ops, Ack::Start { assigns: held })?;
        } else if !ops.is_empty() {
            self.enqueue(ctx, ops, Ack::None)?;
        }
        self.note_services(ctx);
        Ok(())
    }

    fn send_assign(&mut self, ctx: Ctx, a: &Assignment, service: bool) -> Result<()> {
        // rc.6's `mark_sent` (held_dispatches calls this only after the commit, for a current lease); a no-op for a
        // batch task and under every earlier pin, which track nothing.
        self.up().sched.mark_sent(a.lease);
        let Some(&key) = self.up().workers.get(&a.worker) else {
            return Ok(());
        };
        self.transmit(
            ctx,
            key,
            Msg::Assign {
                job: a.job,
                slot: a.slot,
                attempt: a.attempt,
                lease: a.lease,
                service,
            },
        )
    }

    /// rc.5's `held_dispatches`: once the start records' batch has committed (or failed), each held assignment is
    /// sent if its lease is still current; otherwise the dispatch is undone (`Scheduler::unstarted`).
    fn held_dispatches(
        &mut self,
        ctx: Ctx,
        assigns: Vec<Assignment>,
        committed: bool,
    ) -> Result<()> {
        let now = ctx.now()?.ticks() as i64;
        let mut ops = Vec::new();
        let mut done = Vec::new();
        let mut released = false;
        for a in assigns {
            if committed && self.up().sched.running(a.worker, a.lease) {
                ctx.observe(Note::AssignSent {
                    job: a.job,
                    slot: a.slot,
                    lease: a.lease,
                    worker: a.worker,
                });
                self.send_assign(ctx, &a, true)?;
                continue;
            }
            let outcome = self
                .up()
                .sched
                .unstarted(a.worker, a.job, a.slot, a.lease, !committed, now);
            let how = match outcome {
                Unstarted::Released { .. } => Some("released"),
                Unstarted::Retry => Some("retry"),
                Unstarted::Stale => None,
            };
            if let Some(how) = how {
                ctx.observe(Note::Unstarted {
                    job: a.job,
                    slot: a.slot,
                    lease: a.lease,
                    worker: a.worker,
                    how,
                });
            }
            if let Unstarted::Released { .. } = outcome {
                released = true;
                if let Some(op) = self.task_op(a.job, a.slot) {
                    ops.push(op);
                    self.finish_check(a.job, &mut ops, &mut done);
                }
            }
        }
        if released {
            self.persist_and_publish(ctx, ops, done, Vec::new())?;
            self.dispatch(ctx)?;
        }
        self.note_services(ctx);
        Ok(())
    }

    /// 1.3: notes each service whose `restarts` or running replicas changed since it was last noted.
    fn note_services(&mut self, ctx: Ctx) {
        let up = self.up();
        let mut changed = Vec::new();
        for job in up.sched.jobs.values().filter(|j| j.service) {
            let running = job
                .tasks
                .iter()
                .filter(|t| t.status == Status::Running)
                .count();
            let now = (job.restarts(), running);
            if up.noted.get(&job.id) != Some(&now) {
                up.noted.insert(job.id, now);
                changed.push(Note::Restarts {
                    job: job.id,
                    restarts: now.0,
                    running,
                    replicas: job.tasks.len(),
                });
            }
        }
        for note in changed {
            ctx.observe(note);
        }
    }

    /// The end of a worker's session (`serve_worker`'s cleanup): its leases are dead, its tasks lost.
    fn remove_conn(&mut self, ctx: Ctx, key: ConnKey, reason: &'static str) -> Result<()> {
        let Some(conn) = self.up().conns.remove(&key) else {
            return Ok(());
        };
        ctx.cancel_timer(&rto_timer(key))?;
        let worker = conn.worker;
        let up = self.up();
        up.workers.remove(&worker);
        let held: Vec<((u64, usize), u64)> = up
            .sched
            .workers
            .get(&worker)
            .map(|w| w.inflight.iter().map(|(k, l)| (*k, *l)).collect())
            .unwrap_or_default();
        for (_, lease) in &held {
            self.unpin_owner(ctx, &candidate(*lease));
        }
        let (losses, _) = self.up().sched.remove_worker(worker);
        ctx.observe(Note::WorkerRemoved { worker, reason });
        for loss in losses {
            ctx.observe(Note::Lost {
                job: loss.job,
                slot: loss.slot,
                lease: loss.lease,
                worker,
                status: loss.status,
                losses: loss.losses,
            });
        }
        let mut ops = Vec::new();
        let mut done = Vec::new();
        for ((job, slot), _) in held {
            if let Some(op) = self.task_op(job, slot) {
                ops.push(op);
                self.finish_check(job, &mut ops, &mut done);
            }
        }
        self.persist_and_publish(ctx, ops, done, Vec::new())?;
        self.dispatch(ctx)
    }

    fn hello(&mut self, ctx: Ctx, key: ConnKey, seq: u64, ack: u64, msg: &Msg) -> Result<()> {
        let Msg::Hello { slots } = msg else {
            return ctx.send(key.0, Body::Reset { conn: key.1 });
        };
        if seq != 1 {
            return ctx.send(key.0, Body::Reset { conn: key.1 });
        }
        let now = ctx.now()?.ticks() as i64;
        let mut link = Link::new(key.1);
        let received = link.receive(seq, ack, msg);
        ctx.send(key.0, received.ack)?;
        let up = self.up();
        let worker = up.next_worker;
        up.next_worker += 1;
        up.sched.add_worker(worker, *slots);
        up.workers.insert(worker, key);
        up.conns.insert(
            key,
            Conn {
                link,
                worker,
                last_seen: now,
                rto_armed: false,
            },
        );
        ctx.observe(Note::WorkerAdded {
            worker,
            node: key.0,
            conn: key.1,
            slots: *slots,
        });
        self.transmit(ctx, key, Msg::Welcome { worker })?;
        self.dispatch(ctx)
    }

    #[allow(clippy::too_many_arguments)]
    fn task_done(
        &mut self,
        ctx: Ctx,
        worker: u64,
        job: u64,
        slot: usize,
        lease: u64,
        success: bool,
        started: bool,
    ) -> Result<()> {
        // `check_outputs` pins the uploaded outputs `candidate:<lease>`; the data plane takes them only for a lease
        // still in flight on that worker.
        if success && self.up().sched.running(worker, lease) {
            self.pin(ctx, candidate(lease), lease, "upload");
        }
        let now = ctx.now()?.ticks() as i64;
        let counts = started || !self.not_started_no_restart;
        let outcome = self
            .up()
            .sched
            .complete(worker, job, slot, lease, success, counts, now);
        let (status, attempts, losses) =
            match self.up().sched.job(job).and_then(|j| j.tasks.get(slot)) {
                Some(t) => (t.status, t.attempts, t.losses),
                None => (Status::Pending, 0, 0),
            };
        ctx.observe(Note::Completed {
            job,
            slot,
            lease,
            worker,
            outcome,
            success,
            status,
            attempts,
            losses,
        });
        let mut pubs = Vec::new();
        if outcome == Completion::Accepted && success {
            pubs.push((job, lease));
        } else if outcome != Completion::Stale || self.up().sched.lease_holder(lease).is_none() {
            self.unpin_owner(ctx, &candidate(lease));
        }
        if outcome != Completion::Stale {
            let mut ops = Vec::new();
            let mut done = Vec::new();
            if let Some(op) = self.task_op(job, slot) {
                ops.push(op);
                self.finish_check(job, &mut ops, &mut done);
            }
            self.persist_and_publish(ctx, ops, done, pubs)?;
        }
        self.dispatch(ctx)
    }

    fn submit(&mut self, ctx: Ctx, tasks: u32, max_attempts: u32, service: bool) -> Result<()> {
        let up = self.up();
        let job = up.sched.reserve_job();
        let next = up.sched.next_job_id();
        let ops = vec![
            Op::InsertJob {
                id: job,
                tasks: tasks as usize,
                max_attempts,
                service,
            },
            Op::NextJob(next),
        ];
        self.enqueue(
            ctx,
            ops,
            Ack::Submit {
                job,
                tasks,
                max_attempts,
                service,
            },
        )
    }

    fn cancel(&mut self, ctx: Ctx, job: u64) -> Result<()> {
        let Some((aborts, _)) = self.up().sched.cancel(job) else {
            ctx.observe(Note::CancelFailed {
                job,
                reason: "no such job",
            });
            return Ok(());
        };
        ctx.observe(Note::Cancelled { job });
        for abort in aborts {
            if let Some(&key) = self.up().workers.get(&abort.worker) {
                self.transmit(
                    ctx,
                    key,
                    Msg::Abort {
                        job,
                        slot: abort.slot,
                        lease: abort.lease,
                    },
                )?;
            }
        }
        let mut ops = vec![Op::MarkCancelled(job)];
        let mut done = Vec::new();
        self.finish_check(job, &mut ops, &mut done);
        self.enqueue(
            ctx,
            ops,
            Ack::Cancel {
                job,
                finished: done,
            },
        )
    }

    fn housekeeping(&mut self, ctx: Ctx, now: i64) -> Result<()> {
        let silent: Vec<ConnKey> = self
            .up()
            .conns
            .iter()
            .filter(|(_, c)| now - c.last_seen > EVICTION)
            .map(|(k, _)| *k)
            .collect();
        for key in silent {
            ctx.send(key.0, Body::Reset { conn: key.1 })?;
            self.remove_conn(ctx, key, "evicted")?;
        }
        // 1.3: service replicas whose restart backoff has passed.
        if self.up().sched.next_restart_due().is_some_and(|t| t <= now) {
            self.dispatch(ctx)?;
        }
        ctx.start_timer(HOUSEKEEP, HOUSEKEEPING)
    }

    fn ping(&mut self, ctx: Ctx) -> Result<()> {
        let keys: Vec<ConnKey> = self.up().conns.keys().copied().collect();
        for key in keys {
            self.transmit(ctx, key, Msg::Heartbeat { running: 0 })?;
        }
        ctx.start_timer(PING, COORDINATOR_PING)
    }

    fn retransmit(&mut self, ctx: Ctx, key: ConnKey) -> Result<()> {
        let Some(conn) = self.up().conns.get_mut(&key) else {
            return Ok(());
        };
        conn.rto_armed = false;
        if !conn.link.has_unacked() {
            return Ok(());
        }
        let frames = conn.link.retransmit();
        let rto = conn.link.rto();
        conn.rto_armed = true;
        for frame in frames {
            ctx.send(key.0, frame)?;
        }
        ctx.start_timer(&rto_timer(key), rto)
    }

    fn acknowledged(&mut self, ctx: Ctx, key: ConnKey, ack: u64) -> Result<()> {
        let Some(conn) = self.up().conns.get_mut(&key) else {
            return Ok(());
        };
        if conn.link.acknowledged(ack) {
            if conn.link.has_unacked() {
                let rto = conn.link.rto();
                conn.rto_armed = true;
                ctx.start_timer(&rto_timer(key), rto)?;
            } else if conn.rto_armed {
                conn.rto_armed = false;
                ctx.cancel_timer(&rto_timer(key))?;
            }
        }
        Ok(())
    }
}

impl NodeBehavior<ComputeMesh> for CoordinatorNode {
    fn on_start(&mut self, ctx: Ctx) -> Result<()> {
        self.touch(ctx)?;
        let kept = self.disk.transactions();
        self.start(ctx, kept, 0)
    }

    /// A new process: memory is gone, and after a power loss so are the disk's unsynced transactions but a drawn
    /// prefix of them.
    fn on_recover(&mut self, ctx: Ctx) -> Result<()> {
        let previous = self.last_callback;
        let now = self.touch(ctx)?;
        self.up = None;
        let power_loss = self.power_losses.iter().any(|&p| previous < p && p <= now);
        let mut lost = 0;
        if power_loss {
            let unsynced = self.disk.unsynced();
            let kept_unsynced = if unsynced > 0 {
                ctx.draw_disk(unsynced as i64 + 1)? as usize
            } else {
                0
            };
            lost = self.disk.power_loss(kept_unsynced);
        }
        let kept = self.disk.transactions();
        self.start(ctx, kept, lost)
    }

    fn on_message(&mut self, ctx: Ctx, message: &Message<Body>) -> Result<()> {
        let now = self.touch(ctx)?;
        let node = message.source();
        match message.body() {
            Body::Frame {
                conn,
                seq,
                ack,
                msg,
            } => {
                let key = (node, *conn);
                let Some(c) = self.up().conns.get_mut(&key) else {
                    return self.hello(ctx, key, *seq, *ack, msg);
                };
                let received = c.link.receive(*seq, *ack, msg);
                let empty = !c.link.has_unacked();
                let worker = c.worker;
                if received.message.is_some() {
                    c.last_seen = now;
                }
                let disarm = empty && c.rto_armed;
                if disarm {
                    c.rto_armed = false;
                }
                ctx.send(node, received.ack)?;
                if disarm {
                    ctx.cancel_timer(&rto_timer(key))?;
                }
                match received.message {
                    Some(Msg::TaskDone {
                        job,
                        slot,
                        lease,
                        success,
                        started,
                        ..
                    }) => self.task_done(ctx, worker, job, slot, lease, success, started),
                    _ => Ok(()),
                }
            }
            Body::Ack { conn, ack } => self.acknowledged(ctx, (node, *conn), *ack),
            Body::Reset { conn } => self.remove_conn(ctx, (node, *conn), "reset"),
            _ => Ok(()),
        }
    }

    fn on_timer(&mut self, ctx: Ctx, timer: &str) -> Result<()> {
        let now = self.touch(ctx)?;
        match timer {
            COMMIT => self.commit(ctx),
            HOUSEKEEP => self.housekeeping(ctx, now),
            PING => self.ping(ctx),
            other => match parse_rto_timer(other) {
                Some(key) => self.retransmit(ctx, key),
                None => Ok(()),
            },
        }
    }

    fn on_input(&mut self, ctx: Ctx, input: &Body) -> Result<()> {
        self.touch(ctx)?;
        match input {
            Body::Submit {
                tasks,
                max_attempts,
                service,
            } => self.submit(ctx, *tasks, *max_attempts, *service),
            Body::Cancel { job } => self.cancel(ctx, *job),
            Body::Eof { peer } => {
                let keys: Vec<ConnKey> = self
                    .up()
                    .conns
                    .keys()
                    .filter(|k| k.0 == *peer)
                    .copied()
                    .collect();
                for key in keys {
                    self.remove_conn(ctx, key, "eof")?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}
