//! Negative controls for the ComputeMesh checks (ADR-0066, P1): each place in `check.rs`, `service_check.rs` and
//! `restart_check.rs` that reports a violation is shown to report one. The traces are written by hand: a valid trace
//! that exercises every check and breaks none, and one change to it per control. The model did not produce them, so
//! they show that a check speaks when its rule is broken, not that ComputeMesh or its model can break the rule. Where
//! the model can, `tests`, `service_tests` and `rc9_m2_tests` break it with `run_rules`.
//!
//! The tables are compared with the checks every model version reports and with the source of the checkers, so neither
//! a new check nor a new reporting place can arrive without its control.

use super::check::{self, Down};
use super::restart_check::RestartContract::{self, Bound, DueBound, Exact};
use super::worker::Probe;
use super::{
    service_check, Completion, ComputeMesh, Health, Note, Reading, ReplicaState, Service, Status,
    Version, COORDINATOR,
};
use crate::core::{NodeId, SimTime};
use crate::network::TraceEvent;
use crate::scenario::report::Check;
use std::collections::{BTreeMap, BTreeSet};

type Trace = Vec<TraceEvent<ComputeMesh>>;

const WORKER: NodeId = NodeId::of(2);
const END: i64 = 400;

/// One reporting place: the check, a part of the message only that place gives, the other checks that the same
/// change must break too, and the change.
struct Control {
    id: &'static str,
    says: &'static str,
    also: &'static [&'static str],
    change: fn(&mut Trace),
}

const fn control(id: &'static str, says: &'static str, change: fn(&mut Trace)) -> Control {
    Control {
        id,
        says,
        also: &[],
        change,
    }
}

// ---- changing a trace ----

fn by(node: NodeId, at: i64, note: Note) -> TraceEvent<ComputeMesh> {
    TraceEvent::Observed(SimTime::at(at as u64), node, note)
}

fn position(trace: &Trace, which: impl Fn(&Note) -> bool) -> usize {
    let found =
        |e: &TraceEvent<ComputeMesh>| matches!(e, TraceEvent::Observed(_, _, n) if which(n));
    trace.iter().position(found).expect("a note to change")
}

/// Changes the first note `which` names.
fn change(trace: &mut Trace, which: impl Fn(&Note) -> bool, edit: impl Fn(&mut Note)) {
    let i = position(trace, which);
    if let TraceEvent::Observed(_, _, note) = &mut trace[i] {
        edit(note);
    }
}

/// Drops the first note `which` names.
fn drop(trace: &mut Trace, which: impl Fn(&Note) -> bool) {
    let i = position(trace, which);
    trace.remove(i);
}

/// Puts a note of the coordinator's right after the first one `which` names, at its tick.
fn after(trace: &mut Trace, which: impl Fn(&Note) -> bool, note: Note) {
    let i = position(trace, which);
    if let TraceEvent::Observed(at, ..) = trace[i] {
        trace.insert(i + 1, TraceEvent::Observed(at, COORDINATOR, note));
    }
}

fn assigned_as(lease: u64) -> impl Fn(&Note) -> bool {
    move |n| matches!(n, Note::Assigned { lease: l, .. } if *l == lease)
}

fn completed_as(lease: u64) -> impl Fn(&Note) -> bool {
    move |n| matches!(n, Note::Completed { lease: l, .. } if *l == lease)
}

fn ended_as(lease: u64) -> impl Fn(&Note) -> bool {
    move |n| matches!(n, Note::TaskEnded { lease: l, .. } if *l == lease)
}

fn restored(job: u64) -> impl Fn(&Note) -> bool {
    move |n| matches!(n, Note::RestoredJob { job: j, .. } if *j == job)
}

fn pinned(lease: u64) -> impl Fn(&Note) -> bool {
    move |n| matches!(n, Note::Pinned { owner, lease: l, .. } if owner.starts_with("job:") && *l == lease)
}

/// The commit that holds a job's submission.
fn commit_of(job: u64) -> impl Fn(&Note) -> bool {
    move |n| matches!(n, Note::Committed { jobs, .. } if jobs.contains(&job))
}

fn cancel_commit(n: &Note) -> bool {
    matches!(n, Note::Committed { cancels, .. } if !cancels.is_empty())
}

fn durable(job: u64) -> impl Fn(&Note) -> bool {
    move |n| matches!(n, Note::Durable { job: j, .. } if *j == job)
}

// ---- notes ----

fn epoch(epoch: u64) -> Note {
    Note::Epoch {
        epoch,
        next_lease: epoch << 40,
        kept: 0,
        lost: 0,
    }
}

fn worker_added(worker: u64) -> Note {
    Note::WorkerAdded {
        worker,
        node: WORKER,
        conn: worker as u32,
        slots: 2,
    }
}

