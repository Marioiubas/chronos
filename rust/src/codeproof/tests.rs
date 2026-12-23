//! The CodeProof log model's tests (ADR-0069, L1): the committed scenarios against what the hand trials showed, every
//! kill and pause on a small workload, and the reader's refusals. Every run here is a simulated result.

use super::check::readings;
use super::outcome::outcome;
use super::scenario::{run, LogScenario};
use super::{Step, When};
use crate::evidence::Json;
use crate::scenario::report::InvariantReport;

fn read(text: &str) -> LogScenario {
    LogScenario::from_json(&Json::parse(text).unwrap()).unwrap()
}

/// The first part of each failed check's id, in the checks' order.
fn failed(report: &InvariantReport) -> Vec<&str> {
    let bad = report.checks.iter().filter(|c| c.status() == "fail");
    bad.map(|c| c.id.split('-').next().unwrap()).collect()
}

fn not_struck(report: &InvariantReport) -> i128 {
    let measured = &report.extra.as_ref().unwrap().measurements;
    let count = measured.get("faults_not_struck").unwrap();
    count.as_int().unwrap()
}

/// Its outcome and failed checks. A fault that missed its step would make the scenario something else.
fn result(scenario: &LogScenario) -> (String, String) {
    let run = run(scenario).unwrap();
    assert_eq!(not_struck(&run.report), 0, "{}", scenario.name);
    let outcome = outcome(run.network.trace(), scenario.workload.len());
    (outcome, failed(&run.report).join(" "))
}

macro_rules! committed {
    ($name:literal) => {
        read(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/scenarios/codeproof/",
            $name,
            ".json"
        )))
    };
}

/// ADR-0069's table: the exit statuses, `verify-log`'s verdicts and the sequence numbers the trials gave.
#[test]
fn the_model_gives_what_the_trials_showed() {
    for (scenario, outcome, checks) in [
        // Append, append with the clock back: 0. Verify: 1. Append: 2.
        (
            committed!("t1-clock-back"),
            "1:0 2:0 3:1 4:2 5:1 log:INVALID 0,1",
            "l3",
        ),
        // Killed; verify: 0. Append: 0. Verify: 2. Append: 2.
        (
            committed!("t2-killed-before-newline"),
            "1:0 2:killed 3:0 4:0 5:2 6:2 log:unreadable 0,1,2",
            "l1 l3 l4",
        ),
        (
            committed!("t3-half-entry"),
            "1:0 2:killed 3:2 4:2 log:unreadable 0",
            "l4",
        ),
        // Both takeovers report success, as entry 1.
        (
            committed!("t4-two-takeovers"),
            "1:0 2:killed 3:0 4:0 5:1 log:INVALID 0,1,1",
            "l2 l3",
        ),
        (
            committed!("t5-empty-lock"),
            "1:0 2:killed 3:2 4:0 log:valid 0",
            "l4",
        ),
        (
            committed!("t5-unreadable-lock"),
            "1:0 2:killed 3:2 4:0 log:valid 0",
            "l4",
        ),
        (
            committed!("gate-after-clock-back"),
            "1:0 2:0 3:2 log:INVALID 0,1",
            "l3",
        ),
        (
            committed!("gate-cannot-lock"),
            "1:0 2:killed 3:2 4:0 log:valid 0",
            "l4",
        ),
    ] {
        let name = scenario.name.clone();
        assert_eq!(result(&scenario), (outcome.into(), checks.into()), "{name}");
    }
}

#[test]
fn the_three_controls_break_no_check() {
    for (scenario, outcome) in [
        (
            committed!("control-two-appends"),
            "1:0 2:0 3:0 log:valid 0,1",
        ),
        (
            committed!("control-same-delays"),
            "1:0 2:0 3:0 4:0 log:valid 0,1,2",
        ),
        (
            committed!("control-no-delays"),
            "1:0 2:killed 3:0 4:0 5:0 log:valid 0,1,2",
        ),
    ] {
        let name = scenario.name.clone();
        assert_eq!(result(&scenario), (outcome.into(), String::new()), "{name}");
    }
}

/// What nobody has tried on CodeProof itself: predictions of the model, and no findings.
#[test]
fn the_untried_scenarios_give_what_the_source_says() {
    for (scenario, outcome, checks) in [
        // The gate accepts, and its decision shares a line with the dead writer's entry.
        (
            committed!("gate-joins-line"),
            "1:0 2:killed 3:0 4:2 log:unreadable 0,1,2",
            "l1 l3 l6",
        ),
        (
            committed!("revoked-while-waiting"),
            "1:0 2:2 3:0 4:2 5:0 log:valid 0,1",
            "",
        ),
        (
            committed!("revoked-two-takeovers"),
            "1:0 2:killed 3:0 4:0 5:1 log:INVALID 0,1,1",
            "l2 l3 l5",
        ),
        (committed!("floors-one-gate"), "1:0 2:2 3:0 log:valid 0", ""),
        (
            committed!("floors-two-gates"),
            "1:0 2:0 3:0 4:0 log:valid 0,1,2",
            "l7b",
        ),
    ] {
        let name = scenario.name.clone();
        assert_eq!(result(&scenario), (outcome.into(), checks.into()), "{name}");
    }
}

