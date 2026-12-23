//! `computemesh-1.3.0-rc.9+m2` (ADR-0064): rc.9's rules with the checks s1 to s6. Each correction it makes is shown
//! to matter by undoing it, and on rc.9's own scenario files it must agree with `computemesh-1.3.0-rc.9` in everything
//! both report. `service_tests` breaks s1 to s6 under this name too. Every run is a simulated result.

use super::outcome::outcome;
use super::scenario::{run, run_rules, CmRun, CmScenario};
use super::{service_check, ComputeMesh, Note, Rules, Version, HOUSEKEEPING, UNSTARTED_RETRY};
use crate::core::SimTime;
use crate::differential::ModelRun;
use crate::network::TraceEvent;
use crate::scenario::report::{Check, InvariantReport as Report, INVARIANT};

const M2: Version = Version::V1_3_0Rc9M2;
/// The service files of rc.9's campaign (EXP-0063).
const RC9_FILES: [&str; 12] = [
    "service-commit-fails",
    "service-coordinator-kill-after-commit",
    "service-coordinator-kill-before-commit",
    "service-coordinator-kill-before-start",
    "service-replica-exit",
    "service-start-fails",
    "service-stop-during-backoff",
    "service-stop-while-running",
    "service-two-replicas-backoff",
    "service-worker-kill-before-start",
    "service-worker-kill-while-committing",
    "service-worker-kill",
];

fn text(path: &str) -> String {
    std::fs::read_to_string(format!("{}/{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// One replica with a health check, on one worker; the first start is submitted at tick 5.
fn one_replica(commit: i64, cancel: i64) -> CmScenario {
    let text = format!(
        r#"{{"schema":"chronos-scenario/1","name":"stopped","model":"computemesh-1.3.0-rc.9+m2","scenario":"stopped",
        "seed":1,"conditions":{{"jitter":0,"loss":0}},"cluster":{{"workers":1,"slots":2,"commit":{commit}}},"horizon":400,
        "workload":[{{"at":5,"service":{{"replicas":1,"health":{{"interval":1,"threshold":3,"start_period":2}}}}}},
        {{"at":{cancel},"cancel":1}}],"faults":[]}}"#
    );
    CmScenario::read_as(&text, M2).unwrap()
}

fn check<'a>(report: &'a Report, id: &str) -> &'a Check {
    let found = report.checks.iter().find(|c| c.id == id);
    found.unwrap_or_else(|| panic!("no {id}"))
}

/// Exercised and not violated.
fn holds(report: &Report, id: &str) -> bool {
    let c = check(report, id);
    c.observations > 0 && c.violations.is_empty()
}

/// The invariants that fail. A hypothesis such as h4 may fail: the rc.9 name predicts the same.
fn failures(report: &Report) -> Vec<&'static str> {
    let failed = report.checks.iter();
    let failed = failed.filter(|c| c.kind == INVARIANT && !c.violations.is_empty());
    failed.map(|c| c.id).collect()
}

fn notes(run: &CmRun) -> impl Iterator<Item = (i64, &Note)> {
    run.network.trace().iter().filter_map(|e| match e {
        TraceEvent::Observed(t, _, n) => Some((t.ticks() as i64, n)),
        _ => None,
    })
}

fn starts(run: &CmRun) -> usize {
    let started = |n: &Note| matches!(n, Note::ReplicaStarted { .. });
    notes(run).filter(|(_, n)| started(n)).count()
}

/// The model error of the rc.5 to rc.9 rows: a service stopped while its start is held was started anyway. The
/// corrected rule releases the start; without it s6 fails, while everything the rc.9 name reports still holds.
#[test]
fn a_service_stopped_while_its_start_is_held_is_never_started() {
    let s = one_replica(8, 20);
    let r = run(&s).unwrap();
    let cancelled = notes(&r).position(|(_, n)| matches!(n, Note::Cancelled { .. }));
    let released = notes(&r).position(|(_, n)| {
        matches!(
            n,
            Note::Unstarted {
                how: "released",
                ..
            }
        )
    });
    assert!(cancelled.unwrap() < released.unwrap(), "stopped, then held");
    assert_eq!(starts(&r), 0);
    assert_eq!(failures(&r.report), Vec::<&str>::new());
    for id in ["s3c-restart-bound", "s6-cancel-stops-service"] {
        assert!(holds(&r.report, id), "{id}");
    }

    let uncorrected = Rules {
        held_start_rechecked: false,
        ..M2.rules()
    };
    let r = run_rules(&s, uncorrected).unwrap();
    assert_eq!(starts(&r), 1);
    assert_eq!(failures(&r.report), ["s6-cancel-stops-service"]);
    assert!(holds(&r.report, "s3c-restart-bound"));
}