fn worker_removed(worker: u64) -> Note {
    Note::WorkerRemoved {
        worker,
        reason: "written",
    }
}

fn committed(jobs: &[u64], cancels: &[u64]) -> Note {
    Note::Committed {
        transactions: 1,
        batches: 1,
        lost: 0,
        jobs: jobs.to_vec(),
        cancels: cancels.to_vec(),
        finishes: vec![],
        tasks: 0,
    }
}

fn submitted(job: u64, tasks: u32) -> Note {
    Note::Submitted {
        job,
        tasks,
        max_attempts: 2,
        service: None,
    }
}

fn assigned(job: u64, slot: usize, lease: u64, worker: u64) -> Note {
    Note::Assigned {
        job,
        slot,
        attempt: 1,
        lease,
        worker,
    }
}

fn task_started(job: u64, slot: usize, lease: u64, until: i64) -> Note {
    Note::TaskStarted {
        job,
        slot,
        lease,
        attempt: 1,
        until,
    }
}

fn ended(job: u64, slot: usize, lease: u64, how: &'static str) -> Note {
    Note::TaskEnded {
        job,
        slot,
        lease,
        how,
    }
}

fn completed(job: u64, slot: usize, lease: u64, worker: u64, status: Status) -> Note {
    Note::Completed {
        job,
        slot,
        lease,
        worker,
        outcome: if status == Status::Cancelled {
            Completion::Released
        } else {
            Completion::Accepted
        },
        success: status == Status::Succeeded,
        status,
        attempts: 1,
        losses: 0,
    }
}

fn lost(job: u64, slot: usize, lease: u64, worker: u64, status: Status, losses: u32) -> Note {
    Note::Lost {
        job,
        slot,
        lease,
        worker,
        status,
        losses,
    }
}

fn pin(owner: &str, lease: u64, via: &'static str) -> Note {
    Note::Pinned {
        owner: owner.into(),
        lease,
        via,
    }
}

fn unpin(owner: &str, lease: u64) -> Note {
    Note::Unpinned {
        owner: owner.into(),
        lease,
    }
}

fn flagged(job: u64, statuses: &[Status]) -> Note {
    Note::Durable {
        job,
        memory: statuses.to_vec(),
        disk: statuses.to_vec(),
    }
}

fn restored_job(job: u64, cancelled: bool, statuses: &[Status], lasts: &[u64]) -> Note {
    Note::RestoredJob {
        job,
        max_attempts: 2,
        service: None,
        cancelled,
        finished: true,
        statuses: statuses.to_vec(),
        lasts: (0..statuses.len())
            .map(|slot| lasts.get(slot).map(|lease| (*lease, true)))
            .collect(),
    }
}

// ---- the batch checks, i1 to i11 and h1 to h4 ----

/// Job 1's two tasks succeed and are published; job 2 is cancelled while it runs; the coordinator crashes and
/// restores both; job 3 runs to its end; the worker's process crashes with nothing running.
fn batch() -> Trace {
    use Status::{Cancelled, Succeeded};
    let n1 = |at, note| by(COORDINATOR, at, note);
    let n2 = |at, note| by(WORKER, at, note);
    let reconciled = Note::Reconciled {
        republished: 0,
        released: 0,
        dropped: 0,
    };
    vec![
        n1(1, epoch(1)),
        n1(1, reconciled.clone()),
        n1(2, worker_added(1)),
        n1(5, committed(&[1], &[])),
        n1(5, submitted(1, 2)),
        n1(6, assigned(1, 0, 101, 1)),
        n1(6, assigned(1, 1, 102, 1)),
        n2(7, task_started(1, 0, 101, 9)),
        n2(7, task_started(1, 1, 102, 10)),
        n2(9, ended(1, 0, 101, "exited")),
        n2(10, ended(1, 1, 102, "exited")),
        n1(10, pin("candidate:101", 101, "upload")),
        n1(11, completed(1, 0, 101, 1, Succeeded)),
        n1(12, completed(1, 1, 102, 1, Succeeded)),
        n1(13, committed(&[], &[])),
        n1(13, flagged(1, &[Succeeded, Succeeded])),
        n1(13, pin("job:1", 101, "commit")),
        n1(13, pin("job:1", 102, "commit")),
        n1(13, unpin("candidate:101", 101)),
        n1(20, committed(&[2], &[])),
        n1(20, submitted(2, 1)),
        n1(21, assigned(2, 0, 103, 1)),
        n2(22, task_started(2, 0, 103, 40)),
        n1(23, Note::Cancelled { job: 2 }),
        n2(24, ended(2, 0, 103, "aborted")),
        n1(25, completed(2, 0, 103, 1, Cancelled)),
        n1(26, committed(&[], &[2])),
        n1(26, Note::CancelOk { job: 2 }),
        TraceEvent::Crashed(SimTime::at(30), COORDINATOR),
        n1(40, epoch(2)),
        n1(
            40,
            restored_job(1, false, &[Succeeded, Succeeded], &[101, 102]),
        ),
        n1(40, restored_job(2, true, &[Cancelled], &[])),
        n1(40, reconciled),
        n1(41, worker_added(2)),
        n1(42, committed(&[3], &[])),
        n1(42, submitted(3, 1)),
        n1(43, assigned(3, 0, 201, 2)),
        n2(44, task_started(3, 0, 201, 46)),
        n2(46, ended(3, 0, 201, "exited")),
        n1(47, completed(3, 0, 201, 2, Succeeded)),
        n1(48, committed(&[], &[])),
        n1(48, flagged(3, &[Succeeded])),
        TraceEvent::Crashed(SimTime::at(60), WORKER),
    ]
}