// ---- every kill, every pause ----

/// Two entries' worth of work around a fault: an append, a gate that is struck, then `then` appends in turn.
fn struck(faults: &str, then: usize) -> LogScenario {
    let mut work = vec![
        r#"{"at":1,"node":"n1","append":{"kind":"policy"}}"#.to_string(),
        r#"{"at":20,"node":"n1","gate":{"verdict":"accept","key":"k1"}}"#.to_string(),
    ];
    for i in 0..then {
        let at = 60 + 30 * i;
        work.push(format!(
            r#"{{"at":{at},"node":"n1","append":{{"kind":"policy"}}}}"#
        ));
    }
    work.push(r#"{"at":900,"node":"n1","verify":{}}"#.into());
    with(1, &work, faults)
}

fn with(writers: usize, work: &[String], faults: &str) -> LogScenario {
    read(&format!(
        r#"{{"schema":"chronos-scenario/1","name":"every-step","model":"codeproof-log-1.0.0-rc.5",
            "scenario":"every-step","seed":1,"conditions":{{"jitter":0,"loss":0}},
            "cluster":{{"writers":{writers},"lock_wait":300}},"workload":[{}],"faults":[{faults}]}}"#,
        work.join(",")
    ))
}

/// A writer killed at each step of a gate, then two more appends. Only three kills leave something behind that the next
/// writers cannot pass: a lock that names nobody, half an entry, and an entry without its newline.
#[test]
fn a_kill_harms_the_log_at_three_steps_only() {
    let uncontended = [
        Step::GateRead,
        Step::WriteDecision,
        Step::CreateLock,
        Step::WriteLock,
        Step::ReadLog,
        Step::WriteEntry,
        Step::WriteNewline,
        Step::Sync,
        Step::RereadLock,
        Step::RemoveLock,
        Step::Exit,
    ];
    let mut harmful = Vec::new();
    for step in uncontended {
        for when in When::ALL {
            let possible = match when {
                When::During => step.is_cut_short(),
                When::After => step != Step::Exit,
                When::Before => true,
            };
            if !possible {
                continue;
            }
            let place = format!("{} {}", when.word(), step.word());
            let fault = format!(
                r#"{{"at":20,"kind":"kill","node":"n1","{}":"{}"}}"#,
                when.word(),
                step.word()
            );
            let (outcome, checks) = result(&struck(&fault, 2));
            if !checks.is_empty() {
                harmful.push(format!("{place}: {outcome} / {checks}"));
            }
        }
    }
    let lock = "1:0 2:killed 3:2 4:2 5:0 log:valid 0 / l4";
    let line = "1:0 2:killed 3:0 4:2 5:2 log:unreadable 0,1,2 / l1 l3 l4";
    assert_eq!(
        harmful,
        [
            format!("after create-lock: {lock}"),
            format!("before write-lock: {lock}"),
            format!("during write-lock: {lock}"),
            "during write-entry: 1:0 2:killed 3:2 4:2 5:2 log:unreadable 0 / l4".into(),
            format!("after write-entry: {line}"),
            format!("before write-newline: {line}"),
        ]
    );
}

