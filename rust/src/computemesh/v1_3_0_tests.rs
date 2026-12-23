//! `computemesh-1.3.0` (ADR-0065): rc.9+m2's rules under the released revision's name, and the held disk. Each rule of
//! the hold is shown by a schedule on either side of it. Every run is a simulated result.

use super::scenario::{run, CmRun, CmScenario};
use super::{Note, Rules, Version, BUSY_TIMEOUT};
use crate::network::TraceEvent;
use crate::scenario::report::INVARIANT;

const V: Version = Version::V1_3_0;

fn file(name: &str) -> String {
    let root = env!("CARGO_MANIFEST_DIR");
    std::fs::read_to_string(format!("{root}/differential/1.3.0/{name}.json")).unwrap()
}

/// A scenario of one worker with the given workload and faults, under `version`.
fn read(version: Version, workload: &str, faults: &str) -> crate::error::Result<CmScenario> {
    let text = format!(
        r#"{{"schema":"chronos-scenario/1","name":"held","model":"computemesh-1.3.0","scenario":"held","seed":1,
        "conditions":{{"jitter":0,"loss":0}},"cluster":{{"workers":1,"slots":2}},"horizon":300,
        "workload":[{workload}],"faults":[{faults}]}}"#
    );
    CmScenario::read_as(&text, version)
}

fn error(version: Version, faults: &str) -> String {
    read(version, "", faults).unwrap_err().to_string()
}

fn notes(run: &CmRun) -> impl Iterator<Item = (i64, &Note)> {
    run.network.trace().iter().filter_map(|e| match e {
        TraceEvent::Observed(t, _, n) => Some((t.ticks() as i64, n)),
        _ => None,
    })
}