const BATCH: [Control; 28] = [
    control("i1-one-holder", "while lease 201 holds it", |t| {
        after(t, assigned_as(201), assigned(3, 0, 202, 2))
    }),
    control("i2-capacity", "which is not registered", |t| {
        let i = position(t, assigned_as(103));
        t.insert(i, by(COORDINATOR, 21, worker_removed(1)));
        t.insert(i + 2, by(COORDINATOR, 21, worker_added(1)));
    }),
    control("i2-capacity", "holds 2 leases with 1 slots", |t| {
        let added = |n: &Note| matches!(n, Note::WorkerAdded { .. });
        change(t, added, |n| {
            if let Note::WorkerAdded { slots, .. } = n {
                *slots = 1;
            }
        })
    }),
    control("i3-fenced-results", "from worker 9 changed task 1/1", |t| {
        change(t, completed_as(102), |n| {
            if let Note::Completed { worker, .. } = n {
                *worker = 9;
            }
        })
    }),
    control(
        "i4-unique-leases",
        "lease 103 is issued a second time",
        |t| {
            for event in t.iter_mut() {
                if let TraceEvent::Observed(
                    _,
                    _,
                    Note::Assigned { lease, .. }
                    | Note::TaskStarted { lease, .. }
                    | Note::TaskEnded { lease, .. }
                    | Note::Completed { lease, .. },
                ) = event
                {
                    if *lease == 201 {
                        *lease = 103;
                    }
                }
            }
        },
    ),
    control(
        "i5-one-outcome",
        "lease 101 has a second terminal outcome",
        |t| {
            // rc.5: the coordinator undoes a dispatch whose result it already accepted.
            after(
                t,
                completed_as(101),
                Note::Unstarted {
                    job: 1,
                    slot: 0,
                    lease: 101,
                    worker: 1,
                    how: "retry",
                },
            )
        },
    ),
    Control {
        id: "i5-one-outcome",
        says: "lease 102 has a second terminal outcome",
        // The first result released the lease, so the second also passes the fence it no longer holds.
        also: &["i3-fenced-results"],
        change: |t| {
            after(
                t,
                completed_as(102),
                completed(1, 1, 102, 1, Status::Succeeded),
            )
        },
    },
    control(
        "i5-one-outcome",
        "lease 101 is lost after its outcome",
        |t| {
            after(
                t,
                completed_as(101),
                lost(1, 0, 101, 1, Status::Succeeded, 1),
            )
        },
    ),
    control(
        "i6-bounded-counters",
        "has 3 attempts with max_attempts 2",
        |t| {
            change(t, completed_as(101), |n| {
                if let Note::Completed { attempts, .. } = n {
                    *attempts = 3;
                }
            })
        },
    ),
    control("i6-bounded-counters", "task 1/0 has 6 losses", |t| {
        change(t, completed_as(101), |n| {
            if let Note::Completed { losses, .. } = n {
                *losses = 6;
            }
        })
    }),
    control("i6-bounded-counters", "task 2/0 has 6 losses", |t| {
        change(t, completed_as(103), |n| {
            *n = lost(2, 0, 103, 1, Status::Cancelled, 6)
        })
    }),
    control(
        "i7-no-requeue-after-cancel",
        "cancelled job 2 is assigned again",
        |t| after(t, completed_as(103), assigned(2, 0, 104, 1)),
    ),
    control(
        "i8-acks-follow-commits",
        "job 3 is acknowledged before",
        |t| change(t, commit_of(3), |n| *n = committed(&[], &[])),
    ),
    control(
        "i8-acks-follow-commits",
        "the cancel of job 2 is acknowledged",
        |t| change(t, cancel_commit, |n| *n = committed(&[], &[])),
    ),
    Control {
        id: "i9-durable-outcomes-survive",
        says: "durable job 1 is missing after the restart",
        // The job was acknowledged too, and its published outputs have no record left.
        also: &[
            "h2-published-matches-record",
            "h3-acknowledged-survives-restart",
        ],
        change: |t| drop(t, restored(1)),
    },
    control(
        "i9-durable-outcomes-survive",
        "was SS and is restored as SP",
        |t| {
            change(t, restored(1), |n| {
                if let Note::RestoredJob { statuses, .. } = n {
                    statuses[1] = Status::Pending;
                }
            })
        },
    ),
    control(
        "i10-fenced-publication",
        "candidate:101 is still pinned",
        |t| drop(t, |n| matches!(n, Note::Unpinned { .. })),
    ),
    control(
        "i10-fenced-publication",
        "not an accepted success of job 1",
        |t| {
            change(t, completed_as(101), |n| {
                if let Note::Completed { success, .. } = n {
                    *success = false;
                }
            })
        },
    ),
    control(
        "i11-no-late-candidates",
        "lease 103, which is not in flight",
        |t| {
            after(t, completed_as(103), unpin("candidate:103", 103));
            after(t, completed_as(103), pin("candidate:103", 103, "upload"));
        },
    ),
    control(
        "h1-durable-on-disk",
        "durable as S while the disk holds P",
        |t| {
            change(t, durable(3), |n| {
                if let Note::Durable { disk, .. } = n {
                    *disk = vec![Status::Pending];
                }
            })
        },
    ),
    Control {
        id: "h2-published-matches-record",
        says: "lease 999, which no assignment of job 1 carried",
        also: &["i10-fenced-publication"],
        change: |t| after(t, pinned(101), pin("job:1", 999, "commit")),
    },
    control(
        "h2-published-matches-record",
        "pins 2 outputs of task 3/0",
        |t| {
            // Task 3/0 succeeds twice, and the first run's output stays published.
            after(t, durable(3), pin("job:3", 202, "commit"));
            after(t, durable(3), pin("job:3", 201, "commit"));
            after(
                t,
                completed_as(201),
                completed(3, 0, 202, 2, Status::Succeeded),
            );
            after(t, completed_as(201), assigned(3, 0, 202, 2));
        },
    ),
    control(
        "h2-published-matches-record",
        "task 1/0 records no result",
        |t| {
            change(t, restored(1), |n| {
                if let Note::RestoredJob { lasts, .. } = n {
                    lasts[0] = None;
                }
            })
        },
    ),
    control(
        "h3-acknowledged-survives-restart",
        "epoch 1 is not above",
        |t| {
            let i = t.len() - 1 - t.iter().rev().position(is_epoch).unwrap();
            t[i] = by(COORDINATOR, 40, epoch(1));
        },
    ),
    control(
        "h3-acknowledged-survives-restart",
        "job 2 was acknowledged as submitted and is missing",
        |t| drop(t, restored(2)),
    ),
    control(
        "h3-acknowledged-survives-restart",
        "job 2's cancel was acknowledged and is not restored",
        |t| {
            change(t, restored(2), |n| {
                if let Note::RestoredJob { cancelled, .. } = n {
                    *cancelled = false;
                }
            })
        },
    ),
    control(
        "h3-acknowledged-survives-restart",
        "job id 1 is acknowledged for a second submission",
        |t| after(t, durable(1), submitted(1, 2)),
    ),
    control(
        "h4-no-orphans",
        "task 3/0 keeps running as an orphan until t=90",
        |t| {
            drop(t, ended_as(201));
            change(
                t,
                |n| matches!(n, Note::TaskStarted { lease: 201, .. }),
                |n| *n = task_started(3, 0, 201, 90),
            );
        },
    ),
];

