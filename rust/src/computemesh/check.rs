//! The ComputeMesh model's checks (ADR-0047): the protocol note's eleven invariants and four hypotheses, checked
//! from the trace alone. The checker rebuilds holders, leases, pins, and records from the nodes' notes and the fault
//! list; it never reads the model's internal state, so it does not share the model's bugs. It also measures
//! reruns, overlapping runs, and results lost to restarts, which are recorded and never pass or fail.

use super::{Completion, ComputeMesh, Note, Status, MAX_LOSSES};
use crate::core::NodeId;
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::{Check, Classified};
use std::collections::{BTreeMap, BTreeSet};

/// How a node went down, from the fault list: a process crash leaves its tasks running; a power loss kills them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Down {
    Crash,
    PowerLoss,
}

struct Spec {
    id: &'static str,
    kind: &'static str,
    title: &'static str,
    observed_from: &'static [&'static str],
}

const SPECS: [Spec; 15] = [
    Spec { id: "i1-one-holder", kind: "invariant", title: "One holder per running task", observed_from: &["Assigned"] },
    Spec { id: "i2-capacity", kind: "invariant", title: "In-flight leases per worker never exceed its slots", observed_from: &["Assigned"] },
    Spec { id: "i3-fenced-results", kind: "invariant", title: "A result changes state only under the sender's live session and its exact lease", observed_from: &["Completed"] },
    Spec { id: "i4-unique-leases", kind: "invariant", title: "No lease value is issued twice, across restarts", observed_from: &["Assigned"] },
    Spec { id: "i5-one-outcome", kind: "invariant", title: "At most one accepted terminal outcome per assignment", observed_from: &["Completed", "Lost"] },
    Spec { id: "i6-bounded-counters", kind: "invariant", title: "attempts <= max(max_attempts, 1) and losses <= 5", observed_from: &["Completed", "Lost"] },
    Spec { id: "i7-no-requeue-after-cancel", kind: "invariant", title: "A cancelled job is never assigned again", observed_from: &["Cancelled"] },
    Spec { id: "i8-acks-follow-commits", kind: "invariant", title: "Submitted and the cancel Ok imply their commits", observed_from: &["Submitted", "CancelOk"] },
    Spec { id: "i9-durable-outcomes-survive", kind: "invariant", title: "After a restart, with no committed transaction lost and no batch failed, a job that was durable keeps its outcomes", observed_from: &["Durable", "Committed", "Epoch", "RestoredJob"] },
    Spec { id: "i10-fenced-publication", kind: "invariant", title: "job: pins name only accepted successful leases; no candidate: pin survives reconciliation", observed_from: &["Pinned", "Reconciled"] },
    Spec { id: "i11-no-late-candidates", kind: "invariant", title: "An ended lease adds no new candidate pins", observed_from: &["Pinned"] },
    Spec { id: "h1-durable-on-disk", kind: "hypothesis", title: "A job flagged durable has its statuses on disk", observed_from: &["Durable"] },
    Spec { id: "h2-published-matches-record", kind: "hypothesis", title: "Each published output is its task's recorded result, one per task", observed_from: &["Pinned"] },
    Spec { id: "h3-acknowledged-survives-restart", kind: "hypothesis", title: "What was acknowledged or flagged durable survives every restart, power losses included; epochs and job ids are not reused", observed_from: &["Epoch", "RestoredJob"] },
    Spec { id: "h4-no-orphans", kind: "hypothesis", title: "No task process outlives its worker", observed_from: &["Crashed"] },
];

/// The checks and the measurements of one run.
pub struct Checked {
    pub checks: Vec<Check>,
    pub measurements: Json,
}

#[derive(Default)]
struct Tally {
    observations: [u64; 15],
    violations: [Vec<Classified>; 15],
}

impl Tally {
    fn index(id: &str) -> usize {
        SPECS
            .iter()
            .position(|s| s.id == id)
            .expect("a known check")
    }

    fn saw(&mut self, id: &str) {
        self.observations[Self::index(id)] += 1;
    }

    fn fail(&mut self, id: &'static str, tick: i64, node: NodeId, message: String) {
        let index = Self::index(id);
        self.violations[index].push(Classified {
            tick: Some(tick),
            node: Some(node.to_string()),
            rule: id,
            family: id,
            message: format!("t={tick} {node}: {message}"),
        });
    }
}

struct Run {
    task: (u64, usize),
    lease: u64,
    start: i64,
    end: Option<i64>,
}

