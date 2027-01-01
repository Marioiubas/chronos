//! The repaired log model's tests (ADR-0077): the old campaign's schedules, every kill, pause and disk error on a small
//! workload, the three waits, and the reader's refusals. Every run here is a simulated result.

use super::check::readings;
use super::writer::Strike;
use super::{Note, Step};
use crate::codeproof::scenario::{run, LogScenario, Model};
use crate::codeproof::When;
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::InvariantReport;

type Repaired = LogScenario<Strike>;

fn read(text: &str) -> Repaired {
    LogScenario::read(&Json::parse(text).unwrap()).unwrap()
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
fn result(scenario: &Repaired) -> (String, String) {
    let run = run(scenario).unwrap();
    assert_eq!(not_struck(&run.report), 0, "{}", scenario.name);
    let outcome = Strike::outcome(run.network.trace(), scenario.workload.len());
    (outcome, failed(&run.report).join(" "))
}

fn with(writers: usize, lock_wait: i64, work: &[String], faults: &str) -> Repaired {
    read(&format!(
        r#"{{"schema":"chronos-scenario/1","name":"every-step","model":"codeproof-log-1.0.0-rc.14",
            "scenario":"every-step","seed":1,"conditions":{{"jitter":0,"loss":0}},"horizon":6000,
            "cluster":{{"writers":{writers},"lock_wait":{lock_wait}}},"workload":[{}],"faults":[{faults}]}}"#,
        work.join(",")
    ))
}