fn is_epoch(event: &TraceEvent<ComputeMesh>) -> bool {
    matches!(event, TraceEvent::Observed(_, _, Note::Epoch { .. }))
}

/// The batch checks as the oldest version runs them; every version must pass the same controls.
fn batch_checks(trace: &Trace, contract: Option<RestartContract>) -> Vec<Check> {
    batch_checks_as(trace, contract, Version::V1_2_1)
}

fn batch_checks_as(
    trace: &Trace,
    contract: Option<RestartContract>,
    version: Version,
) -> Vec<Check> {
    let downs = BTreeMap::from([
        ((30, COORDINATOR), Down::Crash),
        ((60, WORKER), Down::Crash),
    ]);
    check::check(trace, &downs, END, contract, 0, &version.rules()).checks
}

/// The checks that fail, each with its messages.
fn failures(checks: &[Check]) -> BTreeMap<&'static str, Vec<String>> {
    checks
        .iter()
        .filter(|c| !c.violations.is_empty())
        .map(|c| {
            (
                c.id,
                c.violations.iter().map(|v| v.message.clone()).collect(),
            )
        })
        .collect()
}

fn breaks(control: &Control, base: Trace, checks: impl Fn(&Trace) -> Vec<Check>) {
    let mut trace = base;
    (control.change)(&mut trace);
    let failed = failures(&checks(&trace));
    let own = failed.get(control.id).cloned().unwrap_or_default();
    let hits = own.iter().filter(|m| m.contains(control.says)).count();
    assert_eq!(hits, 1, "{}: {:?} in {failed:?}", control.id, control.says);
    let mut expected: BTreeSet<&str> = control.also.iter().copied().collect();
    expected.insert(control.id);
    let ids: BTreeSet<&str> = failed.keys().copied().collect();
    assert_eq!(ids, expected, "{}: {failed:?}", control.says);
}

