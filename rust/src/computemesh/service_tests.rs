//! The services of the `computemesh-1.3.0-rc.3` model (ADR-0053 E4): the scheduler's replica rules after
//! `src/scheduler.rs` at `101532e`, the scenario reader, the committed §4.4 scenarios, and each service check shown
//! to fail on a trace changed to break its rule. Every run here is a simulated result about one finite seeded run.

use super::scenario::{run, CmScenario};
use super::scheduler::Scheduler;
use super::service_check;
use super::{
    restart_backoff, Completion, ComputeMesh, Health, Note, Reading, ReplicaState, RunEnd, Service,
    Status, Version, STABLE_RUN,
};
use crate::core::SimTime;
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::{Check, HYPOTHESIS, INVARIANT};

fn service(replicas: u32, max_backoff_secs: u64) -> Service {
    Service {
        replicas,
        reading: Reading::Endpoints,
        max_backoff_secs,
        health: None,
        run: None,
    }
}

/// A replica's process that ran for `ran` ticks.
fn ran(success: bool, ran: i64) -> RunEnd {
    RunEnd {
        ran,
        ..RunEnd::batch(success)
    }
}

/// A scheduler under the rc.3 rules.
fn scheduler() -> Scheduler {
    Scheduler::with_seeds(1, 1).under(Version::V1_3_0Rc3.rules())
}

fn submit_service(s: &mut Scheduler, svc: Service) -> u64 {
    let id = s.reserve_job();
    s.restore_job(id, svc.replicas as usize, 1, false, &[], Some(svc))
        .unwrap();
    id
}

// ---- the scheduler ----

#[test]
fn restart_backoff_doubles_from_one_second_up_to_the_cap() {
    assert_eq!(restart_backoff(0, 60), 4);
    assert_eq!(restart_backoff(1, 60), 8);
    assert_eq!(restart_backoff(5, 60), 128);
    assert_eq!(restart_backoff(6, 60), 240, "64 s is capped at 60 s");
    assert_eq!(restart_backoff(40, 60), 240);
    assert_eq!(restart_backoff(0, 0), 4, "a cap of 0 is read as 1 s");
    assert_eq!(
        restart_backoff(40, u64::MAX),
        (1i64 << 20) * 4,
        "the streak counts at most 20"
    );
}

#[test]
fn a_replica_that_exits_waits_out_its_backoff_and_runs_again_with_a_new_lease() {
    let mut s = scheduler();
    s.add_worker(1, 1);
    let job = submit_service(&mut s, service(1, 30));
    let a1 = s.schedule(0).remove(0);
    assert_eq!(a1.service, Some(service(1, 30)));
    assert_eq!(
        s.complete(1, job, 0, a1.lease, ran(false, 2), 10),
        Completion::Accepted
    );
    let t = &s.job(job).unwrap().tasks[0];
    assert_eq!(
        (t.status, t.attempts, t.crash_streak),
        (Status::Pending, 1, 1)
    );
    assert_eq!(
        s.next_restart_due(),
        Some(14),
        "a first quick exit waits 1 s"
    );
    assert!(s.schedule(13).is_empty());
    let a2 = s.schedule(14).remove(0);
    assert_ne!(a2.lease, a1.lease);
    s.complete(1, job, 0, a2.lease, ran(false, 2), 20);
    assert_eq!(
        s.next_restart_due(),
        Some(28),
        "a second quick exit waits 2 s"
    );
    let a3 = s.schedule(28).remove(0);
    s.complete(1, job, 0, a3.lease, ran(true, STABLE_RUN), 300);
    assert_eq!(s.job(job).unwrap().tasks[0].crash_streak, 0);
    assert_eq!(
        s.next_restart_due(),
        Some(304),
        "an exit after a stable run waits 1 s again"
    );
    assert!(
        !s.job(job).unwrap().is_finished(),
        "a service never finishes by itself"
    );
}

#[test]
fn a_replica_has_no_loss_bound() {
    let mut s = scheduler();
    let job = submit_service(&mut s, service(1, 60));
    for worker in 1..=12u64 {
        s.add_worker(worker, 1);
        assert_eq!(s.schedule(0).len(), 1);
        s.remove_worker(worker, 0);
    }
    let t = &s.job(job).unwrap().tasks[0];
    assert_eq!((t.status, t.losses, t.attempts), (Status::Pending, 12, 0));
}

