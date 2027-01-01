//! The service checks of the `computemesh-1.3.0-rc.3` model (ADR-0053 E4), added to a run's report only when its
//! scenario submits a service. Like [`super::check`], the checker rebuilds what it needs from the trace's notes and
//! the fault schedule (holders, leases, reported health, restart backoffs, probe outcomes); it never reads the
//! model's state. Where a rule needs ComputeMesh's own arithmetic (the backoff, the health state machine) the checker
//! has its own copy, written from `src/scheduler.rs` and `src/service.rs` at `101532e`, so that a slip in the model's
//! copy shows as a violation.
//!
//! s7 (a replica's real process, port, and probe) is harness-only: the model has no processes, so it is not here.
//!
//! Model revision 2 (`computemesh-1.3.0-rc.3+m2`, ADR-0054) differs in s1 only: it also judges the replicas a
//! coordinator restart stopped. They are restored `Pending` and placed again, and no `Completed` or `Lost` note is
//! written for them, so revision 1 left s1 unexercised there (EXP-0058's E6-2).
//!
//! Under `computemesh-1.3.0-rc.9+m2` (ADR-0064) a start may be held and then undone:
//!
//! - an undone start frees its lease, and s1 judges when a start whose record failed is tried again. rc.9 does not
//!   dispatch at that moment, so a replica waiting for the freed slot may wait until the retry is due and one
//!   housekeeping pass more;
//! - s4 expects a stopped service's reports to be refused;
//! - no restart is owed while the coordinator is down. The owed ones are owed again once their service is restored, and
//!   a service that a power loss erased is owed none;
//! - a stop that a restart does not find on disk no longer counts for s6, as for i7;
//! - s8 is not reported: rc.9 documents what `restarts` counts, and `restart_check` judges it.

use super::worker::Probe;
use super::{
    Completion, ComputeMesh, Note, ReplicaState, Rules, Service, Status, EVICTION, HOUSEKEEPING,
    UNSTARTED_RETRY, WORKER_IDLE,
};
use crate::core::NodeId;
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::{Check, Classified};
use std::collections::{BTreeMap, BTreeSet};

/// What the checker allows a cancelled service to settle in: a worker that cannot hear the abort ends its session
/// after `WORKER_IDLE`, and the coordinator evicts a silent session after `EVICTION`.
pub const CANCEL_SETTLE: i64 = WORKER_IDLE + EVICTION + HOUSEKEEPING;

struct Spec {
    id: &'static str,
    kind: &'static str,
    title: &'static str,
    observed_from: &'static [&'static str],
}

const SPECS: [Spec; 7] = [
    Spec { id: "s1-replicas-stay-up", kind: "invariant", title: "A service replica never ends Succeeded or Failed, is Cancelled only with its service, and a lost replica is placed again while a worker has room", observed_from: &["Completed", "Lost"] },
    Spec { id: "s2-restart-backoff", kind: "invariant", title: "A replica that exits is placed again no sooner than its restart backoff and, while a worker has room, within one housekeeping period after it", observed_from: &["Completed", "Assigned"] },
    Spec { id: "s3-endpoints-ready", kind: "invariant", title: "A service's endpoints are exactly its held, running replicas whose last accepted report is Ready", observed_from: &["ServiceView"] },
    Spec { id: "s4-fenced-reports", kind: "invariant", title: "A replica's health report changes state only from the worker holding its exact lease", observed_from: &["ReplicaReported"] },
    Spec { id: "s5-health-kills", kind: "invariant", title: "A replica's health reports and its kill follow its probes: Starting, Ready after a pass, Unhealthy after a failure while Ready, killed after threshold failures in a row", observed_from: &["ReplicaStarted"] },
    Spec { id: "s6-cancel-stops-service", kind: "invariant", title: "A cancelled service is never placed again, every replica it held ends, and its endpoints are empty", observed_from: &["Cancelled"] },
    Spec { id: "s8-restarts-counted", kind: "hypothesis", title: "A service's restarts count every time one of its replicas stopped and had to run again (exits, lost workers, coordinator restarts)", observed_from: &["ServiceView"] },
];