/// Every check has something to examine in the valid trace and finds nothing wrong.
fn passes(checks: &[Check]) {
    assert_eq!(failures(checks), BTreeMap::new());
    for check in checks {
        assert!(check.observations > 0, "{} is not exercised", check.id);
    }
}

#[test]
fn every_batch_check_fails_on_a_trace_changed_to_break_it() {
    for version in Version::ALL {
        passes(&batch_checks_as(&batch(), None, version));
        for control in &BATCH {
            breaks(control, batch(), |t| batch_checks_as(t, None, version));
        }
    }
}

/// A durable outcome that a power loss or a failed batch explains is h3's to report, not i9's.
#[test]
fn a_lost_durable_outcome_is_h3s_when_the_disk_explains_it() {
    let shortened = || {
        let mut t = batch();
        change(&mut t, restored(1), |n| {
            if let Note::RestoredJob { statuses, .. } = n {
                statuses[1] = Status::Pending;
            }
        });
        t
    };
    let mut power = shortened();
    let i = power.len() - 1 - power.iter().rev().position(is_epoch).unwrap();
    if let TraceEvent::Observed(_, _, Note::Epoch { lost, .. }) = &mut power[i] {
        *lost = 2;
    }
    let mut failed_batch = shortened();
    change(&mut failed_batch, commit_of(1), |n| {
        if let Note::Committed { lost, .. } = n {
            *lost = 1;
        }
    });
    for (trace, cause) in [
        (power, "(a power loss took 2 committed transactions)"),
        (failed_batch, "(1 batches failed to commit before)"),
    ] {
        let failed = failures(&batch_checks(&trace, None));
        assert_eq!(failed.len(), 1, "{failed:?}");
        let messages = &failed["h3-acknowledged-survives-restart"];
        assert_eq!(messages.len(), 1);
        assert!(messages[0].ends_with(cause), "{messages:?}");
    }
}

/// The gap in i7 that its control uncovered (EXP-0070): the check forgets the cancels at a restart, so a job restored
/// as cancelled can be assigned again unseen. The names that recorded predictions use keep it; `computemesh-1.3.0+m2`
/// corrects it (ADR-0067).
#[test]
fn i7_sees_a_job_restored_as_cancelled_and_assigned_again_only_from_1_3_0_m2_on() {
    let mut t = batch();
    let again = assigned(2, 0, 202, 2);
    after(
        &mut t,
        |n| matches!(n, Note::WorkerAdded { worker: 2, .. }),
        again,
    );
    for version in Version::ALL {
        let failed = failures(&batch_checks_as(&t, None, version));
        let expected: &[&str] = match version {
            Version::V1_3_0M2 | Version::V1_3_0M3 | Version::V1_7_0 => {
                &["i7-no-requeue-after-cancel"]
            }
            _ => &[],
        };
        let ids: Vec<&str> = failed.keys().copied().collect();
        assert_eq!(ids, expected, "{version:?}: {failed:?}");
    }
}

/// A cancel that a crash kept from the disk is not restored, and then the job may run on under either rule.
#[test]
fn a_cancel_that_was_never_saved_does_not_bind_the_next_start() {
    let mut t = batch();
    t.retain(|e| !matches!(e, TraceEvent::Observed(_, _, Note::CancelOk { .. })));
    change(&mut t, cancel_commit, |n| *n = committed(&[], &[]));
    change(&mut t, restored(2), |n| {
        if let Note::RestoredJob {
            cancelled,
            finished,
            statuses,
            ..
        } = n
        {
            (*cancelled, *finished) = (false, false);
            statuses[0] = Status::Pending;
        }
    });
    after(
        &mut t,
        |n| matches!(n, Note::WorkerAdded { worker: 2, .. }),
        assigned(2, 0, 202, 2),
    );
    for version in Version::ALL {
        let failed = failures(&batch_checks_as(&t, None, version));
        assert_eq!(failed, BTreeMap::new(), "{version:?}");
    }
}

// ---- the service checks, s1 to s6 and s8 ----

