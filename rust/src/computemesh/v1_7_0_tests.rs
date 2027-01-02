//! `computemesh-1.7.0` (ADR-0078): the repair of finding C1-1, and what else of the released 1.7.0 the model follows.
//! Each rule is shown by a schedule that goes differently without it. Every run is a simulated result.

use super::disk::{Disk, Op};
use super::scenario::{run, run_rules, CmRun, CmScenario};
use super::scheduler::Scheduler;
use super::{Completion, Note, RunEnd, Service, Status, Version, RETRY_WAIT};
use crate::network::TraceEvent;
use crate::scenario::report::INVARIANT;
use crate::simulation::SplitMix64;
use std::fs;

const V: Version = Version::V1_7_0;
const BEFORE: Version = Version::V1_3_0M3;
const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/differential");

fn file(name: &str, version: Version) -> CmScenario {
    let text = fs::read_to_string(format!("{DIR}/1.7.0/{name}.json")).unwrap();
    CmScenario::read_as(&text, version).unwrap()
}

/// One worker with two slots, and the given workload and faults.
fn scenario(workload: &str, faults: &str, version: Version) -> CmScenario {
    let text = format!(
        r#"{{"schema":"chronos-scenario/1","name":"saved","model":"computemesh-1.7.0","scenario":"saved","seed":1,
        "conditions":{{"jitter":0,"loss":0}},"cluster":{{"workers":1,"slots":2}},"horizon":400,
        "workload":[{workload}],"faults":[{faults}]}}"#
    );
    CmScenario::read_as(&text, version).unwrap()
}

fn hold(from: i64, to: i64) -> String {
    format!(r#"{{"at":{from},"kind":"commit-hold"}},{{"at":{to},"kind":"commit-release"}}"#)
}

fn notes(run: &CmRun) -> impl Iterator<Item = (i64, &Note)> {
    run.network.trace().iter().filter_map(|e| match e {
        TraceEvent::Observed(t, _, n) => Some((t.ticks() as i64, n)),
        _ => None,
    })
}

fn failures(run: &CmRun) -> Vec<&'static str> {
    let checks = run.report.checks.iter();
    let failed = checks.filter(|c| c.kind == INVARIANT && !c.violations.is_empty());
    failed.map(|c| c.id).collect()
}

/// What the persister did from tick `from` on.
fn persister(r: &CmRun, from: i64) -> Vec<String> {
    let of = |(t, n): (i64, &Note)| match n {
        Note::CommitBlocked { batches, alone } => {
            Some(format!("{t} waits {batches} alone={alone}"))
        }
        Note::Committed {
            lost,
            cancels,
            tasks,
            finishes,
            ..
        } => Some(format!(
            "{t} commit lost={lost} cancels={cancels:?} finishes={finishes:?} tasks={tasks}"
        )),
        Note::Kept { batches } => Some(format!("{t} unsaved {batches}")),
        Note::CancelFailed { .. } => Some(format!("{t} the cancel failed")),
        _ => None,
    };
    notes(r)
        .filter(|(t, _)| *t >= from)
        .filter_map(of)
        .collect()
}

fn starts(r: &CmRun) -> Vec<i64> {
    let started = |(t, n): (i64, &Note)| matches!(n, Note::ReplicaStarted { .. }).then_some(t);
    notes(r).filter_map(started).collect()
}