/// What s1 is observed from under model revision 2 (ADR-0054).
const S1_OBSERVED_FROM_M2: [&str; 4] = ["Completed", "Lost", "Epoch", "RestoredJob"];
/// And where a start may be undone (ADR-0064).
const S1_OBSERVED_FROM_HELD: [&str; 5] = ["Completed", "Lost", "Epoch", "RestoredJob", "Unstarted"];
const UNDONE: &str = "failed start record";

/// The service checks and measurements of one run.
pub struct Checked {
    pub checks: Vec<Check>,
    pub measurements: Vec<(String, Json)>,
}

#[derive(Default)]
struct Tally {
    observations: [u64; 7],
    violations: [Vec<Classified>; 7],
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
        self.violations[Self::index(id)].push(Classified {
            tick: Some(tick),
            node: Some(node.to_string()),
            rule: id,
            family: id,
            message: format!("t={tick} {node}: {message}"),
        });
    }
}

/// `scheduler::restart_backoff` in ticks, the checker's own copy: 2^streak seconds, at most `max` (at least 1).
fn backoff_ticks(streak: u32, max_secs: u64) -> i64 {
    let secs = if streak >= 20 {
        1u64 << 20
    } else {
        1u64 << streak
    };
    (secs.min(max_secs.max(1)) as i64) * 4
}

/// The outcome a probe of `(job, slot)` at `t` has under the schedule: the latest outcome set at or before `t`, and
/// a pass when none is.
fn probe_at(probes: &[Probe], t: i64, job: u64, slot: usize) -> bool {
    let mut latest: Option<(i64, bool)> = None;
    for p in probes {
        if p.job == job && p.slot == slot && p.at <= t && latest.is_none_or(|(at, _)| p.at >= at) {
            latest = Some((p.at, p.pass));
        }
    }
    latest.is_none_or(|(_, pass)| pass)
}

/// The health reports a replica started at `start` sends before `stop` (and at `stop` when `through`), and the tick
/// it is killed at, if before `stop` (or at it, when `through`).
fn expected_health(
    service: &Service,
    probes: &[Probe],
    job: u64,
    slot: usize,
    start: i64,
    stop: i64,
    through: bool,
) -> (Vec<(i64, ReplicaState)>, Option<i64>) {
    let Some(h) = service.health else {
        return (vec![(start, ReplicaState::Ready)], None);
    };
    let mut reports = vec![(start, ReplicaState::Starting)];
    let mut state = ReplicaState::Starting;
    let mut fails = 0u32;
    let mut t = start + h.interval.clamp(1, 4);
    while t < stop || (through && t == stop) {
        if probe_at(probes, t, job, slot) {
            fails = 0;
            if state != ReplicaState::Ready {
                state = ReplicaState::Ready;
                reports.push((t, state));
            }
        } else if !(state == ReplicaState::Starting && t - start < h.start_period) {
            fails += 1;
            if state == ReplicaState::Ready {
                state = ReplicaState::Unhealthy;
                reports.push((t, state));
            }
            if fails >= h.threshold.max(1) {
                return (reports, Some(t));
            }
        }
        t += if state == ReplicaState::Starting {
            h.interval.clamp(1, 4)
        } else {
            h.interval.max(1)
        };
    }
    (reports, None)
}

/// One run of a replica, as its worker noted it.
struct ReplicaRun {
    job: u64,
    slot: usize,
    node: NodeId,
    start: i64,
    end: Option<(i64, &'static str)>,
    reports: Vec<(i64, ReplicaState)>,
}

/// A restart the checker waits for: no placement before `earliest`, one by `deadline` while a worker has room. A
/// replica stopped by a coordinator restart has no deadline until the new incarnation first has a worker with room
/// (ADR-0054).
struct Due {
    earliest: i64,
    deadline: Option<i64>,
    why: &'static str,
}

/// What one incarnation of the coordinator knows.
#[derive(Default)]
struct Incarnation {
    registered: BTreeMap<u64, u32>,
    inflight: BTreeMap<u64, BTreeSet<u64>>,
    /// Live lease → (task, worker).
    live: BTreeMap<u64, ((u64, usize), u64)>,
    /// Lease → its last accepted report.
    reported: BTreeMap<u64, ReplicaState>,
    streaks: BTreeMap<(u64, usize), u32>,
    dues: BTreeMap<(u64, usize), Due>,
}

impl Incarnation {
    fn free(&self) -> i64 {
        self.registered
            .iter()
            .map(|(w, slots)| *slots as i64 - self.inflight.get(w).map_or(0, |l| l.len() as i64))
            .sum()
    }