/// Service 1 has one replica. Its probes fail from t=19, so it is killed at t=23 and placed again after its backoff;
/// at t=50 it is stopped.
fn service() -> Trace {
    let n1 = |at, note| by(COORDINATOR, at, note);
    let n2 = |at, note| by(WORKER, at, note);
    let start = |lease| Note::ReplicaStarted {
        job: 1,
        slot: 0,
        lease,
        attempt: 1,
        until: None,
        reading: Reading::Endpoints,
    };
    let health = |lease, state| Note::ReplicaHealth {
        job: 1,
        slot: 0,
        lease,
        state,
    };
    use ReplicaState::{Ready, Starting, Unhealthy};
    vec![
        n1(1, epoch(1)),
        n1(2, worker_added(1)),
        n1(5, committed(&[1], &[])),
        n1(
            5,
            Note::Submitted {
                job: 1,
                tasks: 1,
                max_attempts: 1,
                service: Some(Service {
                    replicas: 1,
                    reading: Reading::Endpoints,
                    max_backoff_secs: 60,
                    health: Some(Health {
                        interval: 4,
                        threshold: 2,
                        start_period: 0,
                    }),
                    run: None,
                }),
            },
        ),
        n1(6, assigned(1, 0, 1, 1)),
        n2(7, start(1)),
        n2(7, health(1, Starting)),
        n1(8, reported(1, Starting, true)),
        n2(11, health(1, Ready)),
        n1(12, reported(1, Ready, true)),
        n1(12, view(0, &[1])),
        n2(19, health(1, Unhealthy)),
        n1(20, reported(1, Unhealthy, true)),
        n1(20, view(0, &[])),
        n2(23, ended(1, 0, 1, "unhealthy")),
        n1(24, completed(1, 0, 1, 1, Status::Pending)),
        n1(24, view(1, &[])),
        n1(30, assigned(1, 0, 2, 1)),
        n2(31, start(2)),
        n2(31, health(2, Starting)),
        n1(32, reported(2, Starting, true)),
        n2(35, health(2, Ready)),
        n1(36, reported(2, Ready, true)),
        n1(36, view(1, &[2])),
        n1(50, Note::Cancelled { job: 1 }),
        n2(51, ended(1, 0, 2, "aborted")),
        n1(52, completed(1, 0, 2, 1, Status::Cancelled)),
        n1(52, view(1, &[])),
    ]
}

fn reported(lease: u64, state: ReplicaState, accepted: bool) -> Note {
    Note::ReplicaReported {
        job: 1,
        slot: 0,
        lease,
        worker: 1,
        state,
        accepted,
    }
}

fn view(restarts: u32, endpoints: &[u64]) -> Note {
    Note::ServiceView {
        job: 1,
        replicas: 1,
        ready: endpoints.len() as u32,
        restarts,
        endpoints: endpoints.to_vec(),
    }
}

fn shows(endpoint: u64) -> impl Fn(&Note) -> bool {
    move |n| matches!(n, Note::ServiceView { endpoints, .. } if endpoints.contains(&endpoint))
}

const SERVICES: [Control; 13] = [
    control(
        "s1-replicas-stay-up",
        "before the retry of its failed start",
        |t| {
            // The first dispatch is undone, its start record having failed, and is tried again at once.
            let i = position(t, assigned_as(1));
            t.insert(i, by(COORDINATOR, 5, assigned(1, 0, 9, 1)));
            t.insert(
                i + 1,
                by(
                    COORDINATOR,
                    5,
                    Note::Unstarted {
                        job: 1,
                        slot: 0,
                        lease: 9,
                        worker: 1,
                        how: "retry",
                    },
                ),
            );
        },
    ),
    control(
        "s1-replicas-stay-up",
        "that is not cancelled is Failed",
        |t| {
            change(t, completed_as(1), |n| {
                if let Note::Completed { status, .. } = n {
                    *status = Status::Failed;
                }
            })
        },
    ),
    control(
        "s2-restart-backoff",
        "2 ticks before its restart backoff ends",
        |t| {
            let i = position(t, assigned_as(2));
            t[i] = by(COORDINATOR, 26, assigned(1, 0, 2, 1));
        },
    ),
    control(
        "s2-restart-backoff",
        "not placed again by t=43 after its exit",
        |t| t.truncate(position(t, assigned_as(2))),
    ),
    control(
        "s3-endpoints-ready",
        "endpoints [7] but its ready replicas are [2]",
        |t| change(t, shows(2), |n| *n = view(1, &[7])),
    ),
    control(
        "s4-fenced-reports",
        "refused but the fence lets it through",
        |t| {
            change(
                t,
                |n| matches!(n, Note::ReplicaReported { lease: 2, .. }),
                |n| *n = reported(2, ReplicaState::Starting, false),
            )
        },
    ),
    control("s5-health-kills", "but its probes give", |t| {
        drop(t, |n| {
            matches!(
                n,
                Note::ReplicaHealth {
                    state: ReplicaState::Unhealthy,
                    ..
                }
            )
        })
    }),
    control(
        "s5-health-kills",
        "(lease 2) is killed as unhealthy, which",
        |t| change(t, ended_as(2), |n| *n = ended(1, 0, 2, "unhealthy")),
    ),
    control(
        "s5-health-kills",
        "(lease 1) failed 2 probes in a row by t=23",
        |t| {
            let i = position(t, ended_as(1));
            t[i] = by(WORKER, 24, ended(1, 0, 1, "failed"));
        },
    ),
    control(
        "s6-cancel-stops-service",
        "service 1 places replica 0 again",
        |t| t.push(by(COORDINATOR, 60, assigned(1, 0, 3, 1))),
    ),
    control(
        "s6-cancel-stops-service",
        "replicas [2] still run at the end",
        |t| drop(t, ended_as(2)),
    ),
    Control {
        id: "s6-cancel-stops-service",
        says: "still shows endpoints [2]",
        also: &["s3-endpoints-ready"],
        change: |t| t.push(by(COORDINATOR, 60, view(1, &[2]))),
    },
    control(
        "s8-restarts-counted",
        "shows restarts 5 after 1 exits",
        |t| change(t, shows(2), |n| *n = view(5, &[2])),
    ),
];