/// What one incarnation of the coordinator knows; a restart starts it over.
#[derive(Default)]
struct Incarnation {
    holders: BTreeMap<(u64, usize), u64>,
    live: BTreeMap<u64, ((u64, usize), u64)>,
    inflight: BTreeMap<u64, BTreeSet<u64>>,
    slots: BTreeMap<u64, u32>,
    registered: BTreeSet<u64>,
    terminal: BTreeSet<u64>,
    cancelled: BTreeSet<u64>,
    committed_jobs: BTreeSet<u64>,
    committed_cancels: BTreeSet<u64>,
    restored: BTreeMap<u64, (bool, Vec<Status>)>,
    reconcile_successes: BTreeSet<(u64, u64)>,
}

/// Which documented contract a service's `restarts` is judged by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartContract {
    /// rc.4's documentation: every exit, lost worker and coordinator restart while a replica ran, exactly
    /// (`s3-restart-accounting`).
    Exact,
    /// rc.5's documentation, the owner's bound (ADR-0054 §3, ADR-0055): `starts − 1 ≤ restarts ≤ starts − 1 + k`
    /// per replica, `k` the dispatches whose start record committed but whose process never started
    /// (`s3b-restart-bound`).
    Bound,
    /// rc.9's documentation (`failure-semantics.md`, "The bound"; ADR-0062): a restart counts when it becomes due, so
    /// per replica `starts − 1 ≤ restarts ≤ starts − 1 + k` while its latest start runs, or if the service was stopped
    /// while it ran, and `≤ starts + k` while a restart is due but not started, or if the service was stopped in that
    /// gap. A service's value is the sum over its replicas (`s3c-restart-bound`).
    DueBound,
}

/// What the trace says of one service replica, for [`RestartContract::DueBound`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Replica {
    /// The starts its workers recorded.
    pub starts: u64,
    /// Whether a restart became due after its latest start: that run's exit was accepted, its worker was lost, or a
    /// coordinator restart found it running. A stop (cancel) is none of these.
    pub due: bool,
    /// Its dispatches lost between the commit and the spawn.
    pub k: u64,
}

impl Replica {
    /// The `restarts` rc.9 documents for this replica, as an inclusive range.
    pub fn bound(&self) -> (u64, u64) {
        let least = self.starts.saturating_sub(1);
        let most = if self.due { self.starts } else { least };
        (least, most + self.k)
    }
}