/// C1-1 in every form the campaign uses: what 1.3.0 does, and what 1.7.0 does.
#[test]
fn a_stop_that_was_never_saved_is_undone_by_a_restart() {
    // (scenario, s1 fails on 1.3.0, starts on 1.7.0)
    for (name, broken, runs) in [
        ("service-stop-not-saved", true, 2),
        ("service-stop-not-saved-short-hold", false, 2),
        ("service-stop-not-saved-killed-while-held", false, 2),
        ("service-stop-not-saved-two-replicas", true, 4),
        ("service-stop-not-saved-again-in-time", false, 1),
        ("service-stop-not-saved-again-after-restart", true, 2),
        ("service-stop-not-saved-second-restart", true, 3),
        ("service-stop-not-saved-during-backoff", false, 4),
        ("service-stop-not-saved-before-its-start", false, 1),
    ] {
        let now = run(&file(name, V)).unwrap();
        assert_eq!(failures(&now), [] as [&str; 0], "{name}");
        assert_eq!(starts(&now).len(), runs, "{name}");
        let then = run(&file(name, BEFORE)).unwrap();
        let expected: &[&str] = if broken {
            &["s1-replicas-stay-up"]
        } else {
            &[]
        };
        assert_eq!(failures(&then), expected, "{name}");
    }
}

/// Where neither the disk is held nor a coordinator goes silent, the two versions do the same.
#[test]
fn it_differs_from_1_3_0_only_where_the_source_does() {
    let mut differ = Vec::new();
    let mut compared = 0;
    for entry in fs::read_dir(format!("{DIR}/1.3.0")).unwrap() {
        let path = entry.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
        if !text.contains("chronos-scenario/1") || !text.contains(r#""computemesh-1.3.0""#) {
            continue;
        }
        let of = |version| {
            let r = run(&CmScenario::read_as(&text, version).unwrap()).unwrap();
            notes(&r)
                .map(|(t, n)| format!("{t} {n}"))
                .collect::<Vec<_>>()
        };
        if of(V) != of(BEFORE) {
            differ.push(name);
        }
        compared += 1;
    }
    differ.sort();
    assert_eq!(compared, 23);
    assert_eq!(
        differ,
        [
            "replica-stale-report", // the worker leaves at 20 s, not at the next heartbeat
            "replica-unhealthy-commit-held", // one wait for the held disk instead of two
            "service-stop-not-saved", // both, and the repair
        ]
    );
}