fn service_checks(trace: &Trace, version: Version) -> Vec<Check> {
    let probe = |at, pass| Probe {
        at,
        job: 1,
        slot: 0,
        pass,
    };
    let probes = [probe(19, false), probe(29, true)];
    service_check::check(trace, &probes, END, &version.rules()).checks
}

/// A service stopped in the tick its second replica starts, which reports `starting` once.
fn stopped_at_its_start() -> Trace {
    let mut t = service();
    drop(&mut t, |n| {
        matches!(
            n,
            Note::ReplicaHealth {
                lease: 2,
                state: ReplicaState::Ready,
                ..
            } | Note::ReplicaReported { lease: 2, .. }
                | Note::Cancelled { .. }
        )
    });
    drop(&mut t, shows(2));
    t.truncate(position(&t, ended_as(2)));
    t.extend([
        by(COORDINATOR, 31, Note::Cancelled { job: 1 }),
        by(WORKER, 31, ended(1, 0, 2, "aborted")),
        by(COORDINATOR, 32, completed(1, 0, 2, 1, Status::Cancelled)),
        by(COORDINATOR, 32, view(1, &[])),
    ]);
    t
}

/// The names that recorded predictions use fail s5 on such a run; `computemesh-1.3.0+m3` and later do not (ADR-0068). If the
/// report is missing, every version fails.
#[test]
fn s5_accepts_a_run_that_ends_in_the_tick_it_starts_only_from_1_3_0_m3_on() {
    let failed = |t: &Trace, version| -> Vec<&'static str> {
        failures(&service_checks(t, version)).into_keys().collect()
    };
    for version in with_service_checks() {
        let mut t = stopped_at_its_start();
        let expected: &[&str] = match version {
            Version::V1_3_0M3 | Version::V1_7_0 => &[],
            _ => &["s5-health-kills"],
        };
        assert_eq!(failed(&t, version), expected, "{version:?}");
        drop(&mut t, |n| {
            matches!(n, Note::ReplicaHealth { lease: 2, .. })
        });
        assert_eq!(failed(&t, version), ["s5-health-kills"], "{version:?}");
    }
}

/// The versions whose reports carry s1 to s6.
fn with_service_checks() -> impl Iterator<Item = Version> {
    Version::ALL
        .into_iter()
        .filter(|v| v.rules().services == Some(Reading::Endpoints))
}

#[test]
fn every_service_check_fails_on_a_trace_changed_to_break_it() {
    let mut tried = 0;
    for version in with_service_checks() {
        passes(&service_checks(&service(), version));
        for control in &SERVICES {
            // s8 is rc.3's reading of `restarts`; the later contracts have their own table below.
            if control.id == "s8-restarts-counted" && version.rules().restart_contract.is_some() {
                continue;
            }
            tried += 1;
            breaks(control, service(), |t| service_checks(t, version));
        }
    }
    assert!(tried > SERVICES.len());
}

/// The same reporting places the other way round: a report let past the fence, and a lost replica not placed again.
#[test]
fn the_fence_and_the_deadline_are_judged_both_ways() {
    let mut late = service();
    late.push(by(COORDINATOR, 60, reported(9, ReplicaState::Ready, true)));
    let mut lost_replica = service();
    lost_replica.truncate(position(&lost_replica, completed_as(1)));
    lost_replica.push(by(COORDINATOR, 24, lost(1, 0, 1, 1, Status::Pending, 1)));
    for (trace, id, says) in [
        (
            late,
            "s4-fenced-reports",
            "accepted but the fence refuses it",
        ),
        (
            lost_replica,
            "s1-replicas-stay-up",
            "not placed again by t=39 after its loss",
        ),
    ] {
        for version in with_service_checks() {
            let failed = failures(&service_checks(&trace, version));
            assert_eq!(failed.len(), 1, "{failed:?}");
            assert!(failed[id][0].contains(says), "{failed:?}");
        }
    }
}