#[test]
fn replica_reports_are_lease_fenced_and_build_the_endpoints() {
    let mut s = scheduler();
    s.add_worker(1, 2);
    s.add_worker(2, 2);
    let job = submit_service(&mut s, service(2, 60));
    let a = s.schedule(0);
    let (w, lease) = (a[0].worker, a[0].lease);
    let other = if w == 1 { 2 } else { 1 };
    assert_eq!(
        s.set_replica_status(other, job, 0, lease, ReplicaState::Ready),
        (false, false)
    );
    assert_eq!(
        s.set_replica_status(w, job, 0, lease + 1000, ReplicaState::Ready),
        (false, false)
    );
    assert!(s.view(job).unwrap().endpoints.is_empty());
    assert_eq!(
        s.set_replica_status(w, job, 0, lease, ReplicaState::Ready),
        (true, true)
    );
    assert_eq!(
        s.set_replica_status(w, job, 0, lease, ReplicaState::Ready),
        (true, false)
    );
    let view = s.view(job).unwrap();
    assert_eq!((view.ready, view.endpoints.clone()), (1, vec![lease]));
    s.set_replica_status(w, job, 0, lease, ReplicaState::Unhealthy);
    assert!(s.view(job).unwrap().endpoints.is_empty());
    s.set_replica_status(w, job, 0, lease, ReplicaState::Ready);
    s.complete(w, job, 0, lease, ran(false, 10), 50);
    assert_eq!(
        s.set_replica_status(w, job, 0, lease, ReplicaState::Ready),
        (false, false),
        "an ended lease is fenced off"
    );
    let view = s.view(job).unwrap();
    assert_eq!((view.endpoints.len(), view.restarts), (0, 1));
    let plain = s.reserve_job();
    s.restore_job(plain, 1, 3, false, &[], None).unwrap();
    assert!(s.view(plain).is_none(), "a batch job has no service view");
}

#[test]
fn a_cancel_also_stops_replicas_waiting_out_a_backoff() {
    let mut s = scheduler();
    s.add_worker(1, 2);
    let job = submit_service(&mut s, service(2, 60));
    let a = s.schedule(0);
    s.complete(1, job, a[0].slot, a[0].lease, ran(false, 1), 10);
    let (aborts, _) = s.cancel(job).unwrap();
    assert_eq!(aborts.len(), 1, "the replica still running is aborted");
    assert_eq!(
        s.job(job).unwrap().statuses(),
        vec![Status::Cancelled, Status::Cancelled]
    );
    assert!(
        s.schedule(1000).is_empty(),
        "nothing restarts after a cancel"
    );
}

// ---- the scenario reader ----

const RC3: &str = r#"{"schema":"chronos-scenario/1","name":"svc","model":"computemesh-1.3.0-rc.3","scenario":"probe","seed":1,"conditions":{"jitter":0,"loss":0},"#;

fn refused(text: &str) -> String {
    match CmScenario::from_json(&Json::parse(text).unwrap()) {
        Ok(_) => panic!("accepted: {text}"),
        Err(e) => e.to_string(),
    }
}

#[test]
fn services_and_their_faults_need_a_model_that_reads_them_and_well_formed_values() {
    let v121 = RC3.replace("computemesh-1.3.0-rc.3", "computemesh-1.2.1");
    let service = r#""workload":[{"at":5,"service":{"replicas":1}}]}"#;
    let e = refused(&(v121.clone() + service));
    assert!(e.contains("has no services"), "{e}");
    // ADR-0063 section 3: a name accepts only what it accepted before the models were joined, so the faults stay with
    // the rc.3 reading and rc.9 does not take them.
    let rc9 = RC3.replace("computemesh-1.3.0-rc.3", "computemesh-1.3.0-rc.9");
    for head in [v121, rc9.clone()] {
        for fault in [
            r#""faults":[{"at":5,"kind":"replica-exit","job":1,"slot":0}]}"#,
            r#""faults":[{"at":5,"kind":"health-fail","job":1,"slot":0}]}"#,
        ] {
            let e = refused(&(head.clone() + fault));
            assert!(e.contains("need one of the models"), "{e}");
            assert!(e.contains("computemesh-1.3.0-rc.3+m2"), "{e}");
        }
    }
    let health = r#""workload":[{"at":5,"service":{"replicas":1,"health":{}}}]}"#;
    let e = refused(&(rc9 + health));
    assert!(e.contains("health"), "{e}");
    for (rest, why) in [
        (
            r#""workload":[{"at":5,"service":{"replicas":0}}]}"#,
            "replicas",
        ),
        (
            r#""workload":[{"at":5,"service":{"replicas":65}}]}"#,
            "replicas",
        ),
        (
            r#""workload":[{"at":5,"service":{"replicas":1,"port":80}}]}"#,
            "Unknown key port",
        ),
        (
            r#""workload":[{"at":5,"service":{"replicas":1,"health":{"interval":0}}}]}"#,
            "interval",
        ),
        (
            r#""workload":[{"at":5,"service":{"replicas":1},"cancel":1}]}"#,
            "one of submit, cancel, service or exit",
        ),
        (
            r#""faults":[{"at":5,"kind":"replica-exit","job":1}]}"#,
            "slot",
        ),
        (
            r#""faults":[{"at":5,"kind":"health-fail","node":"n2","job":1,"slot":0}]}"#,
            "has no node",
        ),
        (
            r#""faults":[{"at":5,"kind":"crash","node":"n2","job":1}]}"#,
            "has no job",
        ),
    ] {
        let e = refused(&(RC3.to_string() + rest));
        assert!(e.contains(why), "{rest}: {e}");
    }
}

