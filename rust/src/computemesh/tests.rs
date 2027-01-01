//! The ComputeMesh model's tests (ADR-0047): the scheduler port against ComputeMesh 1.2.1's own scheduler tests
//! (reduced to one slot per task), the connection and the disk, whole runs and their checks, and the scenario reader's
//! refusals. Every run here is a simulated result about one finite seeded run.

use super::connection::Link;
use super::disk::{Disk, Op};
use super::restart_check::RestartContract::{Bound, Exact};
use super::scenario::{run, run_rules, CmScenario};
use super::scheduler::{RestoredTask, Scheduler};
use super::version::{MODEL_RC3, MODEL_RC3_SOURCE};
use super::{
    restart_backoff, Body, Completion, Msg, Rules, RunEnd, Service, Status, Version,
    MAX_BACKOFF_SECS, MAX_LOSSES, RTO_FIRST, RTO_MAX,
};
use crate::evidence::Json;
use crate::scenario::report::{HYPOTHESIS, INVARIANT};

fn submit(s: &mut Scheduler, tasks: usize, max_attempts: u32) -> u64 {
    let id = s.reserve_job();
    s.restore_job(id, tasks, max_attempts, false, &[], None)
        .unwrap();
    id
}

// ---- the scheduler, after `src/scheduler.rs`'s tests ----

#[test]
fn respects_slot_capacity_and_balances_load() {
    let mut s = Scheduler::with_seeds(1, 1);
    s.add_worker(1, 2);
    s.add_worker(2, 4);
    let job = submit(&mut s, 10, 3);
    let a = s.schedule(0);
    assert_eq!(a.len(), 6, "only 6 slots exist");
    assert_eq!(a.iter().filter(|x| x.worker == 1).count(), 2);
    assert_eq!(a.iter().filter(|x| x.worker == 2).count(), 4);
    assert!(s.schedule(0).is_empty(), "no capacity left");
    assert_eq!(
        s.complete(
            a[0].worker,
            job,
            a[0].slot,
            a[0].lease,
            RunEnd::batch(true),
            0
        ),
        Completion::Accepted
    );
    assert_eq!(s.schedule(0).len(), 1, "a freed slot is reused");
}

#[test]
fn failed_tasks_retry_until_max_attempts() {
    let mut s = Scheduler::with_seeds(1, 1);
    s.add_worker(1, 1);
    let job = submit(&mut s, 1, 2);
    let a1 = s.schedule(0).remove(0);
    s.complete(1, job, 0, a1.lease, RunEnd::batch(false), 0);
    let a2 = s.schedule(0).remove(0);
    assert_eq!(a2.attempt, a1.attempt + 1);
    assert_ne!(a2.lease, a1.lease);
    s.complete(1, job, 0, a2.lease, RunEnd::batch(false), 0);
    assert!(s.schedule(0).is_empty());
    let j = s.job(job).unwrap();
    assert_eq!(j.statuses(), vec![Status::Failed]);
    assert!(j.is_finished());
}

#[test]
fn worker_loss_requeues_at_the_front_without_burning_attempts() {
    let mut s = Scheduler::with_seeds(1, 1);
    s.add_worker(1, 2);
    let job = submit(&mut s, 2, 3);
    let a = s.schedule(0);
    assert_eq!(a.len(), 2);
    let (losses, _) = s.remove_worker(1, 0);
    assert_eq!(losses.len(), 2);
    assert!(losses
        .iter()
        .all(|l| l.status == Status::Pending && l.losses == 1));
    s.add_worker(2, 2);
    let b = s.schedule(0);
    assert!(b.iter().all(|x| x.worker == 2));
    assert_eq!(
        (b[0].slot, b[1].slot),
        (0, 1),
        "lost work keeps its order at the front"
    );
    assert_eq!(
        s.complete(1, job, a[0].slot, a[0].lease, RunEnd::batch(true), 0),
        Completion::Stale,
        "a late result of the dead worker"
    );
    for x in &b {
        assert_eq!(
            s.complete(2, job, x.slot, x.lease, RunEnd::batch(true), 0),
            Completion::Accepted
        );
    }
    let t = &s.job(job).unwrap().tasks[0];
    assert_eq!((t.attempts, t.losses), (0, 1));
}

#[test]
fn repeated_loss_eventually_fails_a_task() {
    let mut s = Scheduler::with_seeds(1, 1);
    let job = submit(&mut s, 1, 3);
    for worker in 0..u64::from(MAX_LOSSES) {
        s.add_worker(worker, 1);
        assert_eq!(s.schedule(0).len(), 1);
        s.remove_worker(worker, 0);
    }
    assert_eq!(s.job(job).unwrap().statuses(), vec![Status::Failed]);
}

#[test]
fn a_lease_mismatch_is_stale_even_from_the_same_worker() {
    let mut s = Scheduler::with_seeds(1, 1);
    s.add_worker(1, 1);
    let job = submit(&mut s, 1, 3);
    let first = s.schedule(0).remove(0);
    s.complete(1, job, 0, first.lease, RunEnd::batch(false), 0);
    let second = s.schedule(0).remove(0);
    assert_eq!((second.worker, second.slot), (1, 0));
    assert!(second.lease > first.lease);
    assert_eq!(
        s.complete(1, job, 0, first.lease, RunEnd::batch(true), 0),
        Completion::Stale,
        "a duplicate of the first run"
    );
    assert_eq!(
        s.complete(1, job, 0, second.lease + 1000, RunEnd::batch(true), 0),
        Completion::Stale,
        "a lease never issued"
    );
    s.add_worker(2, 1);
    assert_eq!(
        s.complete(2, job, 0, second.lease, RunEnd::batch(true), 0),
        Completion::Stale,
        "the right lease from the wrong worker"
    );
    let t = &s.job(job).unwrap().tasks[0];
    assert_eq!((t.status, t.attempts), (Status::Running, 1));
    assert!(s.running(1, second.lease));
    assert_eq!(
        s.complete(1, job, 0, second.lease, RunEnd::batch(true), 0),
        Completion::Accepted
    );
    assert_eq!(
        s.complete(1, job, 0, second.lease, RunEnd::batch(true), 0),
        Completion::Stale,
        "a replayed accepted result"
    );
}

#[test]
fn leases_are_unique_and_seedable() {
    let mut s = Scheduler::with_seeds(10, 500);
    assert_eq!((s.next_job_id(), s.next_lease()), (10, 500));
    s.add_worker(1, 4);
    assert_eq!(submit(&mut s, 4, 3), 10);
    let leases: Vec<u64> = s.schedule(0).iter().map(|a| a.lease).collect();
    assert_eq!(leases, vec![500, 501, 502, 503]);
    assert_eq!((s.next_job_id(), s.next_lease()), (11, 504));
    let z = Scheduler::with_seeds(0, 0);
    assert_eq!((z.next_job_id(), z.next_lease()), (1, 1));
}