/// A stop that never reached the disk, after which the restored replica is not placed again. From `computemesh-1.7.0`
/// on `s1` sees that; the earlier names owe a start only to a replica that was live at the crash (ADR-0078).
#[test]
fn s1_sees_a_replica_forgotten_after_a_lost_stop_only_from_1_7_0_on() {
    let mut t = service();
    t.push(TraceEvent::Crashed(SimTime::at(60), COORDINATOR));
    t.push(by(COORDINATOR, 70, epoch(2)));
    t.push(by(
        COORDINATOR,
        70,
        restored_job(1, false, &[Status::Pending], &[]),
    ));
    t.push(by(COORDINATOR, 71, worker_added(2)));
    let s1 = "s1-replicas-stay-up";
    for version in with_service_checks() {
        let failed = failures(&service_checks(&t, version));
        let says = "not placed again by t=86 after its restart";
        let seen = failed.get(s1).is_some_and(|f| f[0].contains(says));
        assert_eq!(seen, version == Version::V1_7_0, "{version:?}: {failed:?}");
    }
    t.push(by(COORDINATOR, 72, assigned(1, 0, 3, 2)));
    for version in with_service_checks() {
        let failed = failures(&service_checks(&t, version));
        assert!(!failed.contains_key(s1), "{version:?}: {failed:?}");
    }
}

/// s6 does not share i7's gap: it remembers a stop across a coordinator restart.
#[test]
fn s6_sees_a_stopped_service_placed_again_after_a_restart() {
    let mut t = service();
    t.push(TraceEvent::Crashed(SimTime::at(60), COORDINATOR));
    t.push(by(COORDINATOR, 70, epoch(2)));
    t.push(by(
        COORDINATOR,
        70,
        restored_job(1, true, &[Status::Cancelled], &[]),
    ));
    t.push(by(COORDINATOR, 71, worker_added(2)));
    t.push(by(COORDINATOR, 72, assigned(1, 0, 3, 2)));
    for version in with_service_checks() {
        let failed = failures(&service_checks(&t, version));
        assert!(
            failed.contains_key("s6-cancel-stops-service"),
            "{version:?}: {failed:?}"
        );
    }
}

// ---- the three `restarts` contracts ----

/// The three contracts with their checks.
const CONTRACTS: [(RestartContract, &str); 3] = [
    (Exact, "s3-restart-accounting"),
    (Bound, "s3b-restart-bound"),
    (DueBound, "s3c-restart-bound"),
];

#[test]
fn every_restart_contract_fails_below_and_above_what_it_allows() {
    for (contract, id) in CONTRACTS {
        // A service of one replica that started twice and runs, so its `restarts` is 1.
        let judged = |restarts| {
            let mut t = service();
            t.truncate(position(&t, |n| matches!(n, Note::Cancelled { .. })));
            t.push(by(COORDINATOR, 49, view(restarts, &[2])));
            batch_checks(&t, Some(contract))
                .into_iter()
                .find(|c| c.id == id)
                .unwrap_or_else(|| panic!("{contract:?} reports no {id}"))
        };
        for (restarts, violations) in [(0, 1), (1, 0), (2, 1)] {
            let check = judged(restarts);
            assert_eq!(check.observations, 1, "{id}");
            assert_eq!(check.violations.len(), violations, "{id} at {restarts}");
        }
    }
}

// ---- no check without a control ----

#[test]
fn no_computemesh_check_is_without_a_control() {
    let covered: BTreeSet<&str> = BATCH
        .iter()
        .chain(&SERVICES)
        .map(|c| c.id)
        .chain(CONTRACTS.map(|(_, id)| id))
        .collect();
    let mut reported: BTreeSet<&str> = BTreeSet::new();
    for version in Version::ALL {
        let contract = version.rules().restart_contract;
        reported.extend(batch_checks(&batch(), contract).iter().map(|c| c.id));
    }
    for version in with_service_checks() {
        reported.extend(service_checks(&service(), version).iter().map(|c| c.id));
    }
    assert_eq!(covered, reported);
    // One control per place that reports, so that a second place under a known check needs its own.
    for (source, controls) in [
        (include_str!("check.rs"), BATCH.len()),
        (include_str!("service_check.rs"), SERVICES.len()),
    ] {
        let source: String = source.split_whitespace().collect();
        assert_eq!(source.matches("tally.fail(").count(), controls);
    }
}