/// A report on its way when the stop arrives is refused by ComputeMesh and the model, and s4 has to know it.
#[test]
fn a_stop_at_any_tick_fails_no_check() {
    let mut without = 0;
    for cancel in 6..=40 {
        let s = one_replica(1, cancel);
        let r = run(&s).unwrap();
        assert_eq!(failures(&r.report), Vec::<&str>::new(), "stop at {cancel}");
        // At tick 6 the service is not on disk yet, so the stop is refused: there is no such job.
        let stops = holds(&r.report, "s6-cancel-stops-service");
        assert_eq!(stops, cancel > 6, "stop at {cancel}");
        let old = Rules {
            service_checks_revised: false,
            ..M2.rules()
        };
        let failed = failures(&run_rules(&s, old).unwrap().report);
        assert!(failed.is_empty() || failed == ["s4-fenced-reports"]);
        without += usize::from(!failed.is_empty());
    }
    assert_eq!(without, 5, "stops with a report on its way");
}

/// s1 over an edited trace of `s`.
fn s1_of(
    s: &CmScenario,
    run: &CmRun,
    mut edit: impl FnMut(i64, &Note) -> Option<i64>,
) -> Vec<String> {
    let mut trace: Vec<TraceEvent<ComputeMesh>> = Vec::new();
    for e in run.network.trace() {
        match e {
            TraceEvent::Observed(t, node, n) => {
                if let Some(at) = edit(t.ticks() as i64, n) {
                    trace.push(TraceEvent::Observed(
                        SimTime::at(at as u64),
                        *node,
                        n.clone(),
                    ));
                }
            }
            TraceEvent::Crashed(t, node) => trace.push(TraceEvent::Crashed(*t, *node)),
            _ => {}
        }
    }
    let checked = service_check::check(&trace, &s.probes(), s.horizon, &s.version.rules());
    let s1 = checked
        .checks
        .iter()
        .find(|c| c.id == "s1-replicas-stay-up");
    let violations = &s1.unwrap().violations;
    violations.iter().map(|v| v.message.clone()).collect()
}

/// A start whose record failed to commit is owed again after `UNSTARTED_RETRY`: s1 fails if it comes sooner or not
/// at all, and holds on the trace as it is.
#[test]
fn s1_judges_the_retry_of_a_failed_start_record() {
    let mut s =
        CmScenario::read_as(&text("differential/rc9/service-commit-fails.json"), M2).unwrap();
    let mut judged = 0;
    for seed in 1..=20 {
        s.seed = seed;
        let r = run(&s).unwrap();
        // The first undone start and the placement that answers it.
        let undone = notes(&r).enumerate().find_map(|(i, (t, n))| match n {
            Note::Unstarted {
                job,
                slot,
                how: "retry",
                ..
            } => Some((i, t, *job, *slot)),
            _ => None,
        });
        let Some((from, t0, job, slot)) = undone else {
            continue;
        };
        judged += 1;
        assert!(s1_of(&s, &r, |t, _| Some(t)).is_empty(), "seed {seed}");
        let again = |i: usize, n: &Note| {
            i > from
                && matches!(n, Note::Assigned { job: j, slot: s, .. } if (*j, *s) == (job, slot))
        };
        let mut i = 0;
        let v = s1_of(&s, &r, |t, n| {
            i += 1;
            (!again(i - 1, n)).then_some(t)
        });
        let expected = "not placed again";
        assert!(v.iter().any(|m| m.contains(expected)), "seed {seed}: {v:?}");
        let mut i = 0;
        let mut moved = false;
        let v = s1_of(&s, &r, |t, n| {
            i += 1;
            if !moved && again(i - 1, n) {
                moved = true;
                assert!(t - t0 >= UNSTARTED_RETRY && t - t0 <= UNSTARTED_RETRY + HOUSEKEEPING);
                return Some(t0);
            }
            Some(t)
        });
        let expected = "before the retry of its failed start record";
        assert!(v.iter().any(|m| m.contains(expected)), "seed {seed}: {v:?}");
    }
    assert_eq!(judged, 7, "of 20 seeds undo a start");
}