/// The campaign's copies of the 1.3.0 scenarios change the model's name and nothing else.
#[test]
fn the_old_scenarios_are_taken_over_unchanged() {
    let mut old = 0;
    for entry in fs::read_dir(format!("{DIR}/1.7.0")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        let Ok(before) = fs::read_to_string(format!("{DIR}/1.3.0/{name}")) else {
            assert!(name.starts_with("service-stop-not-saved-"), "{name}");
            continue;
        };
        let model = |v: &str| format!(r#""model": "computemesh-{v}""#);
        let now = fs::read_to_string(&path).unwrap();
        assert_eq!(now, before.replace(&model("1.3.0"), &model("1.7.0")));
        old += 1;
    }
    assert_eq!(old, 23);
}

/// `persist.rs`: a request is told after one wait that the disk refuses it; a change that already happened is tried
/// again every second.
#[test]
fn a_held_disk_fails_a_stop_after_one_wait_and_keeps_its_result() {
    let r = run(&file("service-stop-not-saved", V)).unwrap();
    let until: Vec<String> = persister(&r, 60).into_iter().take(8).collect();
    assert_eq!(
        until,
        [
            "61 waits 1 alone=false",
            "81 commit lost=1 cancels=[] finishes=[] tasks=0",
            "81 the cancel failed",
            "81 unsaved 0",
            "82 waits 1 alone=false",
            "102 unsaved 1",
            "106 commit lost=0 cancels=[] finishes=[] tasks=1",
            "151 commit lost=0 cancels=[] finishes=[] tasks=1",
        ]
    );
}

/// A repeated stop is saved together with a new finish mark (`FinishMarks::check_cancel`), after what was unsaved.
#[test]
fn a_repeated_stop_is_saved_with_its_finish_mark() {
    let r = run(&file("service-stop-not-saved-again-in-time", V)).unwrap();
    let restored = notes(&r).find_map(|(_, n)| match n {
        Note::RestoredJob {
            cancelled,
            finished,
            ..
        } => Some((*cancelled, *finished)),
        _ => None,
    });
    assert_eq!(restored, Some((true, true)));
}

/// With 40% of the batches failing for reasons of their own, changes are kept and saved by a later round, and no check
/// fails.
#[test]
fn a_change_whose_save_fails_is_saved_later_and_breaks_nothing() {
    let mut s = scenario(
        r#"{"at":5,"service":{"replicas":2}},{"at":60,"cancel":1}"#,
        "",
        V,
    );
    s.config.batch_fail = 0;
    let quiet = run(&s).unwrap();
    assert_eq!(failures(&quiet), [] as [&str; 0]);
    // Seeds differ in which batches fail; over all of them both outcomes are seen.
    let (mut kept, mut saved_after) = (0, 0);
    for seed in 1..=200 {
        s.seed = seed;
        s.config.batch_fail = 400;
        let r = run(&s).unwrap();
        assert_eq!(failures(&r), [] as [&str; 0], "seed {seed}");
        let mut unsaved = false;
        for (_, n) in notes(&r) {
            match n {
                Note::Kept { batches } => {
                    kept += usize::from(*batches > 0);
                    unsaved = *batches > 0;
                }
                // There is one job, so what was kept is written before or with this.
                Note::Committed { tasks, .. } if *tasks > 0 && unsaved => {
                    saved_after += 1;
                    unsaved = false;
                }
                _ => continue,
            }
        }
    }
    assert!(kept > 50, "{kept}");
    assert!(saved_after > 10, "{saved_after}");
}

/// `Writer::write_each`: nothing later of a job is written before an earlier change of it. So when a job's finish mark is
/// written, every result of it is. Without that rule this test fails.
#[test]
fn a_finish_mark_never_overtakes_a_result() {
    let mut s = scenario(r#"{"at":5,"submit":{"tasks":2}}"#, "", V);
    (s.config.task_min, s.config.task_max) = (20, 22);
    s.config.batch_fail = 400;
    let (mut marks, mut waited) = (0, 0);
    for seed in 0..400 {
        s.seed = seed;
        let (mut written, mut unsaved) = (0, false);
        for (t, n) in notes(&run(&s).unwrap()) {
            match n {
                Note::Kept { batches } => unsaved |= *batches > 0,
                Note::Committed {
                    tasks, finishes, ..
                } => {
                    written += tasks;
                    if !finishes.is_empty() {
                        // Two results; the start of a batch task is not stored.
                        assert_eq!(written, 2, "seed {seed}, t={t}");
                        marks += 1;
                        waited += usize::from(unsaved);
                    }
                }
                _ => continue,
            }
        }
    }
    assert!(marks > 200, "{marks}");
    assert!(waited > 50, "{waited}");
}

/// Random schedules of services, batch jobs, stops, exits, held disks, failing commits and coordinator restarts.
#[test]
fn no_invariant_fails_under_random_stops_holds_and_restarts() {
    let mut stream = SplitMix64::stream(78, &[1]);
    let mut draw = |low: i64, high: i64| low + stream.next_bounded(high - low).unwrap();
    let (mut before, mut lost_stops) = (0, 0);
    for seed in 0..600 {
        let (stop, from) = (draw(40, 120), draw(20, 110));
        let to = from + draw(2, 80);
        let (crash, second) = (to.max(stop) + draw(1, 60), draw(0, 2) == 1);
        let work = format!(
            r#"{{"at":5,"service":{{"replicas":{}}}}},{{"at":15,"submit":{{"tasks":{}}}}},{{"at":{},"exit":{{"job":1,"slot":0}}}},{{"at":{stop},"cancel":1}},{{"at":{},"cancel":2}}"#,
            draw(1, 4),
            draw(1, 4),
            draw(20, 40),
            draw(stop, 130),
        );
        let kill = |at: i64| {
            format!(
                r#",{{"at":{at},"kind":"crash","node":"n1"}},{{"at":{},"kind":"recover","node":"n1"}}"#,
                at + 10
            )
        };
        let mut faults = hold(from, to) + &kill(crash);
        if second {
            faults += &kill(crash + 60);
        }
        let of = |version| {
            let mut s = scenario(&work, &faults, version);
            s.seed = seed;
            s.config.batch_fail = if seed % 3 == 0 { 200 } else { 0 };
            run(&s).unwrap()
        };
        let r = of(V);
        assert_eq!(
            failures(&r),
            [] as [&str; 0],
            "seed {seed}: {work} {faults}"
        );
        lost_stops += usize::from(notes(&r).any(|(_, n)| matches!(n, Note::CancelFailed { .. })));
        before += usize::from(!failures(&of(BEFORE)).is_empty());
    }
    // The same schedules reach the unrepaired fault, so the search can see it.
    assert!(lost_stops > 100, "{lost_stops}");
    assert!(before > 5, "{before}");
}

/// Without the repair, and with a repair that restores the replica and then forgets it, s1 fails.
#[test]
fn s1_fails_without_the_repair() {
    for name in [
        "service-stop-not-saved",
        "service-stop-not-saved-two-replicas",
    ] {
        let mut rules = V.rules();
        rules.lost_cancel_undone = false;
        let r = run_rules(&file(name, V), rules).unwrap();
        assert_eq!(failures(&r), ["s1-replicas-stay-up"], "{name}");
    }
}

/// A dispatch that the stop undid before its process started is stored as pending: the replica's first start after the
/// restart counts nothing.
#[test]
fn an_unstarted_replica_counts_no_restart() {
    let held = "service-stop-not-saved-before-its-start";
    let reported = |r: &CmRun| {
        let last = notes(r).filter_map(|(_, n)| match n {
            Note::ServiceView { restarts, .. } => Some(*restarts),
            _ => None,
        });
        last.last().unwrap()
    };
    assert_eq!(reported(&run(&file(held, V)).unwrap()), 0);
}

fn disk(cancelled: bool, finished: bool) -> Disk {
    let mut disk = Disk::new(true, 1000);
    let insert = Op::InsertJob {
        id: 1,
        tasks: 2,
        max_attempts: 1,
        service: None,
    };
    let mut ops = vec![
        insert,
        Op::Task {
            job: 1,
            slot: 0,
            status: Status::Cancelled,
            attempts: 0,
            losses: 0,
            last: None,
        },
    ];
    ops.extend(cancelled.then_some(Op::MarkCancelled(1)));
    ops.extend(finished.then_some(Op::MarkFinished(1)));
    disk.commit(ops);
    disk
}

/// `persist::restored_status`, all four cases, and the rule off.
#[test]
fn a_cancelled_task_runs_again_only_without_a_cancel_or_a_finish_mark() {
    use Status::{Cancelled, Pending, Running};
    let (new, old) = (V.rules(), BEFORE.rules());
    for (cancelled, finished, status, shown) in [
        (false, false, Running, vec![Pending, Pending]),
        (true, false, Cancelled, vec![Cancelled, Cancelled]),
        (false, true, Cancelled, vec![Cancelled, Pending]),
        (true, true, Cancelled, vec![Cancelled, Cancelled]),
    ] {
        let image = disk(cancelled, finished).image();
        let row = &image.jobs[&1];
        assert_eq!(row.restored(&new)[0].status, status);
        assert_eq!(row.statuses(&new), shown);
        assert_eq!(row.restored(&old)[0].status, Cancelled);
    }
}

// ---- where a failed batch task is tried again (`scheduler::place`) ----

fn scheduler(slots: &[u32]) -> Scheduler {
    let mut s = Scheduler::with_seeds(1, 1).under(V.rules());
    for (i, slots) in slots.iter().enumerate() {
        s.add_worker(i as u64 + 1, *slots);
    }
    s
}

fn submit(s: &mut Scheduler, job: u64, tasks: usize) {
    s.restore_job(job, tasks, 5, false, &[], None).unwrap();
}

fn fail(s: &mut Scheduler, worker: u64, slot: usize, lease: u64, now: i64) {
    let end = RunEnd {
        started: true,
        success: false,
        ran: 10,
    };
    assert_eq!(
        s.complete(worker, 1, slot, lease, end, now),
        Completion::Accepted
    );
}

#[test]
fn a_failed_task_goes_to_a_worker_it_has_not_failed_on() {
    let mut s = scheduler(&[4, 1]);
    submit(&mut s, 1, 1);
    let first = s.schedule(0).remove(0);
    assert_eq!(first.worker, 1); // the most free slots
    fail(&mut s, 1, 0, first.lease, 1);
    let second = s.schedule(1).remove(0);
    assert_eq!(second.worker, 2);
    // It has failed on both, so the most free slots decide again.
    fail(&mut s, 2, 0, second.lease, 2);
    assert_eq!(s.schedule(2).remove(0).worker, 1);
}

#[test]
fn a_retry_waits_for_a_busy_worker_but_not_for_ever() {
    let mut s = scheduler(&[4, 1]);
    submit(&mut s, 1, 2);
    let placed = s.schedule(0);
    let (a, b) = (&placed[0], &placed[1]);
    assert_eq!((a.worker, b.worker), (1, 1));
    // Worker 2 is taken by another job.
    submit(&mut s, 2, 3);
    let others = s.schedule(0);
    assert!(others.iter().any(|o| o.worker == 2));
    fail(&mut s, 1, a.slot, a.lease, 10);
    assert!(s.schedule(10).is_empty(), "it waits for worker 2");
    assert!(!s.retry_overdue(10 + RETRY_WAIT - 1));
    assert!(s.retry_overdue(10 + RETRY_WAIT));
    assert_eq!(s.schedule(10 + RETRY_WAIT).remove(0).worker, 1);
}

/// What a service holds never ends, so a retry does not wait for it.
#[test]
fn a_retry_does_not_wait_for_a_worker_that_a_service_fills() {
    let mut s = scheduler(&[1, 1]);
    s.restore_job(3, 1, 0, false, &[], Some(Service::replicas_only(1)))
        .unwrap();
    let service = s.schedule(0).remove(0);
    submit(&mut s, 1, 1);
    let first = s.schedule(0).remove(0);
    assert_ne!(first.worker, service.worker);
    fail(&mut s, first.worker, 0, first.lease, 1);
    assert_eq!(s.schedule(1).remove(0).worker, first.worker);
}

/// The corpus entry C1-1 runs 1.3.0's file on this model too. That says something only if the schedule comes to the code
/// that was repaired: the stop fails, and the coordinator finds the replica stored as cancelled in a service that is not.
#[test]
fn the_fixed_side_of_the_corpus_entry_uses_the_repair() {
    let text = fs::read_to_string(format!("{DIR}/1.3.0/service-stop-not-saved.json")).unwrap();
    let ran = |version| run(&CmScenario::read_as(&text, version).unwrap()).unwrap();
    let (old, new) = (ran(Version::V1_3_0), ran(V));
    let failed = |r: &CmRun| notes(r).any(|(_, n)| matches!(n, Note::CancelFailed { .. }));
    assert!(failed(&old) && failed(&new));
    assert_eq!(starts(&old).len(), 1);
    assert_eq!(starts(&new).len(), 2);
    let found = |r: &CmRun| {
        let restored = notes(r).find(|(_, n)| matches!(n, Note::RestoredJob { .. }));
        restored.unwrap().1.to_string()
    };
    assert!(found(&old).contains("cancelled=false, finished=false, statuses=C"));
    assert!(found(&new).contains("cancelled=false, finished=false, statuses=P"));
}