/// Checks one run's trace; `downs` says how each crash in the trace happened, `end` is the run's last tick, and
/// `contract` names the documented `restarts` contract, given when the scenario starts a service (its check is
/// then part of every run, including one whose service was never submitted).
pub fn check(
    trace: &[TraceEvent<ComputeMesh>],
    downs: &BTreeMap<(i64, NodeId), Down>,
    end: i64,
    contract: Option<RestartContract>,
    failing_until: i64,
) -> Checked {
    let mut tally = Tally::default();
    let mut inc = Incarnation::default();
    let mut incarnation = 0usize;
    let mut max_epoch = 0u64;
    let mut all_leases: BTreeSet<u64> = BTreeSet::new();
    let mut lease_task: BTreeMap<u64, (u64, usize)> = BTreeMap::new();
    let mut max_attempts: BTreeMap<u64, u32> = BTreeMap::new();
    let mut accepted_successes: BTreeSet<(u64, u64)> = BTreeSet::new();
    let mut hub: BTreeMap<String, BTreeSet<u64>> = BTreeMap::new();
    let mut durable: BTreeMap<u64, Vec<Status>> = BTreeMap::new();
    let mut acked_jobs: BTreeSet<u64> = BTreeSet::new();
    let mut acked_cancels: BTreeSet<u64> = BTreeSet::new();
    let mut record: BTreeMap<(u64, usize), Option<u64>> = BTreeMap::new();
    let mut runs: Vec<Run> = Vec::new();
    let mut open: BTreeMap<NodeId, Vec<usize>> = BTreeMap::new();
    let mut accepted_in: BTreeMap<(u64, usize), usize> = BTreeMap::new();
    let (mut restarts, mut lost_results, mut orphans) = (0u64, 0u64, 0u64);
    // Committed transactions the current start's power loss took from the disk.
    let mut disk_lost = 0usize;
    // Batches whose commit failed so far; a later finish mark can then be flagged durable over a missing result,
    // which ComputeMesh documents ("unless its own batch failed, which is logged").
    let mut failed_batches = 0usize;
    let coordinator = super::COORDINATOR;
    // 1.3 services (ADR-0054 F2): which jobs are services, each replica's starts as the workers recorded them, and
    // the coordinator's last view of each service's `restarts` while it is up.
    let mut services: BTreeSet<u64> = BTreeSet::new();
    let mut starts: BTreeMap<u64, BTreeMap<usize, u64>> = BTreeMap::new();
    let mut views: BTreeMap<u64, (i64, u32, usize, usize)> = BTreeMap::new();
    // rc.5: the leases whose `Assign` was sent after their start record committed, and the leases a worker started.
    let mut sent: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    let mut started: BTreeSet<u64> = BTreeSet::new();
    // ADR-0057: the leases whose worker reported that the process never started. Such a dispatch reached a running
    // worker and was answered, so it is not one of the bound's k (lost between commit and spawn). And, before
    // `failing_until`, the tries that failed so, the replica starts, and the highest `restarts` seen.
    let mut not_started: BTreeSet<u64> = BTreeSet::new();
    let (mut failed_tries, mut starts_failing, mut restarts_failing) = (0u64, 0u64, 0u64);
    // rc.9: each replica's `due` state ([`Replica`]), and the leases sent and then lost, with their replica; those no
    // worker started or answered are the bound's k.
    let mut due: BTreeSet<(u64, usize)> = BTreeSet::new();
    let mut in_flight: BTreeMap<u64, (u64, usize)> = BTreeMap::new();
    let mut lost_dispatches: BTreeMap<u64, (u64, usize)> = BTreeMap::new();
    let mut coordinator_up = true;

    for event in trace {
        match event {
            TraceEvent::Crashed(_, node) if *node == coordinator => {
                coordinator_up = false;
                views.clear();
            }
            TraceEvent::Crashed(time, node) if *node != coordinator => {
                let t = time.ticks() as i64;
                let down = downs.get(&(t, *node)).copied().unwrap_or(Down::Crash);
                if down == Down::Crash {
                    tally.saw("h4-no-orphans");
                }
                for index in open.remove(node).unwrap_or_default() {
                    let run = &mut runs[index];
                    match down {
                        Down::PowerLoss => run.end = Some(t),
                        Down::Crash => {
                            // `until` was kept in `end` while the run was open.
                            let until = run.end.unwrap_or(t);
                            if until > t {
                                orphans += 1;
                                tally.fail(
                                    "h4-no-orphans",
                                    t,
                                    *node,
                                    format!(
                                        "task {}/{} keeps running as an orphan until t={until} after its worker's process crashed",
                                        run.task.0, run.task.1
                                    ),
                                );
                            }
                            run.end = Some(until.max(t));
                        }
                    }
                }
            }
            TraceEvent::Observed(time, node, note) => {
                let t = time.ticks() as i64;
                let node = *node;
                match note {
                    Note::Restarts {
                        job,
                        restarts,
                        running,
                        replicas,
                    } => {
                        if t < failing_until {
                            restarts_failing = restarts_failing.max(*restarts as u64);
                        }
                        views.insert(*job, (t, *restarts, *running, *replicas));
                    }
                    Note::AssignSent {
                        job, slot, lease, ..
                    } => {
                        sent.entry(*job).or_default().insert(*lease);
                        in_flight.insert(*lease, (*job, *slot));
                    }
                    Note::Unstarted {
                        job,
                        slot,
                        lease,
                        worker,
                        ..
                    } => {
                        // rc.5: the dispatch is undone before its `Assign` left; it frees its slot like an outcome.
                        tally.saw("i5-one-outcome");
                        if !inc.terminal.insert(*lease) {
                            tally.fail(
                                "i5-one-outcome",
                                t,
                                node,
                                format!("lease {lease} has a second terminal outcome"),
                            );
                        }
                        release(&mut inc, (*job, *slot), *lease, *worker);
                    }
                    Note::Epoch { epoch, lost, .. } => {
                        coordinator_up = true;
                        disk_lost = *lost;
                        if incarnation > 0 {
                            tally.saw("h3-acknowledged-survives-restart");
                        }
                        if incarnation > 0 && *epoch <= max_epoch {
                            tally.fail(
                                "h3-acknowledged-survives-restart",
                                t,
                                node,
                                format!("epoch {epoch} is not above the epoch {max_epoch} an earlier start used"),
                            );
                        }
                        max_epoch = max_epoch.max(*epoch);
                        if incarnation > 0 {
                            restarts += 1;
                        }
                        incarnation += 1;
                        inc = Incarnation::default();
                        record.clear();
                        lost_dispatches.append(&mut in_flight);
                    }
                    Note::RestoredJob {
                        job,
                        max_attempts: m,
                        service,
                        cancelled,
                        statuses,
                        lasts,
                        ..
                    } => {
                        if *service {
                            services.insert(*job);
                            if !*cancelled {
                                due.extend((0..statuses.len()).map(|slot| (*job, slot)));
                            }
                        }
                        max_attempts.insert(*job, *m);
                        inc.restored.insert(*job, (*cancelled, statuses.clone()));
                        for (slot, last) in lasts.iter().enumerate() {
                            record.insert((*job, slot), last.map(|(lease, _)| lease));
                            if let Some((lease, true)) = last {
                                inc.reconcile_successes.insert((*job, *lease));
                            }
                        }
                    }
                    Note::Reconciled { .. } => {
                        if incarnation > 1 {
                            tally.saw("i10-fenced-publication");
                        }
                        let left: Vec<String> = hub
                            .iter()
                            .filter(|(o, l)| o.starts_with("candidate:") && !l.is_empty())
                            .map(|(o, _)| o.clone())
                            .collect();
                        for owner in left {
                            tally.fail(
                                "i10-fenced-publication",
                                t,
                                node,
                                format!("{owner} is still pinned after reconciliation"),
                            );
                        }
                        if incarnation > 1 {
                            // ComputeMesh promises durability across a process crash; with synchronous=NORMAL a power
                            // loss may take committed transactions, and what it takes is H3's to report.
                            let (id, cause) = if disk_lost > 0 {
                                (
                                    "h3-acknowledged-survives-restart",
                                    format!(
                                        " (a power loss took {disk_lost} committed transactions)"
                                    ),
                                )
                            } else if failed_batches > 0 {
                                (
                                    "h3-acknowledged-survives-restart",
                                    format!(" ({failed_batches} batches failed to commit before)"),
                                )
                            } else {
                                ("i9-durable-outcomes-survive", String::new())
                            };
                            for (job, statuses) in std::mem::take(&mut durable) {
                                tally.saw(id);
                                match inc.restored.get(&job) {
                                    None => tally.fail(
                                        id,
                                        t,
                                        node,
                                        format!(
                                            "durable job {job} is missing after the restart{cause}"
                                        ),
                                    ),
                                    Some((_, restored)) if *restored != statuses => tally.fail(
                                        id,
                                        t,
                                        node,
                                        format!(
                                            "durable job {job} was {} and is restored as {}{cause}",
                                            super::letters(&statuses),
                                            super::letters(restored)
                                        ),
                                    ),
                                    Some(_) => {
                                        durable.insert(job, statuses);
                                    }
                                }
                            }
                            for job in std::mem::take(&mut acked_jobs) {
                                tally.saw("h3-acknowledged-survives-restart");
                                if inc.restored.contains_key(&job) {
                                    acked_jobs.insert(job);
                                } else {
                                    tally.fail(
                                        "h3-acknowledged-survives-restart",
                                        t,
                                        node,
                                        format!("job {job} was acknowledged as submitted and is missing after the restart{cause}"),
                                    );
                                }
                            }
                            for job in std::mem::take(&mut acked_cancels) {
                                tally.saw("h3-acknowledged-survives-restart");
                                if inc.restored.get(&job).is_some_and(|(c, _)| *c) {
                                    acked_cancels.insert(job);
                                } else {
                                    tally.fail(
                                        "h3-acknowledged-survives-restart",
                                        t,
                                        node,
                                        format!("job {job}'s cancel was acknowledged and is not restored{cause}"),
                                    );
                                }
                            }
                        }
                    }
                    Note::WorkerAdded { worker, slots, .. } => {
                        inc.registered.insert(*worker);
                        inc.slots.insert(*worker, *slots);
                    }
                    Note::WorkerRemoved { worker, .. } => {
                        inc.registered.remove(worker);
                    }
                    Note::Assigned {
                        job,
                        slot,
                        lease,
                        worker,
                        ..
                    } => {
                        for id in ["i1-one-holder", "i2-capacity", "i4-unique-leases"] {
                            tally.saw(id);
                        }
                        let task = (*job, *slot);
                        if let Some(holder) = inc.holders.get(&task) {
                            tally.fail("i1-one-holder", t, node, format!("task {job}/{slot} is assigned lease {lease} while lease {holder} holds it"));
                        }
                        inc.holders.insert(task, *lease);
                        if !inc.registered.contains(worker) {
                            tally.fail("i2-capacity", t, node, format!("lease {lease} is assigned to worker {worker}, which is not registered"));
                        }
                        let held = inc.inflight.entry(*worker).or_default();
                        held.insert(*lease);
                        let slots = inc.slots.get(worker).copied().unwrap_or(0);
                        if held.len() as u32 > slots {
                            tally.fail(
                                "i2-capacity",
                                t,
                                node,
                                format!(
                                    "worker {worker} holds {} leases with {slots} slots",
                                    held.len()
                                ),
                            );
                        }
                        if !all_leases.insert(*lease) {
                            tally.fail(
                                "i4-unique-leases",
                                t,
                                node,
                                format!(
                                    "lease {lease} is issued a second time (task {job}/{slot})"
                                ),
                            );
                        }
                        inc.live.insert(*lease, (task, *worker));
                        lease_task.insert(*lease, task);
                        if inc.cancelled.contains(job) {
                            tally.fail("i7-no-requeue-after-cancel", t, node, format!("cancelled job {job} is assigned again (task {slot}, lease {lease})"));
                        }
                        if let Some(earlier) = accepted_in.get(&task) {
                            if *earlier < incarnation {
                                lost_results += 1;
                                accepted_in.remove(&task);
                            }
                        }
                    }
                    Note::Completed {
                        job,
                        slot,
                        lease,
                        worker,
                        outcome,
                        success,
                        attempts,
                        losses,
                        status,
                    } => {
                        tally.saw("i6-bounded-counters");
                        // A service's counters are unbounded by design (1.3): its replicas are never given up.
                        if !services.contains(job) {
                            bounded(
                                &mut tally,
                                t,
                                node,
                                *job,
                                *slot,
                                *attempts,
                                *losses,
                                &max_attempts,
                            );
                        }
                        if *outcome == Completion::Stale {
                            continue;
                        }
                        tally.saw("i3-fenced-results");
                        tally.saw("i5-one-outcome");
                        let task = (*job, *slot);
                        let fenced = inc.registered.contains(worker)
                            && inc.inflight.get(worker).is_some_and(|l| l.contains(lease))
                            && inc.live.get(lease) == Some(&(task, *worker));
                        if !fenced {
                            tally.fail("i3-fenced-results", t, node, format!("a {} result of lease {lease} from worker {worker} changed task {job}/{slot}, which that lease and worker did not hold", outcome.word()));
                        }
                        if !inc.terminal.insert(*lease) {
                            tally.fail(
                                "i5-one-outcome",
                                t,
                                node,
                                format!("lease {lease} has a second terminal outcome"),
                            );
                        }
                        release(&mut inc, task, *lease, *worker);
                        in_flight.remove(lease);
                        if *status == Status::Pending {
                            due.insert(task);
                        }
                        record.insert(task, Some(*lease));
                        if *outcome == Completion::Accepted {
                            accepted_in.insert(task, incarnation);
                            if *success && *status == Status::Succeeded {
                                accepted_successes.insert((*job, *lease));
                            }
                        }
                    }
                    Note::Lost {
                        job,
                        slot,
                        lease,
                        worker,
                        losses,
                        status,
                    } => {
                        tally.saw("i5-one-outcome");
                        tally.saw("i6-bounded-counters");
                        if *losses > MAX_LOSSES && !services.contains(job) {
                            tally.fail(
                                "i6-bounded-counters",
                                t,
                                node,
                                format!("task {job}/{slot} has {losses} losses"),
                            );
                        }
                        if inc.terminal.contains(lease) {
                            tally.fail(
                                "i5-one-outcome",
                                t,
                                node,
                                format!("lease {lease} is lost after its outcome"),
                            );
                        }
                        inc.terminal.insert(*lease);
                        release(&mut inc, (*job, *slot), *lease, *worker);
                        // A stopped service's lost replica is not started again, so nothing becomes due.
                        let sent = in_flight.remove(lease);
                        if *status == Status::Pending {
                            due.insert((*job, *slot));
                            lost_dispatches.extend(sent.map(|key| (*lease, key)));
                        }
                    }
                    Note::Cancelled { job } => {
                        tally.saw("i7-no-requeue-after-cancel");
                        inc.cancelled.insert(*job);
                    }
                    Note::Committed {
                        jobs,
                        cancels,
                        lost,
                        ..
                    } => {
                        failed_batches += *lost;
                        inc.committed_jobs.extend(jobs.iter().copied());
                        inc.committed_cancels.extend(cancels.iter().copied());
                    }
                    Note::Submitted {
                        job,
                        max_attempts: m,
                        service,
                        ..
                    } => {
                        if *service {
                            services.insert(*job);
                        }
                        tally.saw("i8-acks-follow-commits");
                        max_attempts.insert(*job, *m);
                        if !inc.committed_jobs.contains(job) {
                            tally.fail(
                                "i8-acks-follow-commits",
                                t,
                                node,
                                format!("job {job} is acknowledged before a commit held it"),
                            );
                        }
                        if !acked_jobs.insert(*job) {
                            tally.fail(
                                "h3-acknowledged-survives-restart",
                                t,
                                node,
                                format!("job id {job} is acknowledged for a second submission"),
                            );
                        }
                    }
                    Note::CancelOk { job } => {
                        tally.saw("i8-acks-follow-commits");
                        if !inc.committed_cancels.contains(job) {
                            tally.fail("i8-acks-follow-commits", t, node, format!("the cancel of job {job} is acknowledged before a commit held it"));
                        }
                        acked_cancels.insert(*job);
                    }
                    Note::Durable { job, memory, disk } => {
                        tally.saw("h1-durable-on-disk");
                        if memory != disk {
                            tally.fail(
                                "h1-durable-on-disk",
                                t,
                                node,
                                format!(
                                    "job {job} is flagged durable as {} while the disk holds {}",
                                    super::letters(memory),
                                    super::letters(disk)
                                ),
                            );
                        }
                        durable.insert(*job, memory.clone());
                    }
                    Note::Pinned { owner, lease, via } => {
                        hub.entry(owner.clone()).or_default().insert(*lease);
                        if let Some(job) = owner
                            .strip_prefix("job:")
                            .and_then(|j| j.parse::<u64>().ok())
                        {
                            tally.saw("i10-fenced-publication");
                            tally.saw("h2-published-matches-record");
                            let ok = match *via {
                                "reconcile" => inc.reconcile_successes.contains(&(job, *lease)),
                                _ => accepted_successes.contains(&(job, *lease)),
                            };
                            if !ok {
                                tally.fail("i10-fenced-publication", t, node, format!("{owner} pins lease {lease}, which is not an accepted success of job {job}"));
                            }
                        } else {
                            tally.saw("i11-no-late-candidates");
                            if !inc.live.contains_key(lease) {
                                tally.fail("i11-no-late-candidates", t, node, format!("{owner} is pinned for lease {lease}, which is not in flight"));
                            }
                        }
                    }
                    Note::Unpinned { owner, lease } => {
                        if let Some(leases) = hub.get_mut(owner) {
                            leases.remove(lease);
                            if leases.is_empty() {
                                hub.remove(owner);
                            }
                        }
                    }
                    Note::TaskStarted {
                        job,
                        slot,
                        lease,
                        until,
                        ..
                    } => {
                        if services.contains(job) {
                            *starts.entry(*job).or_default().entry(*slot).or_default() += 1;
                            started.insert(*lease);
                            // A start the coordinator already gave up on (its `Assign` was on its way) is itself due.
                            if inc.live.contains_key(lease) {
                                due.remove(&(*job, *slot));
                            }
                            if t < failing_until {
                                starts_failing += 1;
                            }
                        }
                        open.entry(node).or_default().push(runs.len());
                        runs.push(Run {
                            task: (*job, *slot),
                            lease: *lease,
                            start: t,
                            end: Some(*until),
                        });
                    }
                    Note::TaskEnded { lease, how, .. } => {
                        if *how == "not-started" {
                            not_started.insert(*lease);
                            if t < failing_until {
                                failed_tries += 1;
                            }
                        }
                        if let Some(indices) = open.get_mut(&node) {
                            if let Some(position) =
                                indices.iter().position(|&i| runs[i].lease == *lease)
                            {
                                let index = indices.remove(position);
                                runs[index].end = Some(t);
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    // H2 at the end of the run: every job pin is its task's recorded result, one per task.
    for (owner, leases) in &hub {
        let Some(job) = owner
            .strip_prefix("job:")
            .and_then(|j| j.parse::<u64>().ok())
        else {
            continue;
        };
        let mut per_task: BTreeMap<usize, Vec<u64>> = BTreeMap::new();
        for lease in leases {
            match lease_task.get(lease) {
                Some(&(j, slot)) if j == job => per_task.entry(slot).or_default().push(*lease),
                _ => tally.fail(
                    "h2-published-matches-record",
                    end,
                    coordinator,
                    format!("{owner} pins lease {lease}, which no assignment of job {job} carried"),
                ),
            }
        }
        for (slot, pinned) in per_task {
            let recorded = record.get(&(job, slot)).copied().flatten();
            if pinned.len() > 1 {
                tally.fail(
                    "h2-published-matches-record",
                    end,
                    coordinator,
                    format!(
                        "{owner} pins {} outputs of task {job}/{slot} (leases {})",
                        pinned.len(),
                        join(&pinned)
                    ),
                );
            }
            for lease in pinned {
                if recorded != Some(lease) {
                    tally.fail(
                        "h2-published-matches-record",
                        end,
                        coordinator,
                        format!(
                            "{owner} pins lease {lease} but task {job}/{slot} records {}",
                            recorded.map_or("no result".to_string(), |l| format!("lease {l}"))
                        ),
                    );
                }
            }
        }
    }

    let mut measurements = measure(&runs, end, restarts, lost_results, orphans);
    let mut checks: Vec<Check> = SPECS
        .iter()
        .enumerate()
        .map(|(i, spec)| Check {
            id: spec.id,
            kind: spec.kind,
            title: spec.title,
            observed_from: spec.observed_from.to_vec(),
            observations: tally.observations[i],
            violations: std::mem::take(&mut tally.violations[i]),
        })
        .collect();
    if let Some(contract) = contract {
        let unstarted: BTreeMap<u64, u64> = sent
            .iter()
            .map(|(job, leases)| {
                let lost = leases
                    .iter()
                    .filter(|l| !started.contains(l) && !not_started.contains(l));
                (*job, lost.count() as u64)
            })
            .collect();
        let mut replicas: BTreeMap<(u64, usize), Replica> = BTreeMap::new();
        for (job, by_slot) in &starts {
            for (slot, n) in by_slot {
                let key = (*job, *slot);
                let replica = replicas.entry(key).or_default();
                replica.starts = *n;
                replica.due = due.contains(&key);
            }
        }
        for (lease, key) in &lost_dispatches {
            if !started.contains(lease) && !not_started.contains(lease) {
                replicas.entry(*key).or_default().k += 1;
            }
        }
        let (check, replica_starts, service_restarts) = restart_accounting(
            &services,
            &starts,
            &views,
            coordinator_up,
            end,
            contract,
            &unstarted,
            &replicas,
        );
        checks.push(check);
        if let Json::Object(fields) = &mut measurements {
            fields.push(("replica_starts".into(), Json::int(replica_starts)));
            fields.push(("service_restarts".into(), Json::int(service_restarts)));
            if contract != RestartContract::Exact {
                let k: u64 = unstarted.values().sum();
                fields.push(("unstarted_dispatches".into(), Json::int(k)));
            }
            if failing_until > 0 {
                // ADR-0057, named as the rc.7 harness names them; only a scenario with the fault reports them.
                fields.push(("not_started_attempts".into(), Json::int(failed_tries)));
                fields.push((
                    "replica_starts_while_failing".into(),
                    Json::int(starts_failing),
                ));
                fields.push((
                    "service_restarts_while_failing".into(),
                    Json::int(restarts_failing),
                ));
            }
        }
    }
    Checked {
        checks,
        measurements,
    }
}

/// `s3-restart-accounting` (ADR-0054 §2), the service contract read from rc.4's own documentation: a service's
/// `restarts` counts "every exit, every lost worker and every coordinator restart while a replica ran", so once every
/// replica runs again it equals the replica starts the workers recorded, less one for each replica that started. It
/// is judged only at a quiescent end: the coordinator up and every replica running. The starts come from the workers'
/// notes, never from the coordinator's counters, so the check does not read what it checks. Returns the check and,
/// over every service, the starts and the last `restarts` seen.
///
/// Under [`RestartContract::Bound`] (rc.5) the check is `s3b-restart-bound`: `starts − slots ≤ restarts ≤ starts −
/// slots + k`, where `k` counts the leases whose `Assign` was sent after their start record committed but that no
/// worker ever started, also read from the trace, never from the coordinator's counters.
///
/// Under [`RestartContract::DueBound`] (rc.9) the check is `s3c-restart-bound`: `restarts` within the sum of its
/// replicas' [`Replica::bound`]s. That contract covers a waiting or stopped replica too, so it is judged whenever the
/// coordinator is up at the end.
#[allow(clippy::too_many_arguments)]
fn restart_accounting(
    services: &BTreeSet<u64>,
    starts: &BTreeMap<u64, BTreeMap<usize, u64>>,
    views: &BTreeMap<u64, (i64, u32, usize, usize)>,
    coordinator_up: bool,
    end: i64,
    contract: RestartContract,
    unstarted: &BTreeMap<u64, u64>,
    by_replica: &BTreeMap<(u64, usize), Replica>,
) -> (Check, u64, u64) {
    let id = match contract {
        RestartContract::Exact => "s3-restart-accounting",
        RestartContract::Bound => "s3b-restart-bound",
        RestartContract::DueBound => "s3c-restart-bound",
    };
    let (mut observations, mut violations) = (0u64, Vec::new());
    let (mut total_starts, mut total_restarts) = (0u64, 0u64);
    for job in services {
        let by_slot = starts.get(job);
        let started: u64 = by_slot.map_or(0, |m| m.values().sum());
        let slots = by_slot.map_or(0, |m| m.len()) as u64;
        total_starts += started;
        let Some(&(_, restarts, running, replicas)) = views.get(job) else {
            continue;
        };
        total_restarts += restarts as u64;
        let quiescent = running == replicas || contract == RestartContract::DueBound;
        if !coordinator_up || !quiescent {
            continue;
        }
        observations += 1;
        let expected = started - slots;
        let k = unstarted.get(job).copied().unwrap_or(0);
        let restarts = restarts as u64;
        let of_job = || by_replica.range((*job, 0)..=(*job, usize::MAX));
        let (least, most) = of_job().fold((0, 0), |(a, b), (_, r)| {
            let (x, y) = r.bound();
            (a + x, b + y)
        });
        let message = match contract {
            RestartContract::Exact if restarts != expected => Some(format!(
                "service {job} reports restarts={restarts}, but its replicas started {started} times over {slots} replicas, so {expected} restarts"
            )),
            RestartContract::Bound if restarts < expected || restarts > expected + k => Some(format!(
                "service {job} reports restarts={restarts}, outside {expected}..={}: its replicas started {started} times over {slots} replicas, and {k} committed dispatches never started",
                expected + k
            )),
            RestartContract::DueBound if restarts < least || restarts > most => Some(format!(
                "service {job} reports restarts={restarts}, outside {least}..={most}: its replicas started {started} times over {slots} replicas, {} of them have a restart due and not started, and {} dispatches were lost before their start",
                of_job().filter(|(_, r)| r.due).count(),
                of_job().map(|(_, r)| r.k).sum::<u64>()
            )),
            _ => None,
        };
        if let Some(message) = message {
            let node = super::COORDINATOR;
            violations.push(Classified {
                tick: Some(end),
                node: Some(node.to_string()),
                rule: id,
                family: id,
                message: format!("t={end} {node}: {message}"),
            });
        }
    }
    (
        Check {
            id,
            kind: "invariant",
            title: match contract {
                RestartContract::Exact => "A service's restarts equal its replica starts less one per replica (rc.4 docs: every exit, lost worker and coordinator restart while a replica ran)",
                RestartContract::Bound => "A service's restarts are at least its replica starts less one per replica, and at most that plus the committed dispatches that never started (rc.5 docs, the owner's bound)",
                RestartContract::DueBound => "Per replica and summed, a service's restarts are at least its starts less one, and at most that plus its lost dispatches, or one more while a restart is due but not started (rc.9 docs)",
            },
            observed_from: match contract {
                RestartContract::Exact => vec!["Restarts", "TaskStarted"],
                RestartContract::Bound => vec!["Restarts", "TaskStarted", "AssignSent"],
                RestartContract::DueBound => vec![
                    "Restarts",
                    "TaskStarted",
                    "AssignSent",
                    "Completed",
                    "Lost",
                    "RestoredJob",
                ],
            },
            observations,
            violations,
        },
        total_starts,
        total_restarts,
    )
}

#[allow(clippy::too_many_arguments)]
fn bounded(
    tally: &mut Tally,
    t: i64,
    node: NodeId,
    job: u64,
    slot: usize,
    attempts: u32,
    losses: u32,
    max_attempts: &BTreeMap<u64, u32>,
) {
    if let Some(&m) = max_attempts.get(&job) {
        if attempts > m.max(1) {
            tally.fail(
                "i6-bounded-counters",
                t,
                node,
                format!("task {job}/{slot} has {attempts} attempts with max_attempts {m}"),
            );
        }
    }
    if losses > MAX_LOSSES {
        tally.fail(
            "i6-bounded-counters",
            t,
            node,
            format!("task {job}/{slot} has {losses} losses"),
        );
    }
}

fn release(inc: &mut Incarnation, task: (u64, usize), lease: u64, worker: u64) {
    if inc.holders.get(&task) == Some(&lease) {
        inc.holders.remove(&task);
    }
    if let Some(held) = inc.inflight.get_mut(&worker) {
        held.remove(&lease);
    }
    inc.live.remove(&lease);
}

fn join(values: &[u64]) -> String {
    values
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// Reruns, overlapping runs of one task, and results lost to restarts.
fn measure(runs: &[Run], end: i64, restarts: u64, lost_results: u64, orphans: u64) -> Json {
    let mut per_task: BTreeMap<(u64, usize), Vec<(i64, i64)>> = BTreeMap::new();
    for run in runs {
        let stop = run.end.unwrap_or(end).min(end).max(run.start);
        per_task
            .entry(run.task)
            .or_default()
            .push((run.start, stop));
    }
    let (mut overlap_ticks, mut longest, mut overlapping_tasks) = (0i64, 0i64, 0u64);
    for intervals in per_task.values() {
        let mut points: Vec<(i64, i32)> = Vec::new();
        for &(start, stop) in intervals {
            if stop > start {
                points.push((start, 1));
                points.push((stop, -1));
            }
        }
        points.sort();
        let (mut depth, mut last, mut stretch, mut task_overlap) = (0i32, 0i64, 0i64, 0i64);
        for (at, delta) in points {
            if depth >= 2 {
                let span = at - last;
                task_overlap += span;
                stretch += span;
            }
            depth += delta;
            if depth < 2 {
                longest = longest.max(stretch);
                stretch = 0;
            }
            last = at;
        }
        longest = longest.max(stretch);
        if task_overlap > 0 {
            overlapping_tasks += 1;
        }
        overlap_ticks += task_overlap;
    }
    let started = runs.len() as u64;
    let tasks = per_task.len() as u64;
    Json::object([
        ("unit", Json::str("ticks of 250 ms of simulated time")),
        ("runs_started", Json::int(started)),
        ("tasks_run", Json::int(tasks)),
        ("reruns", Json::int(started - tasks)),
        ("overlap_ticks", Json::int(overlap_ticks)),
        ("longest_overlap_ticks", Json::int(longest)),
        ("overlapping_tasks", Json::int(overlapping_tasks)),
        ("orphaned_runs", Json::int(orphans)),
        ("results_lost_to_restarts", Json::int(lost_results)),
        ("restarts", Json::int(restarts)),
    ])
}