#[test]
fn cancel_returns_aborts_and_never_requeues() {
    let mut s = Scheduler::with_seeds(1, 1);
    s.add_worker(1, 2);
    let job = submit(&mut s, 5, 3);
    let a = s.schedule(0);
    let (aborts, finished) = s.cancel(job).unwrap();
    assert!(finished);
    assert_eq!(aborts.len(), 2);
    for (x, ab) in a.iter().zip(&aborts) {
        assert_eq!((ab.worker, ab.slot, ab.lease), (x.worker, x.slot, x.lease));
    }
    assert!(s.schedule(0).is_empty());
    assert!(s
        .job(job)
        .unwrap()
        .statuses()
        .iter()
        .all(|st| *st == Status::Cancelled));
    assert_eq!(
        s.workers[&1].free_slots(),
        0,
        "slots stay held until the processes stop"
    );
    assert_eq!(
        s.cancel(job).unwrap().0,
        aborts,
        "cancelling again re-reports what is outstanding"
    );
    assert_eq!(
        s.complete(1, job, a[0].slot, a[0].lease, RunEnd::batch(false), 0),
        Completion::Released,
        "a failure is not retried"
    );
    assert_eq!(s.cancel(job).unwrap().0, aborts[1..].to_vec());
    s.remove_worker(1, 0);
    s.add_worker(2, 2);
    assert!(
        s.schedule(0).is_empty(),
        "losing the worker requeues nothing"
    );
    assert!(s.cancel(99).is_none());
}

#[test]
fn restore_rebuilds_state_and_bumps_counters() {
    let stored = [
        RestoredTask {
            slot: 0,
            status: Status::Succeeded,
            attempts: 0,
            losses: 0,
            last: Some((41, true)),
        },
        RestoredTask {
            slot: 1,
            status: Status::Failed,
            attempts: 2,
            losses: 0,
            last: Some((40, false)),
        },
        RestoredTask {
            slot: 2,
            status: Status::Running,
            attempts: 1,
            losses: 1,
            last: Some((39, false)),
        },
        RestoredTask {
            slot: 3,
            status: Status::Pending,
            attempts: 1,
            losses: 0,
            last: None,
        },
    ];
    let mut s = Scheduler::with_seeds(1, 1);
    s.restore_job(7, 6, 3, false, &stored, None).unwrap();
    let j = s.job(7).unwrap();
    use Status::*;
    assert_eq!(
        j.statuses(),
        vec![Succeeded, Failed, Pending, Pending, Pending, Pending],
        "running -> pending"
    );
    assert!(!j.is_finished());
    assert_eq!((s.next_job_id(), s.next_lease()), (8, 42));
    s.add_worker(1, 8);
    let a = s.schedule(0);
    assert_eq!(a.len(), 4);
    assert!(a.iter().all(|x| x.lease >= 42));
    // A cancelled job's unfinished tasks come back cancelled.
    s.restore_job(9, 6, 3, true, &stored, None).unwrap();
    assert_eq!(
        s.job(9).unwrap().statuses(),
        vec![Succeeded, Failed, Cancelled, Cancelled, Cancelled, Cancelled]
    );
    assert!(s.job(9).unwrap().is_finished());
    assert!(s
        .restore_job(9, 1, 3, false, &[], None)
        .unwrap_err()
        .contains("already exists"));
    assert!(s
        .restore_job(10, 0, 3, false, &[], None)
        .unwrap_err()
        .contains("no tasks"));
    assert!(s
        .restore_job(11, 2, 3, false, &stored, None)
        .unwrap_err()
        .contains("out of range"));
    let twice = [stored[0].clone(), stored[0].clone()];
    assert!(s
        .restore_job(12, 2, 3, false, &twice, None)
        .unwrap_err()
        .contains("twice"));
}

// ---- the connection and the disk ----

fn hello() -> Msg {
    Msg::Hello { slots: 1 }
}

#[test]
fn a_link_takes_frames_in_order_and_retransmits_with_a_doubling_timeout() {
    let mut a = Link::new(1);
    let mut b = Link::new(1);
    let f1 = a.send(hello());
    let f2 = a.send(hello());
    let Body::Frame {
        seq: s2,
        ack: k2,
        msg: m2,
        ..
    } = &f2
    else {
        panic!()
    };
    // The second frame first: not taken, and the acknowledgment stays at 0.
    let early = b.receive(*s2, *k2, m2);
    assert!(early.message.is_none());
    assert!(matches!(early.ack, Body::Ack { ack: 0, .. }));
    let Body::Frame { seq, ack, msg, .. } = &f1 else {
        panic!()
    };
    let first = b.receive(*seq, *ack, msg);
    assert!(first.message.is_some());
    assert!(matches!(first.ack, Body::Ack { ack: 1, .. }));
    assert!(a.has_unacked());
    assert_eq!(a.rto(), RTO_FIRST);
    let again = a.retransmit();
    assert_eq!(
        again.len(),
        2,
        "go-back-N resends everything unacknowledged"
    );
    assert_eq!(a.rto(), 2 * RTO_FIRST);
    for _ in 0..20 {
        a.retransmit();
    }
    assert_eq!(a.rto(), RTO_MAX);
    assert!(a.acknowledged(2));
    assert!(!a.has_unacked());
    assert_eq!(
        a.rto(),
        RTO_FIRST,
        "an acknowledgment that advances starts the timer over"
    );
    assert!(!a.acknowledged(2));
}

#[test]
fn a_power_loss_takes_only_unsynced_commits_and_full_sync_takes_none() {
    let mut normal = Disk::new(false, 4);
    for i in 0..6 {
        normal.commit(vec![Op::Epoch(i)]);
    }
    assert_eq!(
        (normal.transactions(), normal.unsynced()),
        (6, 2),
        "synced at the checkpoint of 4"
    );
    assert_eq!(normal.power_loss(1), 1);
    assert_eq!((normal.transactions(), normal.unsynced()), (5, 0));
    assert_eq!(normal.image().epoch, 4);
    let mut full = Disk::new(true, 4);
    for i in 0..6 {
        full.commit(vec![Op::Epoch(i)]);
    }
    assert_eq!(full.unsynced(), 0);
    assert_eq!(full.power_loss(0), 0);
    assert_eq!(full.image().epoch, 5);
}