/// `(tick, note)` of every commit, wait and submission outcome, as the trace words them.
fn persister(faults: &str, submits: &[i64]) -> Vec<String> {
    let work: Vec<String> = submits
        .iter()
        .map(|at| format!(r#"{{"at":{at},"submit":{{"tasks":1}}}}"#))
        .collect();
    let r = run(&read(V, &work.join(","), faults).unwrap()).unwrap();
    notes(&r)
        .filter_map(|(t, n)| match n {
            Note::CommitBlocked { batches, alone } => {
                Some(format!("{t} blocked {batches} alone={alone}"))
            }
            Note::Committed {
                transactions,
                lost,
                jobs,
                ..
            } if *lost > 0 || !jobs.is_empty() => {
                Some(format!("{t} committed {transactions} lost {lost} {jobs:?}"))
            }
            Note::Submitted { job, .. } => Some(format!("{t} job {job}")),
            Note::SubmitFailed { job } => Some(format!("{t} job {job} failed")),
            _ => None,
        })
        .collect()
}

fn hold(from: i64, to: i64) -> String {
    format!(r#"{{"at":{from},"kind":"commit-hold"}},{{"at":{to},"kind":"commit-release"}}"#)
}

fn failures(run: &CmRun) -> Vec<&'static str> {
    let checks = run.report.checks.iter();
    let failed = checks.filter(|c| c.kind == INVARIANT && !c.violations.is_empty());
    failed.map(|c| c.id).collect()
}

/// The versions before 1.3.0.
fn earlier() -> impl Iterator<Item = Version> {
    Version::ALL.into_iter().take_while(|v| *v != V)
}

#[test]
fn its_rules_are_rc9_m2_s_plus_the_held_disk() {
    let expected = Rules {
        disk_holds: true,
        ..Version::V1_3_0Rc9M2.rules()
    };
    assert_eq!(V.rules(), expected);
    assert!(earlier().all(|v| !v.rules().disk_holds));
}

/// Every rc.9+m2 scenario gives the same trace under the new name: only the pin and the new faults differ.
#[test]
fn it_runs_rc9_m2_s_scenarios_the_same() {
    let root = env!("CARGO_MANIFEST_DIR");
    let mut compared = 0;
    for entry in std::fs::read_dir(format!("{root}/differential/rc9-m2")).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        for seed in 1..=5 {
            let of = |version| {
                let mut s = CmScenario::read_as(&text, version).unwrap();
                s.seed = seed;
                run(&s).unwrap().trace_text
            };
            assert_eq!(of(V), of(Version::V1_3_0Rc9M2));
            compared += 1;
        }
    }
    assert_eq!(compared, 50);
}

/// The hold ends within one attempt: the commit is late and nothing else. One release tick later is past the first
/// attempt, so the batch is tried once more on its own.
#[test]
fn a_released_disk_only_delays_the_commit() {
    assert_eq!(BUSY_TIMEOUT, 20);
    assert_eq!(
        persister(&hold(25, 40), &[30]),
        [
            "31 blocked 1 alone=false",
            "40 committed 1 lost 0 [1]",
            "40 job 1"
        ]
    );
    // The release in the attempt's last tick is in time: SQLite looks once more as its timeout ends.
    assert_eq!(
        persister(&hold(25, 51), &[30]),
        [
            "31 blocked 1 alone=false",
            "51 committed 1 lost 0 [1]",
            "51 job 1"
        ]
    );
    assert_eq!(
        persister(&hold(25, 52), &[30]),
        [
            "31 blocked 1 alone=false",
            "51 blocked 1 alone=true",
            "52 committed 1 lost 0 [1]",
            "52 job 1"
        ]
    );
}

/// Two waits of 5 s, and then the batch fails: 10 s and not 5, as `persist.rs` retries a failed group batch by batch.
#[test]
fn a_disk_held_past_both_waits_fails_the_batch() {
    assert_eq!(
        persister(&hold(25, 71), &[30]).last().unwrap(),
        "71 job 1",
        "in time for the second wait's last look"
    );
    assert_eq!(
        persister(&hold(25, 72), &[30]),
        [
            "31 blocked 1 alone=false",
            "51 blocked 1 alone=true",
            "71 committed 0 lost 1 []",
            "71 job 1 failed"
        ]
    );
}

/// A group of two waits together once and then in turn: the first batch fails while the second still has its own 5 s.
/// A batch queued during the wait is in the next group, with two waits of its own.
#[test]
fn a_group_s_batches_wait_in_turn_and_later_ones_start_over() {
    assert_eq!(
        persister(&hold(25, 80), &[30, 30, 40]),
        [
            "31 blocked 2 alone=false",
            "51 blocked 2 alone=true",
            "71 committed 0 lost 1 []",
            "71 job 1 failed",
            "71 blocked 1 alone=true",
            "80 committed 1 lost 0 [2]",
            "80 job 2",
            "81 committed 1 lost 0 [3]",
            "81 job 3"
        ]
    );
}

/// A crash ends the wait: the process and its queue are gone, and the next one starts with a free disk.
#[test]
fn a_crash_while_blocked_loses_the_waiting_batches() {
    let crash = r#",{"at":35,"kind":"crash","node":"n1"},{"at":60,"kind":"recover","node":"n1"}"#;
    assert_eq!(
        persister(&(hold(25, 50) + crash), &[30, 70]),
        [
            "31 blocked 1 alone=false",
            "71 committed 1 lost 0 [1]",
            "71 job 1"
        ]
    );
}

#[test]
fn holds_take_turns_and_every_hold_ends() {
    let turns = "take turns, hold first, each at its own tick";
    assert!(error(V, r#"{"at":9,"kind":"commit-release"}"#).contains(turns));
    assert!(error(V, r#"{"at":9,"kind":"commit-hold"}"#).contains("needs a commit-release"));
    assert!(error(V, &hold(9, 9)).contains(turns));
    assert!(error(V, &format!("{},{}", hold(9, 20), hold(15, 30))).contains(turns));
    assert!(error(V, &format!("{},{}", hold(9, 20), hold(20, 30))).contains(turns));
    assert!(error(V, r#"{"at":9,"kind":"commit-hold","node":"n1"}"#).contains("has no node"));
    assert!(read(V, "", &format!("{},{}", hold(9, 20), hold(21, 30))).is_ok());
}

/// What the model does not say: a coordinator that starts, or a machine that loses power, while the disk is held.
#[test]
fn the_coordinator_neither_starts_nor_loses_power_while_its_disk_is_held() {
    let down = |kind: &str, at: i64, node: &str| {
        let faults = hold(50, 80);
        format!(
            r#"{faults},{{"at":40,"kind":"crash","node":"{node}"}},{{"at":{at},"kind":"{kind}","node":"{node}"}}"#
        )
    };
    for kind in ["recover", "power-loss"] {
        for at in [50, 65, 80] {
            assert!(error(V, &down(kind, at, "n1")).contains("while its disk is held"));
        }
        assert!(read(V, "", &down(kind, 49, "n1")).is_ok());
        assert!(read(V, "", &down(kind, 81, "n1")).is_ok());
        assert!(read(V, "", &down(kind, 65, "n2")).is_ok());
    }
    // A fault moved after the file was read, as a sweep moves one, is caught by the run.
    let mut s = read(V, "", &down("recover", 81, "n1")).unwrap();
    s.faults[3] = s.faults[3].with_at(80);
    assert!(run(&s).err().unwrap().to_string().contains("held"));
}

/// Every earlier name refuses the two kinds in the words it always had.
#[test]
fn the_earlier_names_do_not_know_the_held_disk() {
    let known = "the kinds are crash, power-loss, recover, partition, heal, replica-exit, health-fail, health-pass";
    for version in earlier() {
        let e = error(version, r#"{"at":9,"kind":"commit-hold"}"#);
        assert!(
            e.ends_with(&format!("Unknown fault kind commit-hold; {known}")),
            "{e}"
        );
    }
    let e = error(V, r#"{"at":9,"kind":"other"}"#);
    assert!(
        e.ends_with(&format!("{known}, commit-hold, commit-release")),
        "{e}"
    );
}

/// The 23 scenarios of ADR-0065 with the service checks each exercises, and what fails: s1 in the one built to show
/// finding C1-1, and nothing else.
#[test]
fn the_scenarios_exercise_their_checks_and_only_the_unsaved_stop_fails() {
    let new = [
        ("service-stop-while-held", "s3 s3c s6"),
        ("replica-unhealthy-coordinator-restart", "s1 s3 s3c s4 s5"),
        ("replica-unhealthy-commit-held", "s1 s2 s3 s3c s4 s5"),
        ("service-stop-not-saved", "s1 s3 s3c s4 s5 s6"),
    ];
    let root = env!("CARGO_MANIFEST_DIR");
    let mut seen = 0;
    for entry in std::fs::read_dir(format!("{root}/differential/1.3.0")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        let r = run(&CmScenario::read_as(&file(&name), V).unwrap()).unwrap();
        let expected: &[&str] = match name.as_str() {
            "service-stop-not-saved" => &["s1-replicas-stay-up"],
            _ => &[],
        };
        assert_eq!(failures(&r), expected, "{name}");
        if let Some((_, checks)) = new.iter().find(|(n, _)| *n == name) {
            let ids = r.report.checks.iter().filter(|c| c.observations > 0);
            let ids = ids.filter_map(|c| c.id.strip_prefix('s')?.split('-').next());
            let mut ids: Vec<String> = ids.map(|n| format!("s{n}")).collect();
            ids.sort();
            assert_eq!(&ids.join(" "), checks, "{name}");
        }
        seen += 1;
    }
    assert_eq!(seen, 23);
}

/// What each new scenario is for happens in it, at the ticks its description gives.
#[test]
fn the_new_scenarios_reach_what_they_are_for() {
    let of = |name: &str| run(&CmScenario::read_as(&file(name), V).unwrap()).unwrap();
    let at = |r: &CmRun, f: &dyn Fn(&Note) -> bool| -> Vec<i64> {
        notes(r).filter(|(_, n)| f(n)).map(|(t, _)| t).collect()
    };
    let started = |n: &Note| matches!(n, Note::ReplicaStarted { .. });
    let blocked = |n: &Note| matches!(n, Note::CommitBlocked { .. });

    let r = of("service-stop-while-held");
    assert_eq!(at(&r, &|n| matches!(n, Note::Assigned { .. })), [14]);
    assert_eq!(at(&r, &blocked), [15]);
    let released = |n: &Note| matches!(n, Note::Unstarted { how, .. } if *how == "released");
    assert_eq!(at(&r, &released), [24]);
    assert_eq!(at(&r, &started), [] as [i64; 0]);

    let r = of("replica-unhealthy-commit-held");
    assert_eq!(at(&r, &blocked), [121, 141, 166]);
    let retried = |n: &Note| matches!(n, Note::Unstarted { how, .. } if *how == "retry");
    assert_eq!(at(&r, &retried), [161]);
    assert_eq!(at(&r, &started), [8, 169]);

    let r = of("service-stop-not-saved");
    assert_eq!(at(&r, &|n| matches!(n, Note::CancelFailed { .. })), [101]);
    let restored = notes(&r).find_map(|(t, n)| match n {
        Note::RestoredJob { .. } => Some(format!("{t} {n}")),
        _ => None,
    });
    let restored = restored.unwrap();
    assert!(
        restored.starts_with("150 ")
            && restored.contains("cancelled=false")
            && restored.contains("statuses=C"),
        "{restored}"
    );
    assert_eq!(at(&r, &started), [8]);
}