/// rc.9's twelve files under both names, 20 seeds each: the outcome, every check and every measurement that both
/// report are equal, no check fails, s3c judges as many runs, and s8 is not reported.
#[test]
fn rc9_m2_agrees_with_rc9_on_everything_both_report() {
    for name in RC9_FILES {
        let text = text(&format!("differential/rc9/{name}.json"));
        let mut old = CmScenario::read_as(&text, Version::V1_3_0Rc9).unwrap();
        let mut new = CmScenario::read_as(&text, M2).unwrap();
        for seed in 1..=20 {
            (old.seed, new.seed) = (seed, seed);
            let (a, b) = (run(&old).unwrap(), run(&new).unwrap());
            let at = format!("{name}, seed {seed}");
            assert_eq!(failures(&b.report), Vec::<&str>::new(), "{at}");
            assert_eq!(starts(&a), starts(&b), "{at}");
            let of = |r: &CmRun| ModelRun::of(&r.report, outcome(r.network.trace()));
            let (a, b) = (of(&a), of(&b));
            assert_eq!(a.outcome, b.outcome, "{at}");
            for c in &a.checks {
                assert!(b.checks.contains(c), "{at}: {c:?}");
            }
            let mut shared = 0;
            for (m, value) in &a.measurements {
                if let Some((_, other)) = b.measurements.iter().find(|x| x.0 == *m) {
                    assert_eq!(value, other, "{at}: {m}");
                    shared += 1;
                }
            }
            assert!(shared >= 12, "{at}: {shared} shared measurements");
            assert!(b.checks.iter().all(|c| c.0 != "s8-restarts-counted"));
        }
    }
}

/// EXP-0066's reused id: a power loss takes a service and a batch job gets its number. rc.9 counts that job's starts
/// as the service's; rc.9+m2 counts replicas only.
#[test]
fn a_batch_job_with_a_lost_services_id_is_not_counted_as_replica_starts() {
    let text = text("tests/baseline/probes/probe-job-id-reused-rc9.json");
    let mut reused = 0;
    for seed in 1..=20 {
        let counted = |version| {
            let mut s = CmScenario::read_as(&text, version).unwrap();
            s.seed = seed;
            let r = run(&s).unwrap();
            let extra = r.report.extra.as_ref().unwrap();
            let found = extra.measurements.get("replica_starts").unwrap();
            let count: usize = found.compact().parse().unwrap();
            (count, starts(&r))
        };
        let (new, replicas) = counted(M2);
        assert_eq!(new, replicas, "seed {seed}");
        let (old, replicas) = counted(Version::V1_3_0Rc9);
        reused += usize::from(old > replicas);
    }
    assert!(reused > 0, "no seed loses the service");
}

/// Runs `s` under rc.9+m2 with and without the revised service checks: the traces are the same, and what fails.
fn failures_unrevised(s: &CmScenario) -> (Vec<&'static str>, Vec<&'static str>) {
    let old = Rules {
        service_checks_revised: false,
        ..M2.rules()
    };
    let (a, b) = (run(s).unwrap(), run_rules(s, old).unwrap());
    assert_eq!(a.trace_sha256, b.trace_sha256);
    (failures(&a.report), failures(&b.report))
}

fn service(cluster: &str, horizon: i64, faults: &str, more: &str) -> CmScenario {
    service_as(M2, cluster, horizon, faults, more)
}

fn service_as(v: Version, cluster: &str, horizon: i64, faults: &str, more: &str) -> CmScenario {
    let work = format!(r#"{{"at":5,"service":{{"replicas":1}}}}{more}"#);
    service_text(v, cluster, horizon, faults, &work)
}

fn service_text(v: Version, cluster: &str, horizon: i64, faults: &str, work: &str) -> CmScenario {
    let text = format!(
        r#"{{"schema":"chronos-scenario/1","name":"owed","model":"computemesh-1.3.0-rc.9+m2","scenario":"owed","seed":1,
        "conditions":{{"jitter":0,"loss":0}},"cluster":{{{cluster}}},"horizon":{horizon},
        "workload":[{work}],"faults":[{faults}]}}"#
    );
    CmScenario::read_as(&text, v).unwrap()
}