    fn release(&mut self, lease: u64) {
        if let Some((_, worker)) = self.live.remove(&lease) {
            if let Some(held) = self.inflight.get_mut(&worker) {
                held.remove(&lease);
            }
        }
        self.reported.remove(&lease);
    }
}

/// Per service job: what the checker counts as restarts.
#[derive(Default, Clone, Copy)]
struct Counts {
    exits: u32,
    losses: u32,
    interrupted: u32,
}

impl Counts {
    fn total(self) -> u32 {
        self.exits + self.losses + self.interrupted
    }
}

/// Checks the services of one run; `probes` is the scenario's probe schedule, `end` the run's last tick, and
/// `rules` those of the model the run names.
pub fn check(
    trace: &[TraceEvent<ComputeMesh>],
    probes: &[Probe],
    end: i64,
    rules: &Rules,
) -> Checked {
    let at_restarts = rules.s1_at_restarts;
    let coordinator = super::COORDINATOR;
    let mut tally = Tally::default();
    let mut inc = Incarnation::default();
    let mut started = false;
    let mut specs: BTreeMap<u64, Service> = BTreeMap::new();
    let mut cancelled: BTreeMap<u64, i64> = BTreeMap::new();
    let mut counts: BTreeMap<u64, Counts> = BTreeMap::new();
    let mut last_view: BTreeMap<u64, (u32, Vec<u64>)> = BTreeMap::new();
    let mut runs: BTreeMap<u64, ReplicaRun> = BTreeMap::new();
    let mut open: BTreeMap<NodeId, BTreeSet<u64>> = BTreeMap::new();
    let mut after_cancel: BTreeSet<u64> = BTreeSet::new();
    let mut health_kills = 0u64;
    // Replicas owed a placement when the coordinator went down, until their service is restored.
    let mut owed: BTreeSet<(u64, usize)> = BTreeSet::new();

    for event in trace {
        let t = match event {
            TraceEvent::Observed(time, _, _) | TraceEvent::Crashed(time, _) => time.ticks() as i64,
            _ => continue,
        };
        overdue(&mut tally, &mut inc, t);
        match event {
            TraceEvent::Crashed(_, node) => {
                if rules.service_checks_revised && *node == coordinator {
                    owed.extend(std::mem::take(&mut inc.dues).into_keys());
                }
                for lease in open.remove(node).unwrap_or_default() {
                    if let Some(run) = runs.get_mut(&lease) {
                        run.end = Some((t, "crashed"));
                    }
                }
            }
            TraceEvent::Observed(_, node, note) => {
                let node = *node;
                match note {
                    Note::Epoch { .. } => {
                        let mut stopped = Vec::new();
                        if started {
                            for ((job, slot), _) in inc.live.values() {
                                if specs.contains_key(job) && !cancelled.contains_key(job) {
                                    counts.entry(*job).or_default().interrupted += 1;
                                    stopped.push((*job, *slot));
                                }
                            }
                        }
                        started = true;
                        inc = Incarnation::default();
                        if rules.service_checks_revised {
                            owed.extend(stopped);
                        } else if at_restarts {
                            // ADR-0054: each replica the restart stopped is one s1 observation and must be placed
                            // again; its deadline starts when a worker with room belongs to this incarnation.
                            for key in stopped {
                                tally.saw("s1-replicas-stay-up");
                                inc.dues.insert(
                                    key,
                                    Due {
                                        earliest: t,
                                        deadline: None,
                                        why: "restart",
                                    },
                                );
                            }
                        }
                    }
                    Note::RestoredJob {
                        job,
                        statuses,
                        cancelled: stopped,
                        ..
                    } if at_restarts && specs.contains_key(job) => {
                        let undone =
                            rules.s1_owes_undone_stops && !stopped && cancelled.contains_key(job);
                        if rules.service_checks_revised && !stopped {
                            // The stop never reached the disk. As for i7, the service runs again; h3 judges whether
                            // the stop had been acknowledged.
                            cancelled.remove(job);
                        }
                        // ADR-0054: a restore never ends a replica of a service that is not cancelled.
                        for (slot, status) in statuses.iter().enumerate() {
                            status_rule(&mut tally, t, node, *job, slot, *status, &cancelled);
                            let owes = owed.remove(&(*job, slot))
                                || (undone && *status == Status::Pending);
                            if owes && !cancelled.contains_key(job) {
                                tally.saw("s1-replicas-stay-up");
                                inc.dues.insert(
                                    (*job, slot),
                                    Due {
                                        earliest: t,
                                        deadline: None,
                                        why: "restart",
                                    },
                                );
                            }
                        }
                    }
                    Note::Submitted {
                        job, service: None, ..
                    } if rules.service_checks_revised => {
                        // This batch job may have got the number of a service that a power loss erased.
                        specs.remove(job);
                        cancelled.remove(job);
                        owed.retain(|(j, _)| j != job);
                    }
                    Note::Submitted {
                        job,
                        service: Some(service),
                        ..
                    } => {
                        if rules.service_checks_revised {
                            cancelled.remove(job);
                            owed.retain(|(j, _)| j != job);
                        }
                        specs.insert(*job, *service);
                        counts.entry(*job).or_default();
                    }
                    Note::WorkerAdded { worker, slots, .. } => {
                        inc.registered.insert(*worker, *slots);
                        if inc.free() > 0 {
                            for due in inc.dues.values_mut().filter(|d| d.deadline.is_none()) {
                                due.deadline = Some(t + HOUSEKEEPING);
                            }
                        }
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
                        inc.live.insert(*lease, ((*job, *slot), *worker));
                        inc.inflight.entry(*worker).or_default().insert(*lease);
                        if !specs.contains_key(job) {
                            continue;
                        }
                        if cancelled.contains_key(job) {
                            after_cancel.insert(*job);
                            tally.fail(
                                "s6-cancel-stops-service",
                                t,
                                node,
                                format!("cancelled service {job} places replica {slot} again (lease {lease})"),
                            );
                        }
                        if let Some(due) = inc.dues.remove(&(*job, *slot)) {
                            if due.why == "exit" {
                                tally.saw("s2-restart-backoff");
                                if t < due.earliest {
                                    tally.fail(
                                        "s2-restart-backoff",
                                        t,
                                        node,
                                        format!(
                                            "replica {job}/{slot} is placed again {} ticks before its restart backoff ends at t={}",
                                            due.earliest - t,
                                            due.earliest
                                        ),
                                    );
                                }
                            }
                            if due.why == UNDONE && t < due.earliest {
                                tally.fail(
                                    "s1-replicas-stay-up",
                                    t,
                                    node,
                                    format!(
                                        "replica {job}/{slot} is placed again {} ticks before the retry of its failed start record is due at t={}",
                                        due.earliest - t,
                                        due.earliest
                                    ),
                                );
                            }
                        }
                    }
                    Note::Unstarted {
                        job,
                        slot,
                        lease,
                        how,
                        ..
                    } => {
                        inc.release(*lease);
                        // Nothing is dispatched now: a housekeeping pass dispatches once a restart is due, and at
                        // the latest this one is, `UNSTARTED_RETRY` from now.
                        let next_pass = t + UNSTARTED_RETRY + HOUSEKEEPING;
                        for due in inc.dues.values_mut() {
                            due.deadline = due.deadline.map(|d| d.max(next_pass));
                        }
                        if *how == "retry" && !cancelled.contains_key(job) {
                            tally.saw("s1-replicas-stay-up");
                            let earliest = t + UNSTARTED_RETRY;
                            inc.dues.insert(
                                (*job, *slot),
                                Due {
                                    earliest,
                                    deadline: Some(earliest + HOUSEKEEPING),
                                    why: UNDONE,
                                },
                            );
                        }
                    }
                    Note::Completed {
                        job,
                        slot,
                        lease,
                        outcome,
                        status,
                        ..
                    } if specs.contains_key(job) => {
                        if *outcome == Completion::Stale {
                            continue;
                        }
                        tally.saw("s1-replicas-stay-up");
                        status_rule(&mut tally, t, node, *job, *slot, *status, &cancelled);
                        inc.release(*lease);
                        if *outcome == Completion::Accepted && !cancelled.contains_key(job) {
                            counts.entry(*job).or_default().exits += 1;
                            let ran = runs
                                .get(lease)
                                .and_then(|r| r.end.map(|(e, _)| e - r.start))
                                .unwrap_or(0);
                            let streak = inc.streaks.entry((*job, *slot)).or_default();
                            if ran >= 240 {
                                *streak = 0;
                            } else {
                                *streak += 1;
                            }
                            let wait = backoff_ticks(
                                streak.saturating_sub(1),
                                specs[job].max_backoff_secs,
                            );
                            inc.dues.insert(
                                (*job, *slot),
                                Due {
                                    earliest: t + wait,
                                    deadline: Some(t + wait + HOUSEKEEPING),
                                    why: "exit",
                                },
                            );
                        }
                    }
                    Note::Completed { lease, outcome, .. } => {
                        if *outcome != Completion::Stale {
                            inc.release(*lease);
                        }
                    }
                    Note::Lost {
                        job,
                        slot,
                        lease,
                        status,
                        ..
                    } => {
                        inc.release(*lease);
                        if !specs.contains_key(job) {
                            continue;
                        }
                        tally.saw("s1-replicas-stay-up");
                        status_rule(&mut tally, t, node, *job, *slot, *status, &cancelled);
                        if !cancelled.contains_key(job) {
                            counts.entry(*job).or_default().losses += 1;
                            inc.dues.insert(
                                (*job, *slot),
                                Due {
                                    earliest: t,
                                    deadline: Some(t + HOUSEKEEPING),
                                    why: "loss",
                                },
                            );
                        }
                    }
                    Note::Cancelled { job } if specs.contains_key(job) => {
                        tally.saw("s6-cancel-stops-service");
                        cancelled.entry(*job).or_insert(t);
                        inc.dues.retain(|(j, _), _| j != job);
                    }
                    Note::ReplicaReported {
                        job,
                        slot,
                        lease,
                        worker,
                        state,
                        accepted,
                    } => {
                        tally.saw("s4-fenced-reports");
                        let stopped = rules.service_checks_revised && cancelled.contains_key(job);
                        let fenced = !stopped
                            && inc.registered.contains_key(worker)
                            && inc.live.get(lease) == Some(&((*job, *slot), *worker));
                        if fenced != *accepted {
                            tally.fail(
                                "s4-fenced-reports",
                                t,
                                node,
                                format!(
                                    "a {} report of lease {lease} from worker {worker} is {} but the fence {}",
                                    state.word(),
                                    if *accepted { "accepted" } else { "refused" },
                                    if fenced { "lets it through" } else { "refuses it" }
                                ),
                            );
                        }
                        if fenced {
                            inc.reported.insert(*lease, *state);
                        }
                    }
                    Note::ServiceView {
                        job,
                        replicas,
                        ready,
                        restarts,
                        endpoints,
                    } => {
                        tally.saw("s3-endpoints-ready");
                        let mut expected: Vec<u64> = if cancelled.contains_key(job) {
                            Vec::new()
                        } else {
                            inc.live
                                .iter()
                                .filter(|(l, ((j, _), _))| {
                                    j == job && inc.reported.get(l) == Some(&ReplicaState::Ready)
                                })
                                .map(|(l, _)| *l)
                                .collect()
                        };
                        expected.sort_unstable();
                        let mut shown = endpoints.clone();
                        shown.sort_unstable();
                        if shown != expected || *ready as usize != endpoints.len() {
                            tally.fail(
                                "s3-endpoints-ready",
                                t,
                                node,
                                format!(
                                    "service {job} shows ready {ready}/{replicas} with endpoints [{}] but its ready replicas are [{}]",
                                    join(&shown),
                                    join(&expected)
                                ),
                            );
                        }
                        tally.saw("s8-restarts-counted");
                        let counted = counts.get(job).copied().unwrap_or_default();
                        if *restarts != counted.total() {
                            tally.fail(
                                "s8-restarts-counted",
                                t,
                                node,
                                format!(
                                    "service {job} shows restarts {restarts} after {} exits, {} replicas lost with their worker, and {} stopped by coordinator restarts",
                                    counted.exits, counted.losses, counted.interrupted
                                ),
                            );
                        }
                        last_view.insert(*job, (*restarts, endpoints.clone()));
                    }
                    Note::ReplicaStarted {
                        job, slot, lease, ..
                    } => {
                        tally.saw("s5-health-kills");
                        open.entry(node).or_default().insert(*lease);
                        runs.insert(
                            *lease,
                            ReplicaRun {
                                job: *job,
                                slot: *slot,
                                node,
                                start: t,
                                end: None,
                                reports: Vec::new(),
                            },
                        );
                    }
                    Note::ReplicaHealth { lease, state, .. } => {
                        if let Some(run) = runs.get_mut(lease) {
                            run.reports.push((t, *state));
                        }
                    }
                    Note::TaskEnded { lease, how, .. } => {
                        if let Some(run) = runs.get_mut(lease) {
                            if run.end.is_none() {
                                run.end = Some((t, how));
                                if *how == "unhealthy" {
                                    health_kills += 1;
                                }
                            }
                            if let Some(set) = open.get_mut(&node) {
                                set.remove(lease);
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    overdue(&mut tally, &mut inc, end);

    // S5: each run's reports and kill against the probe schedule.
    for (lease, run) in &runs {
        let Some(service) = specs.get(&run.job) else {
            continue;
        };
        let (stop, how) = run.end.unwrap_or((end + 1, "running"));
        let unhealthy = how == "unhealthy";
        let (expected, kill) = expected_health(
            service, probes, run.job, run.slot, run.start, stop, unhealthy,
        );
        let seen: Vec<(i64, ReplicaState)> = run
            .reports
            .iter()
            .copied()
            .filter(|(at, _)| {
                let first = rules.s5_counts_first_report && *at == run.start;
                *at < stop || first || (unhealthy && *at == stop)
            })
            .collect();
        if seen != expected {
            tally.fail(
                "s5-health-kills",
                run.start,
                run.node,
                format!(
                    "replica {}/{} (lease {lease}) reported [{}] but its probes give [{}]",
                    run.job,
                    run.slot,
                    reports(&seen),
                    reports(&expected)
                ),
            );
        }
        match (unhealthy, kill) {
            (true, Some(k)) if k == stop => {}
            (true, _) => tally.fail(
                "s5-health-kills",
                stop,
                run.node,
                format!(
                    "replica {}/{} (lease {lease}) is killed as unhealthy, which its probes do not call for{}",
                    run.job,
                    run.slot,
                    kill.map_or(String::new(), |k| format!(" until t={k}"))
                ),
            ),
            (false, Some(k)) => tally.fail(
                "s5-health-kills",
                k,
                run.node,
                format!(
                    "replica {}/{} (lease {lease}) failed {} probes in a row by t={k} and runs on until it {how} at t={}",
                    run.job,
                    run.slot,
                    service.health.map_or(0, |h| h.threshold),
                    if stop > end { end } else { stop }
                ),
            ),
            (false, None) => {}
        }
    }

    // S6: a cancelled service that had time to settle holds nothing and shows no endpoints.
    for (job, at) in &cancelled {
        if at + CANCEL_SETTLE > end {
            continue;
        }
        let still: Vec<u64> = runs
            .iter()
            .filter(|(_, r)| r.job == *job && r.end.is_none())
            .map(|(l, _)| *l)
            .collect();
        if !still.is_empty() {
            tally.fail(
                "s6-cancel-stops-service",
                end,
                coordinator,
                format!(
                    "service {job} was cancelled at t={at} and replicas [{}] still run at the end",
                    join(&still)
                ),
            );
        }
        if let Some((_, endpoints)) = last_view.get(job) {
            if !endpoints.is_empty() {
                tally.fail(
                    "s6-cancel-stops-service",
                    end,
                    coordinator,
                    format!(
                        "service {job} was cancelled at t={at} and still shows endpoints [{}]",
                        join(endpoints)
                    ),
                );
            }
        }
    }

    let totals = counts.values().fold(Counts::default(), |a, c| Counts {
        exits: a.exits + c.exits,
        losses: a.losses + c.losses,
        interrupted: a.interrupted + c.interrupted,
    });
    let reported: u64 = last_view.values().map(|(r, _)| *r as u64).sum();
    let measurements = vec![
        ("services".to_string(), Json::int(specs.len() as u64)),
        ("replica_runs".to_string(), Json::int(runs.len() as u64)),
        ("replica_exits".to_string(), Json::int(totals.exits)),
        ("replica_losses".to_string(), Json::int(totals.losses)),
        (
            "replicas_stopped_by_restarts".to_string(),
            Json::int(totals.interrupted),
        ),
        ("replica_restarts".to_string(), Json::int(totals.total())),
        ("reported_restarts".to_string(), Json::int(reported)),
        ("health_kills".to_string(), Json::int(health_kills)),
    ];
    let checks = SPECS
        .iter()
        .enumerate()
        .filter(|(_, spec)| spec.id != "s8-restarts-counted" || rules.restart_contract.is_none())
        .map(|(i, spec)| Check {
            id: spec.id,
            kind: spec.kind,
            title: spec.title,
            observed_from: if spec.id == "s1-replicas-stay-up" && rules.start_held {
                S1_OBSERVED_FROM_HELD.to_vec()
            } else if spec.id == "s1-replicas-stay-up" && at_restarts {
                S1_OBSERVED_FROM_M2.to_vec()
            } else {
                spec.observed_from.to_vec()
            },
            observations: tally.observations[i],
            violations: std::mem::take(&mut tally.violations[i]),
        })
        .collect();
    Checked {
        checks,
        measurements,
    }
}

/// The restarts the checker waits for whose deadline passed before `t`: a violation if a worker had room then.
fn overdue(tally: &mut Tally, inc: &mut Incarnation, t: i64) {
    let late: Vec<(u64, usize)> = inc
        .dues
        .iter()
        .filter(|(_, d)| d.deadline.is_some_and(|deadline| deadline < t))
        .map(|(k, _)| *k)
        .collect();
    let free = inc.free();
    for key in late {
        let due = inc.dues.remove(&key).expect("listed");
        let deadline = due.deadline.expect("listed with a deadline");
        let id = if due.why == "exit" {
            "s2-restart-backoff"
        } else {
            "s1-replicas-stay-up"
        };
        if free > 0 {
            tally.fail(
                id,
                deadline,
                super::COORDINATOR,
                format!(
                    "replica {}/{} is not placed again by t={} after its {}, with {free} free slots",
                    key.0, key.1, deadline, due.why
                ),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn status_rule(
    tally: &mut Tally,
    t: i64,
    node: NodeId,
    job: u64,
    slot: usize,
    status: Status,
    cancelled: &BTreeMap<u64, i64>,
) {
    let ok = match status {
        Status::Pending | Status::Running => true,
        Status::Cancelled => cancelled.contains_key(&job),
        Status::Succeeded | Status::Failed => false,
    };
    if !ok {
        tally.fail(
            "s1-replicas-stay-up",
            t,
            node,
            format!("replica {job}/{slot} of a service that is not cancelled is {status:?}"),
        );
    }
}

fn join(values: &[u64]) -> String {
    values
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

fn reports(values: &[(i64, ReplicaState)]) -> String {
    values
        .iter()
        .map(|(t, s)| format!("{}@{t}", s.word()))
        .collect::<Vec<_>>()
        .join(", ")
}