#[test]
fn the_disk_image_gives_back_what_a_restore_reads() {
    let mut disk = Disk::new(true, 1);
    disk.commit(vec![
        Op::NextJob(2),
        Op::InsertJob {
            id: 1,
            tasks: 3,
            max_attempts: 2,
            service: None,
        },
        Op::Task {
            job: 1,
            slot: 0,
            status: Status::Succeeded,
            attempts: 0,
            losses: 0,
            last: Some((5, true)),
        },
        Op::Task {
            job: 1,
            slot: 1,
            status: Status::Running,
            attempts: 1,
            losses: 0,
            last: None,
        },
    ]);
    let image = disk.image();
    let row = &image.jobs[&1];
    assert_eq!(image.next_job, Some(2));
    use Status::*;
    assert_eq!(
        row.statuses(&Version::V1_2_1.rules()),
        vec![Succeeded, Pending, Pending],
        "a stored running task restores as pending"
    );
    disk.commit(vec![Op::MarkCancelled(1)]);
    assert_eq!(
        disk.image().jobs[&1].statuses(&Version::V1_2_1.rules()),
        vec![Succeeded, Cancelled, Cancelled]
    );
}

// ---- whole runs ----

const HEAD: &str = r#"{"schema":"chronos-scenario/1","name":"mesh","model":"computemesh-1.2.1","scenario":"probe","seed":SEED,"conditions":{"jitter":0,"loss":0},"#;

fn scenario(text: &str) -> CmScenario {
    CmScenario::from_json(&Json::parse(text).unwrap()).unwrap()
}

fn with_seed(seed: u64, rest: &str) -> CmScenario {
    scenario(&(HEAD.replace("SEED", &seed.to_string()) + rest))
}

fn failing(report: &crate::scenario::InvariantReport, kind: &str) -> Vec<&'static str> {
    report
        .checks
        .iter()
        .filter(|c| c.kind == kind && !c.violations.is_empty())
        .map(|c| c.id)
        .collect()
}

const PLAIN: &str = r#""workload":[{"at":5,"submit":{"tasks":8}}],"horizon":400}"#;
const POWER: &str = r#""workload":[{"at":5,"submit":{"tasks":12}},{"at":30,"submit":{"tasks":4}},{"at":200,"submit":{"tasks":2}}],"faults":[{"at":110,"kind":"power-loss","node":"n1"},{"at":140,"kind":"recover","node":"n1"}],"horizon":1200}"#;
const WORKER_CRASH: &str = r#""workload":[{"at":5,"submit":{"tasks":12}}],"faults":[{"at":30,"kind":"crash","node":"n3"},{"at":50,"kind":"recover","node":"n3"}],"horizon":1200}"#;

#[test]
fn the_same_scenario_gives_the_same_bytes() {
    let a = run(&with_seed(4, POWER)).unwrap();
    let b = run(&with_seed(4, POWER)).unwrap();
    assert_eq!(a.trace_text, b.trace_text);
    assert_eq!(a.trace_sha256, b.trace_sha256);
    assert_eq!(a.report.to_json().pretty(), b.report.to_json().pretty());
    let c = run(&with_seed(5, POWER)).unwrap();
    assert_ne!(a.trace_sha256, c.trace_sha256, "another seed, another run");
}

#[test]
fn a_run_without_faults_finishes_every_task_and_holds_everything() {
    let r = run(&with_seed(1, PLAIN)).unwrap();
    assert_eq!(r.report.verdict(), "pass");
    assert!(failing(&r.report, HYPOTHESIS).is_empty());
    let m = &r.report.extra.as_ref().unwrap().measurements;
    assert_eq!(m.get("tasks_run").and_then(Json::as_int), Some(8));
    assert_eq!(m.get("reruns").and_then(Json::as_int), Some(0));
    let pass = |id: &str| {
        r.report
            .checks
            .iter()
            .find(|c| c.id == id)
            .unwrap()
            .status()
    };
    for id in [
        "i1-one-holder",
        "i2-capacity",
        "i4-unique-leases",
        "i5-one-outcome",
        "i8-acks-follow-commits",
    ] {
        assert_eq!(pass(id), "pass", "{id}");
    }
    assert!(r.trace_text.lines().any(|l| l.contains("Submitted")));
    assert_eq!(r.trace_lines, r.trace_text.lines().count());
}

