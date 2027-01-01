//! The ComputeMesh coordinator (`src/coordinator.rs`, `src/persist.rs`, `src/hub.rs`) as the model runs it
//! (ADR-0047): the ported scheduler; a persister that group-commits queued batches, retries a failed group batch
//! by batch, and acknowledges after the outcome; the disk; the artifact hub's pins; and the start sequence of
//! `bump_epoch`, `restore`, and pin reconciliation. Every decision the checker needs is recorded as a [`Note`].
//!
//! The candidates of 1.3.0 differ here only in how a service replica is dispatched: whether its start is stored
//! (rc.4), whether its `Assign` waits for that record (rc.5, CM13-04), and what the scheduler counts (rc.4 to rc.7).
//! Each is a rule of the version (ADR-0063). 1.7.0's persister is in `persister` (ADR-0078).

use super::connection::Link;
use super::disk::{Disk, Op};
use super::persister::Writer;
use super::scheduler::{Assignment, Scheduler, Unstarted};
use super::{
    Body, Completion, ComputeMesh, Config, Msg, Note, Reading, ReplicaState, Rules, RunEnd,
    Service, Status, BUSY_TIMEOUT, COORDINATOR_PING, EVICTION, HOUSEKEEPING, LEASE_EPOCH_SHIFT,
    MAX_GROUP,
};
use crate::core::NodeId;
use crate::error::Result;
use crate::network::{Message, NodeBehavior, NodeContext};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

const COMMIT: &str = "commit";
const HOUSEKEEP: &str = "housekeeping";
const PING: &str = "ping";
/// 1.7.0's persister goes on: an attempt waited for the held disk, or unsaved changes are tried again.
pub(super) const RETRY: &str = "retry";

pub(super) type Ctx<'a, 'b> = &'a mut NodeContext<'b, ComputeMesh>;
type ConnKey = (NodeId, u32);