fn append(at: i64, n: u32) -> String {
    format!(r#"{{"at":{at},"node":"n{n}","append":{{"kind":"policy"}}}}"#)
}

fn gate(at: i64, n: u32, serial: u32) -> String {
    format!(
        r#"{{"at":{at},"node":"n{n}","gate":{{"verdict":"accept","key":"k1","layer":"org","serial":{serial}}}}}"#
    )
}

fn verify(at: i64) -> String {
    format!(r#"{{"at":{at},"node":"n1","verify":{{}}}}"#)
}

fn kill(at: i64, when: &str, step: &str) -> String {
    format!(r#"{{"at":{at},"kind":"kill","node":"n1","{when}":"{step}"}}"#)
}

fn pause(at: i64, n: u32, step: &str, ticks: i64) -> String {
    format!(r#"{{"at":{at},"kind":"pause","node":"n{n}","before":"{step}","ticks":{ticks}}}"#)
}

fn fail(at: i64, step: &str) -> String {
    format!(r#"{{"at":{at},"kind":"fail","node":"n1","step":"{step}"}}"#)
}

/// A fixed side says nothing when its schedule never comes to the code that was repaired.
#[test]
fn the_fixed_side_of_each_corpus_entry_uses_the_repair() {
    let cases = [
        ("CPL-1", "LockTaken[command=4, taken=false]"),
        ("CPL-2", "record=policy, fresh=true, part=all]"),
        ("CPL-3", "Exited[command=2, code=2, why=clock-behind]"),
        ("CPL-4", "Exited[command=1, code=2, why=rolled-back-layer]"),
    ];
    let corpus = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/corpus"));
    let notes = |file: &str| {
        let text = std::fs::read_to_string(corpus.join(file)).unwrap();
        let text = text.replace("codeproof-log-1.0.0-rc.5", "codeproof-log-1.0.0-rc.14");
        let run = run(&read(&text)).unwrap();
        let notes = run.network.trace().iter().filter_map(|event| match event {
            TraceEvent::Observed(_, _, note) => Some(note.to_string()),
            _ => None,
        });
        notes.collect::<Vec<_>>().join("\n")
    };
    for (finding, sign) in cases {
        let entry = std::fs::read_to_string(corpus.join(format!("{finding}.json"))).unwrap();
        let entry = Json::parse(&entry).unwrap();
        let file = entry.get("scenario").and_then(|s| s.get("file"));
        let notes = notes(file.and_then(Json::as_str).unwrap());
        assert!(notes.contains(sign), "{finding}:\n{notes}");
    }
    // The first scenario of CPL-2, which the review of EXP-0121 found to be of no use here.
    let old = notes("../scenarios/codeproof-minimal/min-killed-before-newline.json");
    assert!(!old.contains("fresh=true"), "{old}");
}

// ---- the old campaign ----

/// The older campaign's files with this model's name. Each of the four repaired causes is gone; half an entry still
/// stops everybody, as the documents say; and a nameless lock does when the writer waits less than five seconds.
#[test]
fn the_old_campaigns_schedules_find_the_causes_repaired() {
    let directory = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/differential/codeproof-1.0.0-rc.5"
    );
    let mut broken = Vec::new();
    let (mut refused, mut missed) = (Vec::new(), Vec::new());
    for file in std::fs::read_dir(directory).unwrap() {
        let text = std::fs::read_to_string(file.unwrap().path()).unwrap();
        let text = text.replace("codeproof-log-1.0.0-rc.5", "codeproof-log-1.0.0-rc.14");
        match LogScenario::<Strike>::read(&Json::parse(&text).unwrap()) {
            Err(e) => refused.push(e.to_string()),
            Ok(scenario) => {
                let run = run(&scenario).unwrap();
                if not_struck(&run.report) > 0 {
                    missed.push(scenario.name.clone());
                }
                let outcome = Strike::outcome(run.network.trace(), scenario.workload.len());
                let checks = failed(&run.report).join(" ");
                if !checks.is_empty() {
                    broken.push(format!("{}: {outcome} / {checks}", scenario.name));
                }
            }
        }
    }
    assert_eq!(
        broken,
        ["half-entry: 1:0 2:killed 3:2 4:2 log:unreadable 0 / l11"]
    );
    assert_eq!(
        refused,
        ["write-newline is the end of one write with the entry: only a kill comes before it"],
        "a pause between an entry and its newline is no longer possible"
    );
    // The approval waits for the revocation now, and is refused before it comes to its pause.
    assert_eq!(missed, ["revoked-two-takeovers"]);
}

// ---- every kill ----

/// Two entries' worth of work around a fault: an append, a gate that is struck, then two appends and a verify.
fn around(fault: &str) -> Vec<String> {
    let mut work = vec![append(1, 1), gate(30, 1, 3)];
    work.extend([append(800, 1), append(1600, 1), verify(2400)]);
    assert!(!fault.is_empty());
    work
}

fn places(step: Step) -> Vec<When> {
    When::ALL
        .into_iter()
        .filter(|when| match when {
            When::During => step.is_cut_short(),
            When::After => step != Step::Exit && step != Step::WriteNewline,
            When::Before => true,
        })
        .collect()
}

/// A writer killed at every step of a gate, then two more appends. Only half an entry harms the ones after it.
#[test]
fn a_kill_harms_the_log_at_one_step_only() {
    let uncontended = [
        Step::GateRead,
        Step::LookLock,
        Step::CreateLock,
        Step::WriteLock,
        Step::TakeLock,
        Step::CheckLock,
        Step::ReadLog,
        Step::ReadClock,
        Step::PrepareDecision,
        Step::OpenLog,
        Step::WriteEntry,
        Step::WriteNewline,
        Step::Sync,
        Step::WriteDecision,
        Step::RereadLock,
        Step::RemoveLock,
        Step::Exit,
    ];
    let mut harmful = Vec::new();
    let mut kept = Vec::new();
    for step in uncontended {
        for when in places(step) {
            let place = format!("{} {}", when.word(), step.word());
            let fault = kill(30, when.word(), step.word());
            let (outcome, checks) = result(&with(1, 700, &around(&fault), &fault));
            if outcome.ends_with("0,1,2,3") {
                kept.push(place.clone());
            }
            if !checks.is_empty() {
                harmful.push(format!("{place}: {outcome} / {checks}"));
            } else {
                assert!(
                    outcome.contains("2:killed 3:0 4:0 5:0 log:valid"),
                    "{place}: {outcome}"
                );
            }
        }
    }
    assert_eq!(
        harmful,
        ["during write-entry: 1:0 2:killed 3:2 4:2 5:2 log:unreadable 0 / l11"]
    );
    // From the last byte but one on, the dead gate's decision counts.
    assert_eq!(kept.first().unwrap(), "after write-entry");
    assert_eq!(kept[1], "before write-newline");
    assert_eq!(kept.len(), 11);
}

/// Killed while it takes a dead writer's lock over, at each step. The third writer goes on.
#[test]
fn a_writer_may_die_while_it_takes_a_dead_writers_lock() {
    let mut nameless = 0;
    for dead in [
        "before write-entry",
        "during write-lock",
        "before write-lock",
    ] {
        let (when, step) = dead.split_once(' ').unwrap();
        for second in [
            Step::OpenLock,
            Step::TakeLock,
            Step::CheckLock,
            Step::TakeOver,
            Step::ReadLog,
        ] {
            for at in places(second) {
                let faults = [kill(30, when, step), kill(200, at.word(), second.word())].join(",");
                let work = [
                    append(1, 1),
                    append(30, 1),
                    append(200, 1),
                    append(1500, 1),
                    verify(3000),
                ];
                let (outcome, checks) = result(&with(1, 700, &work, &faults));
                let place = format!("{dead}, {} {}", at.word(), second.word());
                assert_eq!(checks, "", "{place}");
                assert_eq!(
                    outcome, "1:0 2:killed 3:killed 4:0 5:0 log:valid 0,1",
                    "{place}"
                );
                nameless += usize::from(step == "write-lock");
            }
        }
    }
    assert_eq!(nameless, 22);
}

// ---- every pause ----

/// Two writers, each paused before any one step, with no lock in the way, a dead writer's, or one that names nobody.
/// Nothing goes wrong, and the checker's own reading of the log agrees with every `verify-log`.
#[test]
fn no_two_pauses_let_two_writers_meet() {
    let steps = Step::ALL
        .into_iter()
        .filter(|s| *s != Step::WriteNewline && *s != Step::VerifyRead);
    let steps: Vec<Step> = steps.collect();
    let mut taken_over = 0;
    for dead in ["", "before write-entry", "before write-lock"] {
        for first in &steps {
            for second in &steps {
                let mut work = vec![append(1, 1), gate(60, 2, 3), gate(70, 3, 4)];
                let mut faults = vec![
                    pause(60, 2, first.word(), 620),
                    pause(70, 3, second.word(), 1240),
                ];
                if let Some((when, step)) = dead.split_once(' ') {
                    work.push(append(30, 1));
                    faults.push(kill(30, when, step));
                }
                work.push(verify(5000));
                let run = run(&with(3, 2500, &work, &faults.join(","))).unwrap();
                let place = format!("{dead:?} {} {}", first.word(), second.word());
                assert_eq!(failed(&run.report), Vec::<&str>::new(), "{place}");
                let read = readings(run.network.trace());
                assert_eq!(read.len(), 1, "{place}");
                assert!(read.iter().all(|(model, own)| model == own), "{place}");
                let dead_lock = run.report.checks.iter().find(|c| c.id.starts_with("l9"));
                taken_over += usize::from(dead_lock.unwrap().observations > 0);
            }
        }
    }
    assert!(taken_over > 400, "{taken_over}");
}

// ---- every disk error ----

/// Each step the disk can refuse, and then an append and a verify.
#[test]
fn a_disk_error_leaves_the_log_as_it_was_or_is_named() {
    for (faults, outcome, checks, why) in [
        (
            vec!["write-lock"],
            "1:0 2:0 3:0 4:0 log:valid 0,1,2",
            "",
            "done",
        ),
        (
            vec!["prepare-decision"],
            "1:0 2:2 3:0 4:0 log:valid 0,1",
            "",
            "not-logged",
        ),
        (
            vec!["write-entry"],
            "1:0 2:2 3:0 4:0 log:valid 0,1",
            "",
            "not-logged",
        ),
        (
            vec!["sync"],
            "1:0 2:2 3:0 4:0 log:valid 0,1",
            "",
            "not-logged",
        ),
        // Half an entry stays, and the message says so.
        (
            vec!["write-entry", "take-back"],
            "1:0 2:2 3:2 4:2 log:unreadable 0",
            "",
            "left-in-log",
        ),
        // The entry stays whole, and the message says so.
        (
            vec!["sync", "take-back"],
            "1:0 2:2 3:0 4:0 log:valid 0,1,2",
            "",
            "left-in-log",
        ),
    ] {
        let text: Vec<String> = faults.iter().map(|step| fail(30, step)).collect();
        let work = [append(1, 1), gate(30, 1, 3), append(300, 1), verify(600)];
        let scenario = with(1, 700, &work, &text.join(","));
        assert_eq!(
            result(&scenario),
            (outcome.into(), checks.into()),
            "{faults:?}"
        );
        let run = run(&scenario).unwrap();
        let ended = run.network.trace().iter().find_map(|event| match event {
            TraceEvent::Observed(
                _,
                _,
                Note::Exited {
                    command: 2, why, ..
                },
            ) => Some(*why),
            _ => None,
        });
        assert_eq!(ended.unwrap().to_string(), why, "{faults:?}");
    }
}

/// An entry goes after a line without an end, and what was taken back leaves that line as it was.
#[test]
fn a_line_without_an_end_stays_when_the_next_entry_is_taken_back() {
    let faults = [
        kill(30, "before", "write-newline"),
        fail(200, "write-entry"),
    ]
    .join(",");
    let work = [
        append(1, 1),
        append(30, 1),
        append(200, 1),
        append(400, 1),
        verify(600),
    ];
    let expected = "1:0 2:killed 3:2 4:0 5:0 log:valid 0,1,2";
    assert_eq!(
        result(&with(1, 700, &work, &faults)),
        (expected.into(), String::new())
    );
}

// ---- the waits ----

/// Nobody takes a lock file that names nobody before five seconds have passed.
#[test]
fn a_nameless_lock_costs_five_seconds() {
    for (lock_wait, outcome) in [
        (100, "1:0 2:killed 3:2 4:0 log:valid 0"),
        (470, "1:0 2:killed 3:2 4:0 log:valid 0"),
        (700, "1:0 2:killed 3:0 4:0 log:valid 0,1"),
    ] {
        let work = [append(1, 1), append(30, 1), append(60, 1), verify(2000)];
        let scenario = with(1, lock_wait, &work, &kill(30, "before", "write-lock"));
        assert_eq!(
            result(&scenario),
            (outcome.into(), String::new()),
            "{lock_wait}"
        );
    }
}

/// A clock a little behind is waited for, for as long as the writer waits at all. One further behind is refused.
#[test]
fn a_clock_behind_the_log_is_waited_for_or_refused() {
    for (by, outcome) in [
        (-300, "1:0 2:0 3:0 log:valid 0,1"),
        (-5000, "1:0 2:2 3:0 log:valid 0"),
    ] {
        let work = [append(100, 1), append(200, 1), verify(3000)];
        let fault = format!(r#"{{"at":150,"kind":"clock","node":"n1","by":{by}}}"#);
        let (found, checks) = result(&with(1, 700, &work, &fault));
        assert_eq!((found.as_str(), checks.as_str()), (outcome, ""), "{by}");
    }
}

/// The time it waited for the lock is gone when it has to wait for its clock.
#[test]
fn both_waits_share_one_patience() {
    let work = [append(1, 1), append(50, 1), append(60, 2), verify(3000)];
    for (held, by, outcome) in [
        (400, -500, "1:0 2:0 3:0 4:0 log:valid 0,1,2"),
        (400, -800, "1:0 2:0 3:2 4:0 log:valid 0,1"),
        (10, -500, "1:0 2:0 3:0 4:0 log:valid 0,1,2"),
    ] {
        let faults = format!(
            r#"{},{{"at":1,"kind":"clock","node":"n2","by":{by}}}"#,
            pause(50, 1, "write-entry", held)
        );
        let (found, checks) = result(&with(2, 700, &work, &faults));
        assert_eq!(
            (found.as_str(), checks.as_str()),
            (outcome, ""),
            "{held} {by}"
        );
    }
}

/// Two gates at once: the one with the older layer is refused under the lock, and it logs nothing.
#[test]
fn a_gate_looks_again_under_the_lock() {
    let work = [gate(1, 1, 3), gate(50, 1, 4), gate(60, 2, 5), verify(3000)];
    let scenario = with(2, 700, &work, &pause(50, 1, "create-lock", 200));
    let expected = "1:0 2:2 3:0 4:0 log:valid 0,1";
    assert_eq!(result(&scenario), (expected.into(), String::new()));
}

// ---- the file ----

/// The seed draws how long each step takes, and nothing else.
#[test]
fn a_run_is_its_seed() {
    let mut scenario = with(2, 700, &[append(1, 1), append(1, 2)], "");
    scenario.jitter = 5;
    let digest = |s: &Repaired| run(s).unwrap().trace_sha256;
    assert_eq!(digest(&scenario), digest(&scenario));
    let first = digest(&scenario);
    scenario.seed = 2;
    assert_ne!(first, digest(&scenario));
}

#[test]
fn the_resolved_values_read_back_as_the_same_scenario() {
    let faults = [
        kill(1, "before", "write-newline"),
        pause(2, 2, "take-lock", 7),
        fail(3, "sync"),
        r#"{"at":4,"kind":"clock","node":"n1","by":-3}"#.into(),
    ];
    let work = [append(1, 1), gate(2, 2, 3), verify(9)];
    let scenario = with(2, 700, &work, &faults.join(","));
    assert_eq!(read(&scenario.resolved().pretty()), scenario);
}

#[test]
fn the_reader_refuses_what_the_model_cannot_mean() {
    for (fault, says) in [
        (
            pause(1, 1, "write-newline", 5),
            "only a kill comes before it",
        ),
        (
            kill(1, "after", "write-newline"),
            "only a kill comes before it",
        ),
        (kill(1, "before", "read-holder"), "Unknown step read-holder"),
        (
            kill(1, "during", "sync"),
            "only write-lock, take-over, write-entry can",
        ),
        (kill(1, "after", "exit"), "After its exit"),
        (fail(1, "exit"), "An error of the disk strikes one of"),
        (
            fail(1, "sync").replace("\"step\"", "\"before\""),
            "Unknown key before",
        ),
        (
            r#"{"at":1,"kind":"crash","node":"n1"}"#.into(),
            "the faults are kill, pause, fail, clock",
        ),
    ] {
        let valid = with(1, 700, &[append(1, 1)], "").resolved().pretty();
        let text = valid.replacen("\"faults\": []", &format!("\"faults\": [{fault}]"), 1);
        assert_ne!(text, valid);
        let error = LogScenario::<Strike>::read(&Json::parse(&text).unwrap()).unwrap_err();
        assert!(error.to_string().contains(says), "{fault}: {error}");
    }
}