#[test]
fn full_sync_survives_a_power_loss_and_normal_sync_may_not() {
    let mut normal_failures = 0;
    for seed in 1..=10 {
        let full = run(&with_seed(
            seed,
            &POWER.replace(r#""workload""#, r#""cluster":{"sync":"full"},"workload""#),
        ))
        .unwrap();
        assert_eq!(full.report.verdict(), "pass", "seed {seed}");
        assert!(
            failing(&full.report, HYPOTHESIS).is_empty(),
            "seed {seed}: {:?}",
            failing(&full.report, HYPOTHESIS)
        );
        let normal = run(&with_seed(seed, POWER)).unwrap();
        assert!(
            failing(&normal.report, INVARIANT).is_empty(),
            "seed {seed}: {:?}",
            failing(&normal.report, INVARIANT)
        );
        normal_failures += usize::from(!failing(&normal.report, HYPOTHESIS).is_empty());
    }
    assert!(
        normal_failures > 0,
        "some power loss under synchronous=NORMAL loses acknowledged work in the model"
    );
}

#[test]
fn a_worker_process_crash_leaves_orphans_and_the_exit_status_ignores_hypotheses() {
    let r = run(&with_seed(2, WORKER_CRASH)).unwrap();
    assert_eq!(failing(&r.report, HYPOTHESIS), vec!["h4-no-orphans"]);
    assert_eq!(r.report.verdict(), "pass");
    assert_eq!(r.report.violations(), 0);
    assert!(r.report.hypothesis_violations() > 0);
    let m = &r.report.extra.as_ref().unwrap().measurements;
    assert!(m.get("orphaned_runs").and_then(Json::as_int).unwrap() > 0);
    let json = r.report.to_json();
    assert_eq!(
        json.get("model_source").and_then(Json::as_str),
        Some(super::MODEL_SOURCE)
    );
    assert!(json
        .get("summary")
        .and_then(|s| s.get("hypothesis_violations"))
        .is_some());
}

#[test]
fn no_invariant_fails_across_seeds_and_fault_kinds() {
    let cases = [
        r#""cluster":{"task_ticks":"20-60"},"workload":[{"at":5,"submit":{"tasks":6}}],"faults":[{"at":40,"kind":"partition","side":["n2"]},{"at":240,"kind":"heal"}],"horizon":1200}"#,
        r#""workload":[{"at":5,"submit":{"tasks":12}},{"at":30,"submit":{"tasks":4}}],"faults":[{"at":70,"kind":"crash","node":"n1"},{"at":100,"kind":"recover","node":"n1"}],"horizon":1200}"#,
        r#""cluster":{"batch_fail":150},"workload":[{"at":5,"submit":{"tasks":12}},{"at":30,"submit":{"tasks":4}}],"faults":[{"at":400,"kind":"crash","node":"n1"},{"at":420,"kind":"recover","node":"n1"}],"horizon":1200}"#,
    ];
    let mut batch_flags = 0;
    for seed in 1..=12 {
        for (i, rest) in cases.iter().enumerate() {
            let r = run(&with_seed(seed, rest)).unwrap();
            assert!(
                failing(&r.report, INVARIANT).is_empty(),
                "case {i} seed {seed}: {:?}",
                failing(&r.report, INVARIANT)
            );
            if i == 2 {
                batch_flags +=
                    usize::from(failing(&r.report, HYPOTHESIS).contains(&"h1-durable-on-disk"));
            }
        }
        let lossy = HEAD
            .replace("SEED", &seed.to_string())
            .replace(r#""jitter":0,"loss":0"#, r#""jitter":3,"loss":100"#)
            + r#""cluster":{"task_fail":200},"workload":[{"at":5,"submit":{"tasks":12,"max_attempts":2}},{"at":40,"cancel":1},{"at":41,"submit":{"tasks":5}}],"faults":[{"at":300,"kind":"crash","node":"n1"},{"at":330,"kind":"recover","node":"n1"}],"horizon":1500}"#;
        let r = run(&scenario(&lossy)).unwrap();
        assert!(
            failing(&r.report, INVARIANT).is_empty(),
            "lossy seed {seed}"
        );
        assert!(
            !failing(&r.report, HYPOTHESIS).contains(&"h1-durable-on-disk"),
            "a cancel is not a false H1 (seed {seed})"
        );
    }
    assert!(
        batch_flags > 0,
        "a failed batch can leave a job flagged durable over a missing result"
    );
}

#[test]
fn a_scenario_refuses_what_the_model_does_not_take() {
    let base = HEAD.replace("SEED", "1") + PLAIN;
    let cases = [
        (
            base.replace(r#""loss":0"#, r#""loss":0,"drift":3"#),
            "takes no drift",
        ),
        (
            base.replace(r#""horizon":400"#, r#""horizon":400,"bogus":1"#),
            "Unknown key bogus",
        ),
        (
            base.replace(r#""horizon":400"#, r#""horizon":0"#),
            "horizon",
        ),
        (
            base.replace(r#""horizon":400"#, r#""horizon":100001"#),
            "horizon",
        ),
        (base.replace(r#""at":5"#, r#""at":401"#), "at"),
        (
            base.replace(r#""workload""#, r#""cluster":{"workers":0},"workload""#),
            "workers",
        ),
        (
            base.replace(r#""workload""#, r#""cluster":{"sync":"off"},"workload""#),
            "sync",
        ),
        (
            base.replace(
                r#""workload""#,
                r#""cluster":{"task_ticks":"60-20"},"workload""#,
            ),
            "task_ticks",
        ),
        (
            base.replace(r#""workload""#, r#""cluster":{"nodes":5},"workload""#),
            "nodes",
        ),
        (
            base.replace(r#""workload""#, r#""cluster":"nodes=5","workload""#),
            "cluster must be an object",
        ),
        (
            base.replace(r#""name":"mesh""#, r#""name":"Mesh""#),
            "lowercase",
        ),
        (base.replace(r#""seed":1"#, r#""seed":-1"#), "negative"),
    ];
    for (text, expected) in cases {
        let message = match CmScenario::from_json(&Json::parse(&text).unwrap()) {
            Ok(_) => panic!("accepted {text}"),
            Err(error) => error.to_string(),
        };
        assert!(
            message.to_lowercase().contains(&expected.to_lowercase()),
            "{expected:?} not in {message:?}"
        );
    }
}

/// EXP-0044's sweep: seven fault families and a partition with spare capacity, on seeds 1-20, one table row per
/// family. Run with `cargo test --release --lib exp_0044_sweep -- --ignored --nocapture`.
#[test]
#[ignore = "EXP-0044's sweep; prints a table"]
fn exp_0044_sweep() {
    let power = r#""workload":[{"at":5,"submit":{"tasks":12}},{"at":30,"submit":{"tasks":4}},{"at":200,"submit":{"tasks":2}}],"faults":[{"at":110,"kind":"power-loss","node":"n1"},{"at":140,"kind":"recover","node":"n1"}],"horizon":1200}"#;
    let families: [(&str, &str, String); 8] = [
        ("partition", "0,0", r#""cluster":{"task_ticks":"20-60"},"workload":[{"at":5,"submit":{"tasks":6}}],"faults":[{"at":40,"kind":"partition","side":["n2"]},{"at":240,"kind":"heal"}],"horizon":1200}"#.into()),
        ("partition-spare", "2,0", r#""cluster":{"task_ticks":"200-300"},"workload":[{"at":5,"submit":{"tasks":4}}],"faults":[{"at":40,"kind":"partition","side":["n2"]},{"at":240,"kind":"heal"}],"horizon":1200}"#.into()),
        ("coordinator-crash", "0,0", r#""workload":[{"at":5,"submit":{"tasks":12}},{"at":30,"submit":{"tasks":4}}],"faults":[{"at":70,"kind":"crash","node":"n1"},{"at":100,"kind":"recover","node":"n1"}],"horizon":1200}"#.into()),
        ("power-normal", "0,0", format!(r#""cluster":{{"sync":"normal"}},{power}"#)),
        ("power-full", "0,0", format!(r#""cluster":{{"sync":"full"}},{power}"#)),
        ("batch-fail", "0,0", r#""cluster":{"batch_fail":150},"workload":[{"at":5,"submit":{"tasks":12}},{"at":30,"submit":{"tasks":4}}],"faults":[{"at":400,"kind":"crash","node":"n1"},{"at":420,"kind":"recover","node":"n1"}],"horizon":1200}"#.into()),
        ("worker-crash", "0,0", WORKER_CRASH.into()),
        ("lossy-cancel", "3,100", r#""cluster":{"task_fail":200},"workload":[{"at":5,"submit":{"tasks":12,"max_attempts":2}},{"at":40,"cancel":1},{"at":41,"submit":{"tasks":5}}],"faults":[{"at":300,"kind":"crash","node":"n1"},{"at":330,"kind":"recover","node":"n1"}],"horizon":1500}"#.into()),
    ];
    println!("| family | runs | invariant violations | H1 | H2 | H3 | H4 | reruns (mean) | runs with overlap | longest overlap | orphaned runs |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|");
    let int = |m: &Json, k: &str| m.get(k).and_then(Json::as_int).unwrap();
    for (family, conditions, rest) in families {
        let (jitter, loss) = conditions.split_once(',').unwrap();
        let (mut violations, mut h, mut reruns, mut overlap_runs, mut longest, mut orphans) =
            (0, [0; 4], 0, 0, 0, 0);
        for seed in 1..=20u64 {
            let text = HEAD
                .replace("SEED", &seed.to_string())
                .replace(
                    r#""jitter":0,"loss":0"#,
                    &format!(r#""jitter":{jitter},"loss":{loss}"#),
                )
                .replace(
                    r#""scenario":"probe""#,
                    &format!(r#""scenario":"{family}""#),
                )
                + &rest;
            let r = run(&scenario(&text)).unwrap();
            violations += r.report.violations();
            for (i, id) in [
                "h1-durable-on-disk",
                "h2-published-matches-record",
                "h3-acknowledged-survives-restart",
                "h4-no-orphans",
            ]
            .iter()
            .enumerate()
            {
                h[i] += usize::from(failing(&r.report, HYPOTHESIS).contains(id));
            }
            let m = &r.report.extra.as_ref().unwrap().measurements;
            reruns += int(m, "reruns");
            overlap_runs += usize::from(int(m, "overlapping_tasks") > 0);
            longest = longest.max(int(m, "longest_overlap_ticks"));
            orphans += int(m, "orphaned_runs");
        }
        println!(
            "| {family} | 20 | {violations} | {} | {} | {} | {} | {:.2} | {overlap_runs} | {longest} | {orphans} |",
            h[0], h[1], h[2], h[3], reruns as f64 / 20.0
        );
    }
}

// ---- versions (ADR-0053 E1) ----

#[test]
fn every_version_has_one_name_and_one_source_revision() {
    for v in Version::ALL {
        assert_eq!(Version::named(v.name()), Some(v));
        assert!(v.source().starts_with("computemesh@"));
    }
    assert_eq!(Version::named("computemesh-1.3.0-rc.8"), None);
    assert_eq!(Version::named("raft"), None);
    assert!(Version::V1_3_0Rc3
        .source()
        .contains("101532e42e9cbb011858aa4f836abb805122bd1b"));
}

#[test]
fn the_rc3_model_runs_the_batch_rules_of_1_2_1_under_its_own_name_and_source() {
    let old = with_seed(2, WORKER_CRASH);
    let new = scenario(
        &(HEAD
            .replace("SEED", "2")
            .replace("computemesh-1.2.1", "computemesh-1.3.0-rc.3")
            + WORKER_CRASH),
    );
    assert_eq!(old.version, Version::V1_2_1);
    assert_eq!(new.version, Version::V1_3_0Rc3);
    let (a, b) = (run(&old).unwrap(), run(&new).unwrap());
    // The same rules: the same trace, byte for byte, and the same checks.
    assert_eq!(a.trace_text, b.trace_text);
    assert_eq!(a.trace_sha256, b.trace_sha256);
    let mut ja = a.report.to_json();
    let mut jb = b.report.to_json();
    assert_eq!(jb.get("model").and_then(Json::as_str), Some(MODEL_RC3));
    assert_eq!(
        jb.get("model_source").and_then(Json::as_str),
        Some(MODEL_RC3_SOURCE)
    );
    assert_eq!(
        new.resolved().get("model").and_then(Json::as_str),
        Some("computemesh-1.3.0-rc.3")
    );
    for j in [&mut ja, &mut jb] {
        if let Json::Object(fields) = j {
            fields.retain(|(k, _)| k != "model" && k != "model_source");
        }
    }
    assert_eq!(ja, jb);
}

#[test]
fn a_model_name_that_is_no_computemesh_version_is_refused() {
    let text = HEAD
        .replace("SEED", "1")
        .replace("computemesh-1.2.1", "computemesh-1.3.0-rc.8")
        + WORKER_CRASH;
    let error = CmScenario::from_json(&Json::parse(&text).unwrap())
        .unwrap_err()
        .to_string();
    assert!(error.contains("not a ComputeMesh model"), "{error}");
}

// ---- the rc.4 to rc.9 rules (ADR-0056, ADR-0057, ADR-0060 to ADR-0062) ----

/// An attempt whose process never started.
const NEVER_STARTED: RunEnd = RunEnd {
    success: false,
    started: false,
    ran: 0,
};

fn scheduler(version: Version) -> Scheduler {
    Scheduler::with_seeds(1, 1).under(version.rules())
}

/// ADR-0060 F2, rc.4's `scheduler.rs` for services: a replica is never failed for losses, an exit restarts it after a
/// backoff counted as an attempt, a restored running replica counts a loss, and `restarts` is `Σ attempts + losses`.
#[test]
fn rc4_service_replicas_restart_and_count_every_restart() {
    let mut s = scheduler(Version::V1_3_0Rc4);
    s.restore_job(1, 1, 0, false, &[], Some(Service::replicas_only(1)))
        .unwrap();
    for loss in 1..=7u32 {
        s.add_worker(loss as u64, 1);
        let a = s.schedule(0);
        assert_eq!(a.len(), 1, "a lost replica is always placed again");
        s.remove_worker(loss as u64, 0);
        assert_eq!(s.job(1).unwrap().tasks[0].status, Status::Pending);
        assert_eq!(s.view(1).unwrap().restarts, loss);
    }
    s.add_worker(100, 1);
    let a = s.schedule(10).remove(0);
    assert_eq!(
        s.complete(100, 1, 0, a.lease, RunEnd::batch(false), 20),
        Completion::Accepted
    );
    assert_eq!(s.view(1).unwrap().restarts, 8, "an exit is a restart too");
    assert!(
        s.schedule(20).is_empty(),
        "the replica waits out its backoff"
    );
    assert_eq!(
        s.next_restart_due(),
        Some(20 + restart_backoff(0, MAX_BACKOFF_SECS))
    );
    assert_eq!(
        s.schedule(20 + restart_backoff(0, MAX_BACKOFF_SECS)).len(),
        1
    );

    let running = RestoredTask {
        slot: 0,
        status: Status::Running,
        attempts: 2,
        losses: 1,
        last: None,
    };
    let mut r = scheduler(Version::V1_3_0Rc4);
    r.restore_job(
        5,
        1,
        0,
        false,
        std::slice::from_ref(&running),
        Some(Service::replicas_only(1)),
    )
    .unwrap();
    assert_eq!(
        r.view(5).unwrap().restarts,
        4,
        "2 exits, 1 lost worker, 1 coordinator restart"
    );
    r.restore_job(6, 1, 3, false, &[running], None).unwrap();
    assert_eq!(
        r.job(6).unwrap().tasks[0].losses,
        1,
        "a batch task counts nothing"
    );
}

fn rc5_file(name: &str) -> CmScenario {
    let text = std::fs::read_to_string(format!(
        "{}/differential/rc5/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    scenario(&text)
}

fn verdict(report: &crate::scenario::InvariantReport, id: &str) -> (u64, usize) {
    let check = report
        .checks
        .iter()
        .find(|c| c.id == id)
        .unwrap_or_else(|| panic!("no {id}"));
    (check.observations, check.violations.len())
}

/// ADR-0061: a held dispatch whose start record failed to commit goes back to pending after `UNSTARTED_RETRY` and
/// counts nothing; one whose job was cancelled meanwhile is released; one whose lease moved on is stale.
#[test]
fn rc5_unstarted_dispatches_count_nothing() {
    use super::scheduler::Unstarted;
    let mut s = scheduler(Version::V1_3_0Rc5);
    s.restore_job(1, 2, 0, false, &[], Some(Service::replicas_only(2)))
        .unwrap();
    s.add_worker(10, 2);
    let a = s.schedule(0);
    assert_eq!(a.len(), 2);
    assert_eq!(
        s.unstarted(10, 1, a[0].slot, a[0].lease, true, 5),
        Unstarted::Retry
    );
    assert_eq!(s.job(1).unwrap().tasks[a[0].slot].status, Status::Pending);
    assert_eq!(
        s.view(1).unwrap().restarts,
        0,
        "nothing ran, nothing counts"
    );
    assert_eq!(s.next_restart_due(), Some(5 + super::UNSTARTED_RETRY));
    assert_eq!(
        s.unstarted(10, 1, a[0].slot, a[0].lease, true, 5),
        Unstarted::Stale,
        "the lease is no longer held"
    );
    assert_eq!(
        s.unstarted(10, 1, a[1].slot, a[1].lease, false, 5),
        Unstarted::Stale,
        "a committed start that is still current is not undone"
    );
    assert!(
        s.cancel(1).unwrap().1,
        "cancelling finishes the job at once"
    );
    assert_eq!(
        s.unstarted(10, 1, a[1].slot, a[1].lease, false, 6),
        Unstarted::Released { finished: false },
        "the held slot is released; the job had already finished"
    );
    assert_eq!(s.job(1).unwrap().held, 0);
    assert_eq!(s.view(1).unwrap().restarts, 0);
}

/// ADR-0061, the mutations: `s3b-restart-bound` is not vacuous. rc.4's dispatch (Assign first) under rc.5's
/// contract breaks the lower side on CM13-04's scenario; rc.4's exact contract under rc.5's dispatch breaks on the
/// overcount the rc.5 docs allow. The pins themselves hold.
#[test]
fn rc5_restart_bound_catches_cm13_04_and_allows_only_the_documented_overcount() {
    let before = rc5_file("service-coordinator-kill-before-commit");
    assert_eq!(
        verdict(&run(&before).unwrap().report, "s3b-restart-bound"),
        (1, 0)
    );
    assert_eq!(
        verdict(
            &run_rules(
                &before,
                Rules {
                    restart_contract: Some(Bound),
                    ..Version::V1_3_0Rc4.rules()
                }
            )
            .unwrap()
            .report,
            "s3b-restart-bound"
        ),
        (1, 1),
        "rc.4's dispatch undercounts: 2 starts, restarts 0"
    );
    let window = rc5_file("service-worker-kill-before-start");
    assert_eq!(
        verdict(&run(&window).unwrap().report, "s3b-restart-bound"),
        (1, 0)
    );
    assert_eq!(
        verdict(
            &run_rules(
                &window,
                Rules {
                    restart_contract: Some(Exact),
                    ..Version::V1_3_0Rc5.rules()
                }
            )
            .unwrap()
            .report,
            "s3-restart-accounting"
        ),
        (1, 1),
        "1 start, restarts 1: inside the bound, not the equality"
    );
    let committing = rc5_file("service-worker-kill-while-committing");
    assert_eq!(
        verdict(&run(&committing).unwrap().report, "s3b-restart-bound"),
        (1, 1),
        "a worker lost before the commit counts a restart rc.5's docs do not allow"
    );
}

fn rc6_file(name: &str) -> CmScenario {
    let text = std::fs::read_to_string(format!(
        "{}/differential/rc6/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    scenario(&text)
}

/// ADR-0056, rc.6's `scheduler.rs` (CM13-05): a service replica's dispatch is unsent until `mark_sent`; losing its
/// worker before then counts no loss, after it counts one. Batch tasks and untracked schedulers (every earlier pin)
/// count every loss, as before.
#[test]
fn rc6_a_worker_lost_before_the_assign_is_sent_counts_no_restart() {
    let mut s = scheduler(Version::V1_3_0Rc6);
    s.restore_job(1, 1, 0, false, &[], Some(Service::replicas_only(1)))
        .unwrap();
    s.add_worker(1, 1);
    s.add_worker(2, 1);
    let a = s.schedule(0).remove(0);
    s.remove_worker(a.worker, 0);
    assert_eq!(s.job(1).unwrap().tasks[0].status, Status::Pending);
    assert_eq!(s.view(1).unwrap().restarts, 0, "never sent, never ran");
    let b = s.schedule(0).remove(0);
    assert_ne!(b.worker, a.worker);
    s.mark_sent(b.lease);
    s.mark_sent(b.lease);
    s.mark_sent(999);
    s.remove_worker(b.worker, 0);
    assert_eq!(
        s.view(1).unwrap().restarts,
        1,
        "sent: the lost worker counts"
    );

    // rc.5 (nothing tracked): the same loss before the send counts.
    let mut r = scheduler(Version::V1_3_0Rc5);
    r.restore_job(1, 1, 0, false, &[], Some(Service::replicas_only(1)))
        .unwrap();
    r.add_worker(1, 1);
    let a = r.schedule(0).remove(0);
    r.remove_worker(a.worker, 0);
    assert_eq!(r.view(1).unwrap().restarts, 1, "rc.5 counts it");

    // A batch task is never held, so it is never unsent.
    let mut t = scheduler(Version::V1_3_0Rc6);
    t.restore_job(1, 1, 3, false, &[], None).unwrap();
    t.add_worker(1, 1);
    t.schedule(0);
    t.remove_worker(1, 0);
    assert_eq!(t.job(1).unwrap().tasks[0].losses, 1);
}

/// ADR-0056, the mutation: on the scenario that reproduced CM13-05 on rc.5, rc.5's counting (a loss for an unsent
/// replica) breaks `s3b-restart-bound` and rc.6's holds. rc.6 still allows the documented overcount (a worker lost
/// after the `Assign` was sent, before the spawn) and still catches CM13-04 if the held dispatch is removed.
#[test]
fn rc6_restart_bound_holds_where_rc5_counting_breaks_it() {
    let committing = rc6_file("service-worker-kill-while-committing");
    assert_eq!(
        verdict(&run(&committing).unwrap().report, "s3b-restart-bound"),
        (1, 0),
        "rc.6: the replica never sent to the lost worker counts nothing"
    );
    assert_eq!(
        verdict(
            &run_rules(&committing, Version::V1_3_0Rc5.rules())
                .unwrap()
                .report,
            "s3b-restart-bound"
        ),
        (1, 1),
        "rc.5's counting on the same run: 1 start, restarts 1, k 0"
    );
    let window = rc6_file("service-worker-kill-before-start");
    assert_eq!(
        verdict(&run(&window).unwrap().report, "s3b-restart-bound"),
        (1, 0),
        "a worker lost after the send still counts, inside k"
    );
    let before = rc6_file("service-coordinator-kill-before-commit");
    assert_eq!(
        verdict(&run(&before).unwrap().report, "s3b-restart-bound"),
        (1, 0)
    );
    assert_eq!(
        verdict(
            &run_rules(
                &before,
                Rules {
                    start_held: false,
                    ..Version::V1_3_0Rc6.rules()
                }
            )
            .unwrap()
            .report,
            "s3b-restart-bound"
        ),
        (1, 1),
        "without the held dispatch, CM13-04 is back"
    );
}

fn rc7_file(name: &str) -> CmScenario {
    let text = std::fs::read_to_string(format!(
        "{}/differential/rc7/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    scenario(&text)
}

fn measured(report: &crate::scenario::InvariantReport, name: &str) -> i128 {
    let extra = report
        .extra
        .as_ref()
        .expect("a ComputeMesh report has measurements");
    match extra.measurements.get(name) {
        Some(Json::Int(n)) => *n,
        other => panic!("{name}: {other:?}"),
    }
}

/// ADR-0057, rc.7's `scheduler.rs` (CM13-06): a service replica's attempt that never started counts no restart but
/// backs off like a quick exit; one that started counts, as does every rc.6 completion. Batch tasks are unchanged.
#[test]
fn rc7_a_replica_attempt_that_never_started_counts_no_restart() {
    let mut s = scheduler(Version::V1_3_0Rc7);
    s.restore_job(1, 1, 0, false, &[], Some(Service::replicas_only(1)))
        .unwrap();
    s.add_worker(1, 1);
    let a = s.schedule(0).remove(0);
    assert_eq!(
        s.complete(1, 1, 0, a.lease, NEVER_STARTED, 0),
        Completion::Accepted
    );
    assert_eq!(s.view(1).unwrap().restarts, 0, "never started");
    assert_eq!(s.job(1).unwrap().tasks[0].status, Status::Pending);
    assert!(s.schedule(0).is_empty(), "it waits out its backoff");
    let b = s.schedule(1000).remove(0);
    assert_eq!(
        s.complete(1, 1, 0, b.lease, RunEnd::batch(false), 1000),
        Completion::Accepted
    );
    assert_eq!(s.view(1).unwrap().restarts, 1, "a started run counts");

    // A batch task: a failed start is a failed attempt, whatever `counts` says (the flag is the coordinator's
    // choice for services only, but the scheduler must not lose a batch attempt either way).
    let mut b = scheduler(Version::V1_3_0Rc7);
    b.restore_job(1, 1, 2, false, &[], None).unwrap();
    b.add_worker(1, 1);
    let t = b.schedule(0).remove(0);
    b.complete(1, 1, 0, t.lease, NEVER_STARTED, 0);
    assert_eq!(b.job(1).unwrap().tasks[0].attempts, 1);
}

/// ADR-0057's scenario under rc.7 and under rc.6's counting. Each failed try reached a running worker and was
/// answered, so it is not in the bound's k (lost between commit and spawn): rc.7 counts nothing and holds the bound;
/// rc.6's counting reports a restart per failed try with 1 start and k 0, outside the bound (the verifier's F-1).
#[test]
fn rc7_pre_start_failures_count_nothing_where_rc6_counting_breaks_the_bound() {
    let file = rc7_file("service-start-fails");
    let rc7 = run(&file).unwrap().report;
    assert_eq!(verdict(&rc7, "s3b-restart-bound"), (1, 0));
    for (name, value) in [
        ("replica_starts", 1),
        ("service_restarts", 0),
        ("unstarted_dispatches", 0),
        ("not_started_attempts", 4),
        ("replica_starts_while_failing", 0),
        ("service_restarts_while_failing", 0),
    ] {
        assert_eq!(measured(&rc7, name), value, "rc.7 {name}");
    }
    let rc6 = run_rules(&file, Version::V1_3_0Rc6.rules()).unwrap().report;
    assert_eq!(
        verdict(&rc6, "s3b-restart-bound"),
        (1, 1),
        "restarts 4 > starts 1 - 1 + k 0"
    );
    assert_eq!(
        measured(&rc6, "service_restarts"),
        4,
        "rc.6 counts each try"
    );
    assert_eq!(measured(&rc6, "service_restarts_while_failing"), 4);
    assert_eq!(measured(&rc6, "unstarted_dispatches"), 0);
    // Without the fault the pins agree, and the while-failing measurements are not reported.
    let mut plain = file.clone();
    plain.config.start_fails_until = 0;
    let (a, b) = (
        run(&plain).unwrap().report,
        run_rules(&plain, Version::V1_3_0Rc6.rules())
            .unwrap()
            .report,
    );
    assert_eq!(verdict(&a, "s3b-restart-bound"), (1, 0));
    assert_eq!(verdict(&b, "s3b-restart-bound"), (1, 0));
    assert_eq!(measured(&a, "service_restarts"), 0);
    assert_eq!(measured(&b, "service_restarts"), 0);
    let extra = a.extra.as_ref().unwrap();
    assert!(extra.measurements.get("not_started_attempts").is_none());
}

fn rc9_file(name: &str) -> CmScenario {
    let text = std::fs::read_to_string(format!(
        "{}/differential/rc9/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    scenario(&text)
}

/// ADR-0062, rc.9's bound for one replica: `starts - 1 ..= starts - 1 + k` while its latest start runs, one more
/// while a restart is due; nothing is owed by a replica that never started.
#[test]
fn rc9_bound_of_one_replica_has_two_levels() {
    use super::restart_check::Replica;
    let bound = |starts, due, k| Replica { starts, due, k }.bound();
    assert_eq!(bound(3, false, 0), (2, 2));
    assert_eq!(bound(3, true, 0), (2, 3), "the doc's example: 3 starts, 3");
    assert_eq!(bound(1, false, 1), (0, 1));
    assert_eq!(bound(1, true, 1), (0, 2));
    assert_eq!(bound(0, true, 0), (0, 0), "never started, nothing lost");
    assert_eq!(bound(0, false, 1), (0, 1), "its first dispatch was lost");
}

/// ADR-0062: the state rc.9 documents and `s3b-restart-bound` never judged. One replica stopped in its backoff is one
/// ahead, two are two ahead, and a replica stopped while it runs is not ahead at all.
#[test]
fn rc9_a_service_stopped_in_the_gap_is_judged_per_replica() {
    for (name, starts, restarts) in [
        ("service-stop-during-backoff", 3, 3),
        ("service-two-replicas-backoff", 6, 6),
        ("service-stop-while-running", 3, 2),
    ] {
        let file = rc9_file(name);
        let report = run(&file).unwrap().report;
        assert_eq!(verdict(&report, "s3c-restart-bound"), (1, 0), "{name}");
        assert_eq!(measured(&report, "replica_starts"), starts, "{name}");
        assert_eq!(measured(&report, "service_restarts"), restarts, "{name}");
        assert_eq!(measured(&report, "unstarted_dispatches"), 0, "{name}");
        let old = run_rules(&file, Version::V1_3_0Rc7.rules()).unwrap().report;
        assert_eq!(
            verdict(&old, "s3b-restart-bound"),
            (0, 0),
            "{name}: the rc.5 to rc.7 check does not judge a stopped service"
        );
    }
}

/// ADR-0062, the mutations: each earlier defect, put back under rc.9's contract, breaks `s3c-restart-bound`, so its
/// extra level hides none of them.
#[test]
fn rc9_bound_still_catches_every_earlier_defect() {
    for (name, start_held, unsent_uncounted, unstarted_uncounted, defect) in [
        (
            "service-coordinator-kill-before-commit",
            false,
            true,
            true,
            "CM13-04: 2 starts, restarts 0",
        ),
        (
            "service-worker-kill-while-committing",
            true,
            false,
            true,
            "CM13-05: 1 start, restarts 1, k 0",
        ),
        (
            "service-start-fails",
            true,
            true,
            false,
            "CM13-06: 1 start, restarts 4, k 0",
        ),
    ] {
        let file = rc9_file(name);
        assert_eq!(
            verdict(&run(&file).unwrap().report, "s3c-restart-bound"),
            (1, 0),
            "{name}"
        );
        let broken = run_rules(
            &file,
            Rules {
                start_held,
                unsent_uncounted,
                unstarted_uncounted,
                ..Version::V1_3_0Rc9.rules()
            },
        )
        .unwrap()
        .report;
        assert_eq!(verdict(&broken, "s3c-restart-bound"), (1, 1), "{defect}");
    }
    // CM13-06 with the service still failing at the end, so a restart is due: a try that never started is not a
    // start, and the looser level does not excuse it.
    let mut failing = rc9_file("service-start-fails");
    failing.config.start_fails_until = failing.horizon + 1;
    assert_eq!(
        verdict(&run(&failing).unwrap().report, "s3c-restart-bound"),
        (1, 0)
    );
    let broken = run_rules(
        &failing,
        Rules {
            unstarted_uncounted: false,
            ..Version::V1_3_0Rc9.rules()
        },
    )
    .unwrap()
    .report;
    assert_eq!(verdict(&broken, "s3c-restart-bound"), (1, 1));
}

/// ADR-0063 section 1: the version table, row by row. Each version is the one before it with the changes named here;
/// a cell that moves changes what a recorded name means.
#[test]
fn the_rule_table_is_the_one_the_adrs_record() {
    use super::restart_check::RestartContract::DueBound;
    use super::version::{Reading, RunTimed};
    let r = |v: Version| v.rules();
    let v121 = Rules {
        services: None,
        restarts_count_losses: false,
        start_recorded: false,
        start_held: false,
        unsent_uncounted: false,
        unstarted_uncounted: false,
        run_timed: RunTimed::AtWorker,
        s1_at_restarts: false,
        restart_contract: None,
        exit_code: false,
        held_start_rechecked: false,
        replica_starts_only: false,
        service_checks_revised: false,
        disk_holds: false,
        i7_across_restarts: false,
        s5_counts_first_report: false,
        lost_cancel_undone: false,
        s1_owes_undone_stops: false,
        unstarted_stored_pending: false,
        saves_retried: false,
        epoch_synced: false,
        retries_elsewhere: false,
        idle_to_the_tick: false,
    };
    let rc3 = Rules {
        services: Some(Reading::Endpoints),
        ..v121
    };
    let rc4 = Rules {
        services: Some(Reading::Restarts),
        restarts_count_losses: true,
        start_recorded: true,
        run_timed: RunTimed::SinceDispatch,
        restart_contract: Some(Exact),
        exit_code: true,
        ..rc3
    };
    let rc5 = Rules {
        start_held: true,
        restart_contract: Some(Bound),
        ..rc4
    };
    let rc6 = Rules {
        unsent_uncounted: true,
        ..rc5
    };
    let rc7 = Rules {
        unstarted_uncounted: true,
        ..rc6
    };
    assert_eq!(r(Version::V1_2_1), v121);
    assert_eq!(r(Version::V1_3_0Rc3), rc3);
    assert_eq!(
        r(Version::V1_3_0Rc3M2),
        Rules {
            s1_at_restarts: true,
            ..rc3
        }
    );
    assert_eq!(r(Version::V1_3_0Rc4), rc4);
    assert_eq!(r(Version::V1_3_0Rc5), rc5);
    assert_eq!(r(Version::V1_3_0Rc6), rc6);
    assert_eq!(r(Version::V1_3_0Rc7), rc7);
    let rc9 = Rules {
        restart_contract: Some(DueBound),
        ..rc7
    };
    assert_eq!(r(Version::V1_3_0Rc9), rc9);
    let rc9_m2 = Rules {
        services: Some(Reading::Endpoints),
        run_timed: RunTimed::AtWorker,
        s1_at_restarts: true,
        held_start_rechecked: true,
        replica_starts_only: true,
        service_checks_revised: true,
        ..rc9
    };
    assert_eq!(r(Version::V1_3_0Rc9M2), rc9_m2);
    let v130 = Rules {
        disk_holds: true,
        ..rc9_m2
    };
    assert_eq!(r(Version::V1_3_0), v130);
    let v130_m2 = Rules {
        i7_across_restarts: true,
        ..v130
    };
    assert_eq!(r(Version::V1_3_0M2), v130_m2);
    let v130_m3 = Rules {
        s5_counts_first_report: true,
        ..v130_m2
    };
    assert_eq!(r(Version::V1_3_0M3), v130_m3);
    let v170 = Rules {
        lost_cancel_undone: true,
        s1_owes_undone_stops: true,
        unstarted_stored_pending: true,
        saves_retried: true,
        epoch_synced: true,
        retries_elsewhere: true,
        idle_to_the_tick: true,
        ..v130_m3
    };
    assert_eq!(r(Version::V1_7_0), v170);
}