/// What runs once a batch's commit has an outcome.
pub(super) enum Ack {
    None,
    Submit {
        job: u64,
        tasks: u32,
        max_attempts: u32,
        service: Option<Service>,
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

impl Ack {
    /// 1.7.0's `Batch::keep`: the change already happened in memory, so a failed commit is tried again. Otherwise the
    /// sender is told, and nothing is tried again.
    pub(super) fn kept(&self) -> bool {
        matches!(self, Ack::None | Ack::Persist { .. })
    }
}

pub(super) struct Batch {
    pub(super) ops: Vec<Op>,
    pub(super) bad: bool,
    pub(super) ack: Ack,
}

/// A group the persister has taken and cannot write, because the disk is held (ADR-0065).
struct Blocked {
    group: Vec<Batch>,
    /// The group failed as one transaction, so each batch is now tried on its own.
    alone: bool,
    /// When the attempt that waits now began.
    since: i64,
}

struct Conn {
    link: Link,
    worker: u64,
    last_seen: i64,
    rto_armed: bool,
}

/// What a process holds in memory; lost at every crash.
pub(super) struct Up {
    sched: Scheduler,
    /// `FinishMarks`: sent, and durable once their batch committed.
    sent_marks: BTreeSet<u64>,
    durable: BTreeSet<u64>,
    conns: BTreeMap<ConnKey, Conn>,
    workers: BTreeMap<u64, ConnKey>,
    next_worker: u64,
    pub(super) queue: Vec<Batch>,
    pub(super) writer: Writer,
    /// Whether the persister will run again by itself: a commit is due, or it waits for a held disk.
    commit_armed: bool,
    blocked: Option<Blocked>,
    /// The last `ServiceView` or `Restarts` noted for each service job.
    views: BTreeMap<u64, Note>,
}

pub struct CoordinatorNode {
    pub(super) config: Rc<Config>,
    /// Ticks of the coordinator's power losses, from the fault schedule.
    power_losses: Rc<Vec<i64>>,
    /// Ticks `[hold, release)` when the disk is held, from the fault schedule.
    pub(super) holds: Rc<Vec<(i64, i64)>>,
    disk: Disk,
    /// `index.db` (synchronous FULL): owner → leases whose outputs it pins.
    hub: BTreeMap<String, BTreeSet<u64>>,
    last_callback: i64,
    up: Option<Up>,
    rules: Rules,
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
        holds: Rc<Vec<(i64, i64)>>,
        rules: Rules,
    ) -> CoordinatorNode {
        let disk = Disk::new(config.full_sync, config.checkpoint);
        CoordinatorNode {
            config,
            power_losses,
            holds,
            disk,
            hub: BTreeMap::new(),
            last_callback: 0,
            up: None,
            rules,
        }
    }

    pub(super) fn up(&mut self) -> &mut Up {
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
        if self.rules.epoch_synced {
            self.disk.sync();
        }
        let max_id = image.jobs.keys().max().copied().unwrap_or(0);
        let next_job = image.next_job.unwrap_or(1).max(max_id + 1);
        let mut sched =
            Scheduler::with_seeds(next_job, (epoch << LEASE_EPOCH_SHIFT).max(1)).under(self.rules);
        let mut sent_marks = BTreeSet::new();
        let mut restored = Vec::new();
        for (&id, row) in &image.jobs {
            if sched
                .restore_job(
                    id,
                    row.tasks,
                    row.max_attempts,
                    row.cancelled,
                    &row.restored(&self.rules),
                    row.service,
                )
                .is_err()
            {
                continue;
            }
            let job = sched.job(id).expect("just restored");
            // 1.7.0: a mark without all of its results does not count; the tasks run again and the job gets a new one.
            let finished = row.finished && (!self.rules.lost_cancel_undone || job.is_finished());
            if finished {
                sent_marks.insert(id);
            }
            restored.push(Note::RestoredJob {
                job: id,
                max_attempts: row.max_attempts,
                service: row.service,
                cancelled: row.cancelled,
                finished,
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
            writer: Writer::default(),
            commit_armed: false,
            blocked: None,
            views: BTreeMap::new(),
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
        // A round that waits for the disk looks at the queue when it is over.
        if !up.commit_armed && !up.writer.waits() {
            up.commit_armed = true;
            ctx.start_timer(COMMIT, commit)?;
        }
        Ok(())
    }

    /// `persist::run`'s loop body: a commit is due, or a wait for the held disk has ended.
    fn commit(&mut self, ctx: Ctx, now: i64) -> Result<()> {
        if self.rules.saves_retried {
            let up = self.up();
            up.commit_armed = false;
            if up.writer.waits() {
                return Ok(());
            }
            let take = up.queue.len().min(MAX_GROUP);
            let batches = up.queue.drain(..take).collect();
            self.start_round(ctx, now, batches)?;
            return self.save(ctx, now);
        }
        let up = self.up();
        let taken = match up.blocked.take() {
            Some(blocked) => blocked,
            None => {
                let take = up.queue.len().min(MAX_GROUP);
                Blocked {
                    group: up.queue.drain(..take).collect(),
                    alone: false,
                    since: now,
                }
            }
        };
        let Some((group, alone)) = self.lock(ctx, now, taken)? else {
            return Ok(());
        };
        self.up().commit_armed = false;
        if !group.is_empty() {
            self.write(ctx, group, alone)?;
        }
        self.arm_commit(ctx)
    }

    /// What was queued during a commit is committed next.
    pub(super) fn arm_commit(&mut self, ctx: Ctx) -> Result<()> {
        let commit = self.config.commit;
        let up = self.up();
        if !up.queue.is_empty() && !up.commit_armed {
            up.commit_armed = true;
            ctx.start_timer(COMMIT, commit)?;
        }
        Ok(())
    }

    /// Takes SQLite's write lock for a group (ADR-0065). While the disk is held, an attempt waits up to
    /// [`BUSY_TIMEOUT`] and then fails: the group as one transaction first, then each batch on its own, one after the
    /// other. Returns what may be written now and whether batch by batch, or nothing while it still waits. Batches
    /// queued meanwhile are in no group yet.
    fn lock(&mut self, ctx: Ctx, now: i64, taken: Blocked) -> Result<Option<(Vec<Batch>, bool)>> {
        let Blocked {
            mut group,
            mut alone,
            mut since,
        } = taken;
        let held = self.holds.iter().find(|(h, r)| (*h..*r).contains(&now));
        let Some(&(_, release)) = held else {
            return Ok(Some((group, alone)));
        };
        if now - since >= BUSY_TIMEOUT {
            since = now;
            if alone {
                let failed = Batch {
                    bad: true,
                    ..group.remove(0)
                };
                self.write(ctx, vec![failed], true)?;
            }
            alone = true;
        }
        if group.is_empty() {
            return Ok(Some((group, alone)));
        }
        ctx.observe(Note::CommitBlocked {
            batches: group.len(),
            alone,
        });
        let up = self.up();
        up.commit_armed = true;
        up.blocked = Some(Blocked {
            group,
            alone,
            since,
        });
        ctx.start_timer(COMMIT, release.min(since + BUSY_TIMEOUT) - now)?;
        Ok(None)
    }

    /// Writes a group and acknowledges its batches: one transaction, or batch by batch when one of them is bad or the
    /// group has already failed as a whole.
    pub(super) fn write(&mut self, ctx: Ctx, group: Vec<Batch>, alone: bool) -> Result<()> {
        let mut outcomes = Vec::with_capacity(group.len());
        let mut transactions = 0;
        if !alone && group.iter().all(|b| !b.bad) {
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
                    .restore_job(job, tasks as usize, max_attempts, false, &[], service)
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
                self.publish(ctx, pubs);
                if ok {
                    self.mark_durable(ctx, &finished);
                }
                Ok(())
            }
        }
    }

    /// `publish_outputs`: the outputs of accepted results, `(job, lease)`, now belong to their job.
    pub(super) fn publish(&mut self, ctx: Ctx, pubs: Vec<(u64, u64)>) {
        for (job, lease) in pubs {
            self.pin(ctx, job_owner(job), lease, "result");
            self.unpin_owner(ctx, &candidate(lease));
        }
    }

    fn mark_durable(&mut self, ctx: Ctx, finished: &[u64]) {
        let image = self.disk.image();
        let rules = self.rules;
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
                .map(|r| r.statuses(&rules))
                .unwrap_or_default();
            ctx.observe(Note::Durable {
                job: id,
                memory,
                disk,
            });
        }
    }

    /// `persist::task_op`: the task's durable row; a running task is stored as pending, except that from rc.4 on a
    /// running service replica is stored as running.
    fn task_op(&mut self, job: u64, slot: usize) -> Option<Op> {
        let start_recorded = self.rules.start_recorded;
        let j = self.up().sched.job(job)?;
        let recorded = start_recorded && j.service.is_some();
        let t = j.tasks.get(slot)?.clone();
        let status = if t.status == Status::Running && !recorded {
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

    /// 1.7.0's `persist::unstarted_task_op`, for a dispatch that ended without its process ever starting: if the job was
    /// cancelled meanwhile, the task is stored as pending. With the cancel stored, it restores as cancelled anyway.
    fn unstarted_task_op(&mut self, job: u64, slot: usize) -> Option<Op> {
        let mut op = self.task_op(job, slot)?;
        if let Op::Task { status, .. } = &mut op {
            if self.rules.unstarted_stored_pending && *status == Status::Cancelled {
                *status = Status::Pending;
            }
        }
        Some(op)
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

    /// What a client would see of each service whose view changed since the last note: a `ServiceView` under
    /// [`Reading::Endpoints`], a `Restarts` under [`Reading::Restarts`]. Jobs without a service note nothing.
    fn note_services(&mut self, ctx: Ctx) {
        let up = self.up();
        let ids: Vec<u64> = up.sched.jobs.keys().copied().collect();
        for id in ids {
            let (Some(view), Some(job)) = (up.sched.view(id), up.sched.job(id)) else {
                continue;
            };
            let note = match job.service.map(|s| s.reading) {
                None => continue,
                Some(Reading::Endpoints) => Note::ServiceView {
                    job: id,
                    replicas: view.replicas,
                    ready: view.ready,
                    restarts: view.restarts,
                    endpoints: view.endpoints,
                },
                Some(Reading::Restarts) => Note::Restarts {
                    job: id,
                    restarts: view.restarts,
                    running: job.count(Status::Running),
                    replicas: job.tasks.len(),
                },
            };
            if up.views.get(&id) != Some(&note) {
                up.views.insert(id, note.clone());
                ctx.observe(note);
            }
        }
    }

    fn dispatch(&mut self, ctx: Ctx) -> Result<()> {
        let now = ctx.now()?.ticks() as i64;
        let assignments = self.up().sched.schedule(now);
        // rc.4: a service replica's start is persisted as `running`, after every assignment has been shipped.
        // rc.5: its `Assign` is held until that record commits.
        let mut ops = Vec::new();
        let mut held = Vec::new();
        for a in assignments {
            let replica = a.service.is_some();
            if replica && self.rules.start_recorded {
                ops.extend(self.task_op(a.job, a.slot));
            }
            ctx.observe(Note::Assigned {
                job: a.job,
                slot: a.slot,
                attempt: a.attempt,
                lease: a.lease,
                worker: a.worker,
            });
            if replica && self.rules.start_held {
                held.push(a);
                continue;
            }
            self.send_assign(ctx, &a)?;
        }
        if !held.is_empty() {
            self.enqueue(ctx, ops, Ack::Start { assigns: held })?;
        } else if !ops.is_empty() {
            self.enqueue(ctx, ops, Ack::None)?;
        }
        self.note_services(ctx);
        Ok(())
    }

    fn send_assign(&mut self, ctx: Ctx, a: &Assignment) -> Result<()> {
        // rc.6's `mark_sent` (`held_dispatches` calls this only after the commit, for a current lease); no effect on a
        // batch task, or under rules that count an unsent dispatch.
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
                service: a.service,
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
            if committed && self.up().sched.may_start(a.worker, a.lease) {
                ctx.observe(Note::AssignSent {
                    job: a.job,
                    slot: a.slot,
                    lease: a.lease,
                    worker: a.worker,
                });
                self.send_assign(ctx, &a)?;
                continue;
            }
            let outcome = self
                .up()
                .sched
                .unstarted(a.worker, a.job, a.slot, a.lease, !committed, now);
            let how = match outcome {
                Unstarted::Released { .. } => "released",
                Unstarted::Retry => "retry",
                Unstarted::Stale => continue,
            };
            ctx.observe(Note::Unstarted {
                job: a.job,
                slot: a.slot,
                lease: a.lease,
                worker: a.worker,
                how,
            });
            if let Unstarted::Released { .. } = outcome {
                released = true;
                if let Some(op) = self.unstarted_task_op(a.job, a.slot) {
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
        let unsent: Vec<bool> = held.iter().map(|(_, l)| up.sched.unsent(*l)).collect();
        for (_, lease) in &held {
            self.unpin_owner(ctx, &candidate(*lease));
        }
        let now = ctx.now()?.ticks() as i64;
        let (losses, _) = self.up().sched.remove_worker(worker, now);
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
        for (((job, slot), _), unsent) in held.into_iter().zip(unsent) {
            let op = if unsent {
                self.unstarted_task_op(job, slot)
            } else {
                self.task_op(job, slot)
            };
            if let Some(op) = op {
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
        end: RunEnd,
    ) -> Result<()> {
        let success = end.success;
        let now = ctx.now()?.ticks() as i64;
        let service = self
            .up()
            .sched
            .job(job)
            .is_some_and(|j| j.service.is_some());
        // `check_outputs` pins the uploaded outputs `candidate:<lease>`; the data plane takes them only for a lease
        // still in flight on that worker. A replica has no outputs.
        if success && !service && self.up().sched.running(worker, lease) {
            self.pin(ctx, candidate(lease), lease, "upload");
        }
        let outcome = self.up().sched.complete(worker, job, slot, lease, end, now);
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
        // A replica publishes nothing and was never pinned.
        if !service {
            if outcome == Completion::Accepted && success {
                pubs.push((job, lease));
            } else if outcome != Completion::Stale || self.up().sched.lease_holder(lease).is_none()
            {
                self.unpin_owner(ctx, &candidate(lease));
            }
        }
        if outcome != Completion::Stale {
            let mut ops = Vec::new();
            let mut done = Vec::new();
            let op = if end.started {
                self.task_op(job, slot)
            } else {
                self.unstarted_task_op(job, slot)
            };
            if let Some(op) = op {
                ops.push(op);
                self.finish_check(job, &mut ops, &mut done);
            }
            self.persist_and_publish(ctx, ops, done, pubs)?;
        }
        self.dispatch(ctx)
    }

    fn submit(
        &mut self,
        ctx: Ctx,
        tasks: u32,
        max_attempts: u32,
        service: Option<Service>,
    ) -> Result<()> {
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

    /// `Msg::ReplicaStatus`: applied only through the scheduler's lease fence.
    fn replica_status(
        &mut self,
        ctx: Ctx,
        worker: u64,
        job: u64,
        slot: usize,
        lease: u64,
        state: ReplicaState,
    ) -> Result<()> {
        let (accepted, _) = self
            .up()
            .sched
            .set_replica_status(worker, job, slot, lease, state);
        ctx.observe(Note::ReplicaReported {
            job,
            slot,
            lease,
            worker,
            state,
            accepted,
        });
        self.note_services(ctx);
        Ok(())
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
        // The endpoints go at once. Under `Reading::Restarts` a cancel is noted with the next dispatch: `restarts` has not
        // changed, and the recorded runs of that reading note nothing here.
        if self.rules.services == Some(Reading::Endpoints) {
            self.note_services(ctx);
        }
        let mut ops = vec![Op::MarkCancelled(job)];
        let mut done = Vec::new();
        // 1.7.0's `FinishMarks::check_cancel`: a mark sent with an earlier cancel that failed is gone, so it is sent again.
        if self.rules.saves_retried && !self.up().durable.contains(&job) {
            self.up().sent_marks.remove(&job);
        }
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
        // Services: replicas whose restart backoff has passed are placed at housekeeping.
        if self
            .up()
            .sched
            .next_restart_due()
            .is_some_and(|due| due <= now)
            || self.up().sched.retry_overdue(now)
        {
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
                        replica,
                        ..
                    }) => {
                        let end = RunEnd {
                            success,
                            started,
                            ran: replica.map_or(0, |r| r.ran),
                        };
                        self.task_done(ctx, worker, job, slot, lease, end)
                    }
                    Some(Msg::ReplicaStatus {
                        job,
                        slot,
                        lease,
                        state,
                    }) => self.replica_status(ctx, worker, job, slot, lease, state),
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
            COMMIT => self.commit(ctx, now),
            RETRY => self.retry_due(ctx, now),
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