#[test]
fn a_service_scenario_resolves_its_defaults_in_seconds_and_runs_the_same_twice() {
    let text = RC3.to_string()
        + r#""workload":[{"at":5,"service":{"replicas":2,"health":{}}}],"faults":[{"at":50,"kind":"health-fail","job":1,"slot":1}],"horizon":200}"#;
    let s = CmScenario::from_json(&Json::parse(&text).unwrap()).unwrap();
    let resolved = s.resolved().compact();
    assert!(resolved.contains(r#""service":{"replicas":2,"max_backoff":60,"health":{"interval":5,"threshold":3,"start_period":60}}"#), "{resolved}");
    assert!(
        resolved.contains(r#"{"at":50,"kind":"health-fail","job":1,"slot":1}"#),
        "{resolved}"
    );
    let a = run(&s).unwrap();
    let b = run(&s).unwrap();
    assert_eq!(a.trace_text, b.trace_text);
    assert!(a
        .report
        .extra
        .as_ref()
        .unwrap()
        .limitations
        .iter()
        .any(|l| l.contains("probe")));
}

// ---- the committed §4.4 scenarios ----

const FILES: [(&str, &str); 7] = [
    (
        "replica-crash",
        include_str!("../../differential/1.3.0-rc.3/replica-crash.json"),
    ),
    (
        "replica-crash-loop",
        include_str!("../../differential/1.3.0-rc.3/replica-crash-loop.json"),
    ),
    (
        "replica-unhealthy",
        include_str!("../../differential/1.3.0-rc.3/replica-unhealthy.json"),
    ),
    (
        "replica-worker-kill",
        include_str!("../../differential/1.3.0-rc.3/replica-worker-kill.json"),
    ),
    (
        "replica-coordinator-restart",
        include_str!("../../differential/1.3.0-rc.3/replica-coordinator-restart.json"),
    ),
    (
        "replica-stale-report",
        include_str!("../../differential/1.3.0-rc.3/replica-stale-report.json"),
    ),
    (
        "service-stop",
        include_str!("../../differential/1.3.0-rc.3/service-stop.json"),
    ),
];

fn file(name: &str) -> CmScenario {
    let text = FILES.iter().find(|(n, _)| *n == name).unwrap().1;
    CmScenario::from_json(&Json::parse(text).unwrap()).unwrap()
}

/// The same file under rc.9's model revision 2 (ADR-0064), which reads services alike and holds their starts.
fn file_rc9_m2(name: &str) -> CmScenario {
    let mut s = file(name);
    s.version = Version::V1_3_0Rc9M2;
    s
}

/// Runs a test's body with the files of rc.3 and again with the same files under rc.9+m2.
fn under_both(body: impl Fn(fn(&str) -> CmScenario)) {
    body(file);
    body(file_rc9_m2);
}

fn failing(checks: &[Check], kind: &str) -> Vec<&'static str> {
    checks
        .iter()
        .filter(|c| c.kind == kind && !c.violations.is_empty())
        .map(|c| c.id)
        .collect()
}

#[test]
fn the_section_4_4_scenarios_hold_every_invariant_and_fail_s8_where_d1_says() {
    for (name, _) in FILES {
        let s = file(name);
        let r = run(&s).unwrap().report;
        assert!(
            failing(&r.checks, INVARIANT).is_empty(),
            "{name}: {:?}",
            failing(&r.checks, INVARIANT)
        );
        let ids: Vec<&str> = r.checks.iter().map(|c| c.id).collect();
        for id in [
            "s1-replicas-stay-up",
            "s5-health-kills",
            "s6-cancel-stops-service",
            "s8-restarts-counted",
        ] {
            assert!(ids.contains(&id), "{name} lacks {id}");
        }
        assert!(
            !ids.iter().any(|id| id.starts_with("s7")),
            "s7 is harness-only"
        );
        let expected: &[&str] = match name {
            "replica-worker-kill" => &["h4-no-orphans", "s8-restarts-counted"],
            "replica-coordinator-restart" | "replica-stale-report" => &["s8-restarts-counted"],
            _ => &[],
        };
        assert_eq!(failing(&r.checks, HYPOTHESIS), expected, "{name}");
    }
}

#[test]
fn a_batch_scenario_has_no_service_checks() {
    let text = RC3.to_string() + r#""workload":[{"at":5,"submit":{"tasks":4}}],"horizon":300}"#;
    let s = CmScenario::from_json(&Json::parse(&text).unwrap()).unwrap();
    let r = run(&s).unwrap().report;
    assert_eq!(r.checks.len(), 15);
    assert!(!r.checks.iter().any(|c| c.id.starts_with('s')));
}

// ---- each service check fails on a trace broken for it ----

/// The run's notes and crashes, with `edit` applied to each note: `None` drops it.
fn edited(
    s: &CmScenario,
    mut edit: impl FnMut(i64, &Note) -> Option<(i64, Note)>,
) -> Vec<TraceEvent<ComputeMesh>> {
    let r = run(s).unwrap();
    let mut out = Vec::new();
    for event in r.network.trace() {
        match event {
            TraceEvent::Observed(t, node, note) => {
                if let Some((at, note)) = edit(t.ticks() as i64, note) {
                    out.push(TraceEvent::Observed(SimTime::at(at as u64), *node, note));
                }
            }
            TraceEvent::Crashed(t, node) => out.push(TraceEvent::Crashed(*t, *node)),
            _ => {}
        }
    }
    out
}

fn violations(s: &CmScenario, trace: &[TraceEvent<ComputeMesh>], id: &str) -> Vec<String> {
    let checked = service_check::check(trace, &s.probes(), s.horizon, &s.version.rules());
    checked
        .checks
        .iter()
        .find(|c| c.id == id)
        .unwrap()
        .violations
        .iter()
        .map(|v| v.message.clone())
        .collect()
}

fn keep(t: i64, n: &Note) -> Option<(i64, Note)> {
    Some((t, n.clone()))
}

#[test]
fn every_service_check_passes_on_the_unchanged_traces() {
    under_both(|file| {
        for (name, _) in FILES {
            let s = file(name);
            let trace = edited(&s, keep);
            for id in [
                "s1-replicas-stay-up",
                "s2-restart-backoff",
                "s3-endpoints-ready",
                "s4-fenced-reports",
                "s5-health-kills",
                "s6-cancel-stops-service",
            ] {
                assert!(violations(&s, &trace, id).is_empty(), "{name} {id}");
            }
        }
    });
}

#[test]
fn s1_fails_for_a_replica_that_ends_failed_or_is_not_placed_after_a_loss() {
    under_both(|file| {
        let s = file("replica-crash");
        let trace = edited(&s, |t, n| match n {
            Note::Completed { .. } => {
                let mut n = n.clone();
                if let Note::Completed { status, .. } = &mut n {
                    *status = Status::Failed;
                }
                Some((t, n))
            }
            _ => keep(t, n),
        });
        let v = violations(&s, &trace, "s1-replicas-stay-up");
        assert!(v.iter().any(|m| m.contains("is Failed")), "{v:?}");

        let s = file("replica-worker-kill");
        let mut lost_at = None;
        let trace = edited(&s, |t, n| match n {
            Note::Lost { .. } => {
                lost_at = Some(t);
                keep(t, n)
            }
            Note::Assigned { .. } if lost_at.is_some() => None,
            _ => keep(t, n),
        });
        let v = violations(&s, &trace, "s1-replicas-stay-up");
        assert!(
            v.iter()
                .any(|m| m.contains("not placed again") && m.contains("loss")),
            "{v:?}"
        );
    });
}

#[test]
fn s2_fails_for_a_restart_before_its_backoff_or_none_after_it() {
    under_both(|file| {
        let s = file("replica-crash-loop");
        let mut exits = 0;
        let mut exit_at = 0;
        let trace = edited(&s, |t, n| match n {
            Note::Completed { .. } => {
                exits += 1;
                exit_at = t;
                keep(t, n)
            }
            Note::Assigned { .. } if exits == 3 => {
                exits += 1;
                Some((exit_at, n.clone()))
            }
            _ => keep(t, n),
        });
        let v = violations(&s, &trace, "s2-restart-backoff");
        assert!(
            v.iter().any(|m| m.contains("before its restart backoff")),
            "{v:?}"
        );

        // The trace stops after the second exit: no placement follows it.
        let mut exits = 0;
        let trace = edited(&s, |t, n| {
            if exits >= 2 {
                return None;
            }
            if let Note::Completed { .. } = n {
                exits += 1;
            }
            keep(t, n)
        });
        let v = violations(&s, &trace, "s2-restart-backoff");
        assert!(
            v.iter()
                .any(|m| m.contains("not placed again") && m.contains("exit")),
            "{v:?}"
        );
    });
}

#[test]
fn s3_fails_for_endpoints_that_are_not_the_ready_replicas() {
    under_both(|file| {
        let s = file("replica-crash");
        let trace = edited(&s, |t, n| match n {
            Note::ServiceView { endpoints, .. } if !endpoints.is_empty() => {
                let mut n = n.clone();
                if let Note::ServiceView { endpoints, .. } = &mut n {
                    endpoints.push(999);
                }
                Some((t, n))
            }
            _ => keep(t, n),
        });
        assert!(!violations(&s, &trace, "s3-endpoints-ready").is_empty());
    });
}

#[test]
fn s4_fails_when_a_report_gets_past_the_fence_or_is_wrongly_refused() {
    under_both(|file| {
        let s = file("replica-stale-report");
        let mut flipped = false;
        let trace = edited(&s, |t, n| match n {
            Note::ReplicaReported { .. } if !flipped => {
                flipped = true;
                let mut n = n.clone();
                if let Note::ReplicaReported { accepted, .. } = &mut n {
                    *accepted = !*accepted;
                }
                Some((t, n))
            }
            _ => keep(t, n),
        });
        let v = violations(&s, &trace, "s4-fenced-reports");
        assert!(
            v.iter()
                .any(|m| m.contains("refused but the fence lets it through")),
            "{v:?}"
        );
    });
}

#[test]
fn s5_fails_for_reports_or_kills_the_probes_do_not_give() {
    under_both(|file| {
        let s = file("replica-unhealthy");
        let mut dropped = false;
        let trace = edited(&s, |t, n| match n {
            Note::ReplicaHealth {
                state: ReplicaState::Unhealthy,
                ..
            } if !dropped => {
                dropped = true;
                None
            }
            _ => keep(t, n),
        });
        let v = violations(&s, &trace, "s5-health-kills");
        assert!(v.iter().any(|m| m.contains("but its probes give")), "{v:?}");

        let s = file("replica-crash");
        let trace = edited(&s, |t, n| match n {
            Note::TaskEnded {
                job, slot, lease, ..
            } => Some((
                t,
                Note::TaskEnded {
                    job: *job,
                    slot: *slot,
                    lease: *lease,
                    how: "unhealthy",
                },
            )),
            _ => keep(t, n),
        });
        let v = violations(&s, &trace, "s5-health-kills");
        assert!(v.iter().any(|m| m.contains("do not call for")), "{v:?}");

        // A replica whose probes fail past the threshold and that is never killed.
        let s = file("replica-unhealthy");
        let trace = edited(&s, |t, n| match n {
            Note::TaskEnded {
                how: "unhealthy", ..
            } => None,
            _ => keep(t, n),
        });
        let v = violations(&s, &trace, "s5-health-kills");
        assert!(v.iter().any(|m| m.contains("probes in a row")), "{v:?}");
    });
}

#[test]
fn s6_fails_for_a_stopped_service_that_keeps_a_replica_or_its_endpoints() {
    under_both(|file| {
        let s = file("service-stop");
        let trace = edited(&s, |t, n| match n {
            Note::TaskEnded { how: "aborted", .. } => None,
            _ => keep(t, n),
        });
        let v = violations(&s, &trace, "s6-cancel-stops-service");
        assert!(
            v.iter().any(|m| m.contains("still run at the end")),
            "{v:?}"
        );

        let mut cancelled = false;
        let trace = edited(&s, |t, n| match n {
            Note::Cancelled { .. } => {
                cancelled = true;
                keep(t, n)
            }
            Note::ServiceView {
                job,
                replicas,
                restarts,
                ..
            } if cancelled => Some((
                t,
                Note::ServiceView {
                    job: *job,
                    replicas: *replicas,
                    ready: 1,
                    restarts: *restarts,
                    endpoints: vec![7],
                },
            )),
            _ => keep(t, n),
        });
        let v = violations(&s, &trace, "s6-cancel-stops-service");
        assert!(
            v.iter().any(|m| m.contains("still shows endpoints")),
            "{v:?}"
        );
    });
}

#[test]
fn s8_fails_for_a_restart_count_that_is_not_the_restarts() {
    let s = file("replica-crash");
    let trace = edited(&s, |t, n| match n {
        Note::ServiceView {
            job,
            replicas,
            ready,
            restarts,
            endpoints,
        } => Some((
            t,
            Note::ServiceView {
                job: *job,
                replicas: *replicas,
                ready: *ready,
                restarts: restarts + 1,
                endpoints: endpoints.clone(),
            },
        )),
        _ => keep(t, n),
    });
    assert!(!violations(&s, &trace, "s8-restarts-counted").is_empty());
}

#[test]
fn the_unhealthy_scenario_kills_only_after_the_start_period() {
    let s = file("replica-unhealthy");
    let health = Health {
        interval: 4,
        threshold: 3,
        start_period: 8,
    };
    assert_eq!(
        match s.workload[0] {
            super::scenario::Work::Service { service, .. } => service.health,
            _ => None,
        },
        Some(health)
    );
    let r = run(&s).unwrap();
    let starts: Vec<i64> = r
        .network
        .trace()
        .iter()
        .filter_map(|e| match e {
            TraceEvent::Observed(t, _, Note::ReplicaStarted { .. }) => Some(t.ticks() as i64),
            _ => None,
        })
        .collect();
    let kills: Vec<i64> = r
        .network
        .trace()
        .iter()
        .filter_map(|e| match e {
            TraceEvent::Observed(
                t,
                _,
                Note::TaskEnded {
                    how: "unhealthy", ..
                },
            ) => Some(t.ticks() as i64),
            _ => None,
        })
        .collect();
    assert_eq!(kills.len(), 3, "{starts:?} {kills:?}");
    for k in &kills {
        let start = starts.iter().rev().find(|s| *s < k).unwrap();
        assert!(
            k - start >= health.start_period,
            "killed at {k}, started at {start}"
        );
    }
}

// ---- model revision 2: s1 at a coordinator restart (ADR-0054) ----

fn as_m2(s: &CmScenario) -> CmScenario {
    let mut m2 = s.clone();
    m2.version = Version::V1_3_0Rc3M2;
    m2
}

/// Drops the notes `drop` names once the second `Epoch` (the restart) is noted.
fn after_restart(
    s: &CmScenario,
    mut drop: impl FnMut(&Note) -> bool,
) -> Vec<TraceEvent<ComputeMesh>> {
    let mut epochs = 0;
    edited(s, |t, n| {
        if let Note::Epoch { .. } = n {
            epochs += 1;
        }
        if epochs >= 2 && drop(n) {
            None
        } else {
            keep(t, n)
        }
    })
}

fn s1(checks: &[Check]) -> &Check {
    checks
        .iter()
        .find(|c| c.id == "s1-replicas-stay-up")
        .unwrap()
}

#[test]
fn m2_exercises_s1_at_a_coordinator_restart_with_the_same_trace() {
    let m1 = file("replica-coordinator-restart");
    let m2 = as_m2(&m1);
    let (a, b) = (run(&m1).unwrap(), run(&m2).unwrap());
    assert_eq!(
        a.trace_sha256, b.trace_sha256,
        "the same model, the same trace"
    );
    let (old, new) = (s1(&a.report.checks), s1(&b.report.checks));
    assert_eq!(old.observations, 0, "m1 keeps E6-2's model error");
    assert_eq!(old.observed_from, vec!["Completed", "Lost"]);
    assert_eq!(
        new.observations, 2,
        "both replicas were stopped by the restart"
    );
    assert!(new.violations.is_empty(), "{:?}", new.violations);
    assert_eq!(
        new.observed_from,
        vec!["Completed", "Lost", "Epoch", "RestoredJob"]
    );
}

#[test]
fn m2_changes_nothing_but_s1_and_only_where_the_coordinator_restarts() {
    for (name, _) in FILES {
        let m1 = file(name);
        let (a, b) = (run(&m1).unwrap(), run(&as_m2(&m1)).unwrap());
        assert_eq!(a.trace_sha256, b.trace_sha256, "{name}");
        assert_eq!(
            a.report.extra, b.report.extra,
            "{name}: source, limitations, measurements"
        );
        assert_eq!(a.report.checks.len(), b.report.checks.len(), "{name}");
        for (x, y) in a.report.checks.iter().zip(&b.report.checks) {
            assert_eq!(x.id, y.id);
            if x.id == "s1-replicas-stay-up" {
                // m2's s1 is observed from more notes in every scenario (ADR-0054).
                assert_eq!(
                    y.observed_from,
                    vec!["Completed", "Lost", "Epoch", "RestoredJob"]
                );
                if name == "replica-coordinator-restart" {
                    continue;
                }
                assert_eq!(x.observations, y.observations, "{name} s1");
                assert_eq!(x.violations.len(), y.violations.len(), "{name} s1");
                continue;
            }
            assert_eq!(x.observations, y.observations, "{name} {}", x.id);
            assert_eq!(x.violations.len(), y.violations.len(), "{name} {}", x.id);
            assert_eq!(x.observed_from, y.observed_from, "{name} {}", x.id);
        }
    }
}

#[test]
fn m2_s1_fails_for_a_replica_not_placed_after_a_restart_while_a_worker_has_room() {
    let m1 = file("replica-coordinator-restart");
    let m2 = as_m2(&m1);
    let trace = after_restart(&m2, |n| matches!(n, Note::Assigned { .. }));
    let v = violations(&m2, &trace, "s1-replicas-stay-up");
    assert!(
        v.iter()
            .any(|m| m.contains("not placed again") && m.contains("after its restart")),
        "{v:?}"
    );
    assert!(
        violations(&m1, &trace, "s1-replicas-stay-up").is_empty(),
        "m1 does not judge restarts"
    );
}

#[test]
fn m2_s1_waits_for_a_worker_before_it_judges_a_placement() {
    let m2 = as_m2(&file("replica-coordinator-restart"));
    let trace = after_restart(&m2, |n| {
        matches!(n, Note::Assigned { .. } | Note::WorkerAdded { .. })
    });
    let checked = service_check::check(&trace, &m2.probes(), m2.horizon, &m2.version.rules());
    let s1 = s1(&checked.checks);
    assert_eq!(
        s1.observations, 2,
        "the stopped replicas are still observed"
    );
    assert!(s1.violations.is_empty(), "{:?}", s1.violations);
}

#[test]
fn m2_s1_fails_for_a_restore_that_ends_a_replica() {
    let m1 = file("replica-coordinator-restart");
    let m2 = as_m2(&m1);
    let trace = edited(&m2, |t, n| match n {
        Note::RestoredJob { .. } => {
            let mut n = n.clone();
            if let Note::RestoredJob { statuses, .. } = &mut n {
                statuses[0] = Status::Succeeded;
            }
            Some((t, n))
        }
        _ => keep(t, n),
    });
    let v = violations(&m2, &trace, "s1-replicas-stay-up");
    assert!(v.iter().any(|m| m.contains("is Succeeded")), "{v:?}");
    assert!(violations(&m1, &trace, "s1-replicas-stay-up").is_empty());
}

#[test]
fn m2_takes_services_and_names_the_same_source() {
    let text = RC3.replace("computemesh-1.3.0-rc.3", "computemesh-1.3.0-rc.3+m2")
        + r#""workload":[{"at":5,"service":{"replicas":1}}],"horizon":100}"#;
    let s = CmScenario::from_json(&Json::parse(&text).unwrap()).unwrap();
    assert_eq!(s.version, Version::V1_3_0Rc3M2);
    assert_eq!(s.version.source(), Version::V1_3_0Rc3.source());
    assert_eq!(
        s.resolved().get("model").and_then(Json::as_str),
        Some("computemesh-1.3.0-rc.3+m2")
    );
}