/// A replica exits and the coordinator dies before its restart is due. Nothing is owed while it is down; once the
/// service is restored the replica is owed a placement again, and s1 fails if none comes.
#[test]
fn a_crashed_coordinator_owes_its_restarts_when_it_is_back() {
    let s = service(
        r#""workers":1,"slots":2"#,
        400,
        r#"{"at":100,"kind":"replica-exit","job":1,"slot":0},{"at":103,"kind":"crash","node":"n1"},
        {"at":200,"kind":"recover","node":"n1"}"#,
        "",
    );
    let (revised, unrevised) = failures_unrevised(&s);
    assert_eq!(revised, Vec::<&str>::new());
    assert_eq!(unrevised, ["s2-restart-backoff"], "judged while down");
    let r = run(&s).unwrap();
    let v = s1_of(&s, &r, |t, n| {
        (t < 200 || !matches!(n, Note::Assigned { .. })).then_some(t)
    });
    assert!(
        v.iter()
            .any(|m| m.contains("not placed again") && m.contains("after its restart")),
        "{v:?}"
    );
}

/// A power loss erases a service whose replicas stop while the coordinator is down, so none of them is owed; the batch
/// job that then gets its number is judged by no service check.
#[test]
fn a_service_a_power_loss_erased_is_owed_nothing() {
    let text = text("tests/baseline/probes/probe-job-id-reused-rc9.json")
        .replace(r#""at": 100"#, r#""at": 140"#)
        .replace(r#""tasks": 5"#, r#""tasks": 1"#);
    let mut lost = 0;
    for seed in 1..=20 {
        let mut s = CmScenario::read_as(&text, M2).unwrap();
        s.seed = seed;
        let (revised, mut unrevised) = failures_unrevised(&s);
        // The power loss takes more than the service: leases, start records and ids come back. rc.9 predicts the same.
        let known = |id: &&str| {
            let ids = [
                "i4-unique-leases",
                "h3-acknowledged-survives-restart",
                "s3c-restart-bound",
            ];
            ids.contains(id)
        };
        assert!(revised.iter().all(known), "seed {seed}: {revised:?}");
        unrevised.retain(|id| !known(id));
        let r = run(&s).unwrap();
        let erased = !notes(&r).any(|(_, n)| matches!(n, Note::RestoredJob { .. }));
        let blamed: &[&str] = match erased {
            true => &["s1-replicas-stay-up", "s2-restart-backoff"],
            false => &[],
        };
        assert_eq!(unrevised, blamed, "seed {seed}");
        lost += usize::from(erased);
    }
    assert_eq!(lost, 11, "of 20 seeds, those that lose the service");
}

/// An undone start frees its slot. With one slot, only then has the worker room, so a checker that kept the lease
/// would miss a retry that never comes.
#[test]
fn an_undone_start_gives_its_slot_back() {
    let mut s = service(r#""workers":1,"slots":1,"batch_fail":400"#, 200, "", "");
    let mut judged = 0;
    for seed in 1..=20 {
        s.seed = seed;
        let r = run(&s).unwrap();
        assert_eq!(failures(&r.report), Vec::<&str>::new(), "seed {seed}");
        let retry = |n: &Note| matches!(n, Note::Unstarted { how: "retry", .. });
        if !notes(&r).any(|(_, n)| retry(n)) {
            continue;
        }
        judged += 1;
        let mut undone = false;
        let v = s1_of(&s, &r, |t, n| {
            let kept = !(undone && matches!(n, Note::Assigned { .. }));
            undone |= retry(n);
            kept.then_some(t)
        });
        assert!(v.iter().any(|m| m.contains("with 1 free")), "{seed}: {v:?}");
    }
    assert!(judged > 0);
}

/// Without `max_backoff`, a service waits at most rc.9's own 300 s between restarts, as under rc.9's row, and not the
/// 60 s that rc.3's rows take.
#[test]
fn a_service_without_a_backoff_limit_takes_the_programs_default() {
    let limits = |limit: &str, version: Version| {
        let text = text("differential/1.3.0-rc.3/replica-crash-loop.json")
            .replace(r#""max_backoff": 30"#, limit);
        let r = run(&CmScenario::read_as(&text, version).unwrap()).unwrap();
        let limit = notes(&r).find_map(|(_, n)| match n {
            Note::Submitted { service, .. } => service.map(|s| s.max_backoff_secs),
            _ => None,
        });
        limit.unwrap()
    };
    let (given, none) = (r#""max_backoff": 7"#, r#""health": null"#);
    assert_eq!(limits(given, M2), 7);
    assert_eq!(limits(none, M2), 300);
    assert_eq!(limits(none, Version::V1_3_0Rc3M2), 60);
}

/// A stop whose commit a power loss took is undone by the restart: the service runs again, and s6 no longer holds it
/// to the stop. h3 judges a stop that had been acknowledged.
#[test]
fn a_stop_a_restart_does_not_find_binds_nobody() {
    let s = service(
        r#""workers":1,"slots":2,"commit":20"#,
        400,
        r#"{"at":110,"kind":"crash","node":"n1"},{"at":150,"kind":"recover","node":"n1"}"#,
        r#",{"at":100,"cancel":1}"#,
    );
    let (revised, unrevised) = failures_unrevised(&s);
    assert_eq!(revised, Vec::<&str>::new());
    assert!(
        unrevised.contains(&"s6-cancel-stops-service"),
        "{unrevised:?}"
    );
}

/// Open question (ADR-0064): the worker could not start the replica, and the coordinator crashed before it heard so. The
/// restart counts a loss for a start that never was. rc.9 documents an overcount for a crash before the start, and none
/// for a start that failed; both names report it, so the bound is not widened here.
#[test]
fn a_failed_start_the_coordinator_never_hears_of_is_reported_by_both_names() {
    for version in [Version::V1_3_0Rc9, M2] {
        let s = service_as(
            version,
            r#""workers":1,"slots":1,"latency":5,"start_fails_until":200"#,
            150,
            r#"{"at":18,"kind":"crash","node":"n1"},{"at":40,"kind":"recover","node":"n1"}"#,
            "",
        );
        assert_eq!(
            failures(&run(&s).unwrap().report),
            ["s3c-restart-bound"],
            "{version:?}"
        );
    }
}

/// What s1 finds in the model of rc.9 (ADR-0064's finding C1-1): the stop's batch fails, so the client is told that the
/// stop was not saved, but the replica it stopped is saved as cancelled a moment later. After a restart the service runs
/// again without that replica, and nothing ever starts it. The check is right to fail; no recorded scenario gets here.
#[test]
fn a_stop_that_was_not_saved_can_leave_a_replica_stopped_for_good() {
    let mut s = service(
        r#""workers":1,"slots":1,"commit":8,"batch_fail":400"#,
        200,
        r#"{"at":80,"kind":"crash","node":"n1"},{"at":100,"kind":"recover","node":"n1"}"#,
        r#",{"at":20,"cancel":1}"#,
    );
    s.seed = 10;
    let r = run(&s).unwrap();
    assert!(notes(&r).any(|(_, n)| matches!(n, Note::CancelFailed { .. })));
    assert_eq!(failures(&r.report), ["s1-replicas-stay-up"]);
    let s1 = check(&r.report, "s1-replicas-stay-up");
    let said = "replica 1/0 of a service that is not cancelled is Cancelled";
    assert!(s1.violations[0].message.contains(said));
}

/// Four replicas share two slots and exit quickly while commits fail. An undone start frees a slot, but rc.9 dispatches
/// only once a restart is due and a housekeeping pass comes, so a waiting replica gets it up to 19 ticks later.
#[test]
fn a_replica_waits_for_a_freed_slot_until_the_retry_and_one_pass_more() {
    let mut s = service_text(
        M2,
        r#""workers":1,"slots":2,"commit":2,"batch_fail":300"#,
        300,
        "",
        r#"{"at":5,"service":{"replicas":4,"max_backoff":1,"run_ticks":3}}"#,
    );
    for seed in 1..=20 {
        s.seed = seed;
        let r = run(&s).unwrap();
        assert_eq!(failures(&r.report), Vec::<&str>::new(), "seed {seed}");
    }
}

/// ADR-0064 C2: the scenarios of `differential/rc9-m2/`, each with the service checks its 20 seeds exercise.
const C2: [(&str, &str); 10] = [
    ("replica-crash", "s1 s2 s3 s3c s4 s5"),
    ("replica-crash-loop", "s1 s2 s3 s3c s4 s5"),
    ("replica-worker-kill", "s1 s3 s3c s4 s5"),
    ("replica-coordinator-restart", "s1 s3 s3c s4 s5"),
    ("replica-unhealthy", "s1 s2 s3 s3c s4 s5"),
    ("replica-stale-report", "s1 s2 s3 s3c s4 s5"),
    ("service-stop", "s1 s3 s3c s4 s5 s6"),
    ("service-stop-while-held", "s3 s3c s6"),
    ("replica-unhealthy-commit-fails", "s1 s2 s3 s3c s4 s5"),
    ("replica-unhealthy-coordinator-restart", "s1 s3 s3c s4 s5"),
];

/// The runs of one of these scenarios, seeds 1 to 20.
fn c2_runs(name: &str, rules: Rules) -> Vec<CmRun> {
    let text = text(&format!("differential/rc9-m2/{name}.json"));
    let runs = (1..=20).map(|seed| {
        let mut s = CmScenario::read_as(&text, M2).unwrap();
        s.seed = seed;
        run_rules(&s, rules).unwrap()
    });
    runs.collect()
}

#[test]
fn the_c2_scenarios_exercise_their_checks_and_fail_none() {
    for (name, expected) in C2 {
        let mut reached = std::collections::BTreeSet::new();
        for r in c2_runs(name, M2.rules()) {
            assert_eq!(failures(&r.report), Vec::<&str>::new(), "{name}");
            assert!(r.report.checks.iter().all(|c| !c.id.starts_with("s8")));
            let seen = r.report.checks.iter().filter(|c| c.observations > 0);
            let ids = seen.filter_map(|c| c.id.strip_prefix('s')?.split('-').next());
            reached.extend(ids.map(|n| format!("s{n}")));
        }
        let reached: Vec<String> = reached.into_iter().collect();
        assert_eq!(reached.join(" "), expected, "{name}");
    }
}

/// What each of the three new scenarios is for happens in it: the stop arrives while the start is held, and only the
/// corrected rule keeps it from running; a start whose record failed is tried again after an unhealthy kill; the
/// coordinator is down between the kill and the next start.
#[test]
fn the_new_c2_scenarios_reach_what_they_are_for() {
    let uncorrected = Rules {
        held_start_rechecked: false,
        ..M2.rules()
    };
    for r in c2_runs("service-stop-while-held", uncorrected) {
        assert_eq!(failures(&r.report), ["s6-cancel-stops-service"]);
    }

    let is_retry = |n: &Note| matches!(n, Note::Unstarted { how: "retry", .. });
    let is_kill = |n: &Note| {
        matches!(
            n,
            Note::TaskEnded {
                how: "unhealthy",
                ..
            }
        )
    };
    let after_a_kill = |r: &CmRun| {
        let kill = notes(r).position(|(_, n)| is_kill(n));
        let retry = notes(r).filter(|(_, n)| is_retry(n)).last();
        kill.is_some_and(|k| retry.is_some_and(|(t, _)| t > notes(r).nth(k).unwrap().0))
    };
    let runs = c2_runs("replica-unhealthy-commit-fails", M2.rules());
    let retried = runs.iter().filter(|r| after_a_kill(r)).count();
    let never_saved = runs.iter().filter(|r| starts(r) == 0).count();
    assert_eq!((retried, never_saved), (7, 3), "of 20 seeds");

    for r in c2_runs("replica-unhealthy-coordinator-restart", M2.rules()) {
        let at = |f: &dyn Fn(&Note) -> bool| -> Vec<i64> {
            notes(&r).filter(|(_, n)| f(n)).map(|(t, _)| t).collect()
        };
        assert_eq!(at(&is_kill), [110]);
        assert_eq!(at(&|n| matches!(n, Note::RestoredJob { .. })), [125]);
        assert_eq!(at(&|n| matches!(n, Note::ReplicaStarted { .. })), [14, 132]);
    }
}