/// Two writers, each paused before any one step, with or without a dead writer's lock in the way. The lock keeps them
/// apart in every run without a dead lock. With one, whatever goes wrong comes with two holders. The checker's own
/// reading of the log agrees with every `verify-log`.
#[test]
fn only_a_dead_lock_lets_two_paused_writers_meet() {
    let append =
        |at: i64, n: u32| format!(r#"{{"at":{at},"node":"n{n}","append":{{"kind":"policy"}}}}"#);
    let pause = |at: i64, n: u32, step: Step, ticks: i64| {
        format!(
            r#"{{"at":{at},"kind":"pause","node":"n{n}","before":"{}","ticks":{ticks}}}"#,
            step.word()
        )
    };
    let mut forked = 0;
    for dead in [false, true] {
        for first in Step::ALL {
            for second in Step::ALL {
                let mut work = vec![append(1, 1), append(40, 2), append(50, 3)];
                let mut faults = vec![pause(40, 2, first, 100), pause(50, 3, second, 200)];
                if dead {
                    work.push(append(20, 1));
                    faults.push(
                        r#"{"at":20,"kind":"kill","node":"n1","before":"write-entry"}"#.into(),
                    );
                }
                work.push(r#"{"at":900,"node":"n1","verify":{}}"#.into());
                let run = run(&with(3, &work, &faults.join(","))).unwrap();
                let failed = failed(&run.report);
                let place = format!("dead={dead} {} {}", first.word(), second.word());
                assert!(dead || failed.is_empty(), "{place}: {failed:?}");
                assert!(failed.is_empty() || failed.contains(&"l2"), "{place}");
                forked += usize::from(failed.contains(&"l3"));
                let read = readings(run.network.trace());
                assert_eq!(read.len(), 1, "{place}");
                assert!(read.iter().all(|(model, own)| model == own), "{place}");
            }
        }
    }
    assert!(forked > 0);
}

/// ADR-0069 L3: generated schedules showed `l3` blaming an append for what another writer did before it had exited. The
/// first writer has done its work when the second is killed halfway through an entry.
#[test]
fn an_append_is_not_blamed_for_a_later_writers_damage() {
    let work = [
        r#"{"at":1,"node":"n1","append":{"kind":"policy"}}"#.to_string(),
        r#"{"at":20,"node":"n2","append":{"kind":"policy"}}"#.to_string(),
        r#"{"at":200,"node":"n2","append":{"kind":"policy"}}"#.to_string(),
    ];
    let faults = r#"{"at":1,"kind":"pause","node":"n1","before":"exit","ticks":100},
        {"at":20,"kind":"kill","node":"n2","during":"write-entry"}"#;
    let expected = "1:0 2:killed 3:2 log:unreadable 0";
    assert_eq!(
        result(&with(2, &work, faults)),
        (expected.into(), "l4".into())
    );
}

/// The seed draws how long each step takes, and nothing else.
#[test]
fn a_run_is_its_seed() {
    let mut scenario = committed!("control-no-delays");
    let text = |s: &LogScenario| run(s).unwrap().trace_sha256;
    let first = text(&scenario);
    scenario.seed = 2;
    assert_ne!(first, text(&scenario), "the header names the seed");
    scenario.jitter = 5;
    let ticks = |s: &LogScenario| {
        let trace = run(s).unwrap().network.trace().len();
        (trace, text(s))
    };
    assert_eq!(ticks(&scenario), ticks(&scenario));
}

#[test]
fn the_resolved_values_read_back_as_the_same_scenario() {
    for scenario in [
        committed!("t1-clock-back"),
        committed!("t3-half-entry"),
        committed!("t4-two-takeovers"),
        committed!("revoked-while-waiting"),
        committed!("floors-two-gates"),
    ] {
        let again = LogScenario::from_json(&scenario.resolved()).unwrap();
        assert_eq!(again, scenario);
    }
}

#[test]
fn the_reader_refuses_what_the_model_cannot_mean() {
    let valid = r#"{"schema":"chronos-scenario/1","name":"x","model":"codeproof-log-1.0.0-rc.5","scenario":"x","seed":1,"conditions":{"jitter":0,"loss":0},"cluster":{"writers":2},"workload":[{"at":1,"node":"n1","append":{"kind":"policy"}}],"faults":[{"at":1,"kind":"kill","node":"n1","before":"sync"}]}"#;
    read(valid);
    let policy = r#"{"kind":"policy"}"#;
    let kill = r#""before":"sync""#;
    for (from, to, says) in [
        (r#""loss":0"#, r#""loss":1"#, "loss must be 0"),
        (r#""loss":0"#, r#""loss":0,"drift":1"#, "Unknown key drift"),
        (r#""writers":2"#, r#""writers":4"#, "writers must be 1 to 3"),
        (r#""writers":2"#, r#""workers":2"#, "Unknown key workers"),
        (
            r#""node":"n1","append""#,
            r#""node":"n3","append""#,
            "Unknown node n3",
        ),
        (policy, r#"{"kind":"note"}"#, "Unknown kind note"),
        (policy, r#"{"kind":"revocation"}"#, "names the key"),
        (policy, r#"{"kind":"policy","serial":1}"#, "belong together"),
        (
            policy,
            r#"{"kind":"policy","key":"k","layer":"org","serial":1}"#,
            "Only a decision has a layer",
        ),
        (
            policy,
            r#"{"kind":"policy","key":"a b"}"#,
            "key is one word",
        ),
        (
            r#""append":{"kind":"policy"}"#,
            r#""append":{"kind":"policy"},"verify":{}"#,
            "one of append, gate and verify",
        ),
        (
            r#""append":{"kind":"policy"}"#,
            r#""gate":{"verdict":"yes"}"#,
            "Unknown verdict yes",
        ),
        (kill, r#""before":"fsync""#, "Unknown step fsync"),
        (kill, r#""before":"sync","after":"sync""#, "names one step"),
        (kill, r#""ticks":1"#, "Unknown key ticks"),
        (kill, r#""during":"sync""#, "can be half done"),
        (kill, r#""after":"exit""#, "After its exit"),
        (
            r#""kind":"kill""#,
            r#""kind":"crash""#,
            "Unknown fault crash",
        ),
    ] {
        let text = valid.replacen(from, to, 1);
        assert_ne!(text, valid, "{from}");
        let error = LogScenario::from_json(&Json::parse(&text).unwrap()).unwrap_err();
        assert!(error.to_string().contains(says), "{to}: {error}");
    }
}
