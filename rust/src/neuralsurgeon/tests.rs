//! The NeuralSurgeon model's tests (ADR-0073, N1): the committed scenarios against what the trials showed, a kill, a
//! pause and a full disk at every step, and the reader's refusals. Every run here is a simulated result.

use super::outcome::outcome;
use super::program::{Place, Strike};
use super::rebuilt::Rebuilt;
use super::scenario::{run, Fault, RunScenario, Work};
use super::{
    Cause, Command, End, File, Finding, Note, Scheduler, Settings, Step, Version, When, Why,
};
use crate::core::NodeId;
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::InvariantReport;
use std::collections::{BTreeMap, BTreeSet};

fn read(text: &str) -> RunScenario {
    RunScenario::from_json(&Json::parse(text).unwrap()).unwrap()
}

/// The first part of each failed check's id, in the checks' order.
fn failed(report: &InvariantReport) -> Vec<&str> {
    let bad = report.checks.iter().filter(|c| c.status() == "fail");
    bad.map(|c| c.id.split('-').next().unwrap()).collect()
}

fn measured(report: &InvariantReport, name: &str) -> i128 {
    let measured = &report.extra.as_ref().unwrap().measurements;
    measured.get(name).unwrap().as_int().unwrap()
}

/// Its outcome and failed checks, if every fault struck.
fn struck(scenario: &RunScenario) -> Option<(String, String)> {
    let run = run(scenario).unwrap();
    let outcome = outcome(run.network.trace(), scenario.workload.len());
    assert!(
        !outcome.contains("running "),
        "{outcome}: the horizon is too near"
    );
    (measured(&run.report, "faults_not_struck") == 0)
        .then(|| (outcome, failed(&run.report).join(" ")))
}

fn under(scenario: &RunScenario, version: Version) -> RunScenario {
    let mut scenario = scenario.clone();
    scenario.settings.version = version;
    scenario
}

fn settings(version: Version) -> Settings {
    Settings {
        version,
        steps: 7,
        scheduler: Scheduler::None,
        snapshot_every: 2,
        keep_snapshots: 2,
        flush_every: 2,
        queue: 100,
        bad_step: None,
    }
}

fn scenario(settings: Settings, workload: &[(u32, Command)]) -> RunScenario {
    let work = |(node, line): &(u32, Command)| Work {
        at: 1,
        node: NodeId::of(*node),
        line: line.clone(),
    };
    RunScenario {
        name: "tried".into(),
        scenario: "tried".into(),
        seed: 1,
        jitter: 0,
        nodes: workload.iter().map(|(n, _)| i64::from(*n)).max().unwrap(),
        settings,
        horizon: 5_000,
        workload: workload.iter().map(work).collect(),
        faults: Vec::new(),
        description: None,
    }
}

fn train(run: &str) -> Command {
    Command::Train {
        run: run.into(),
        end: None,
    }
}

fn resume(from: &str, step: Option<i64>, run: &str) -> Command {
    Command::Resume {
        from: from.into(),
        step,
        run: run.into(),
        end: None,
    }
}

fn ends(line: Command, after: i64, by: Cause) -> Command {
    let ended = Some(End { after, by });
    match line {
        Command::Train { run, .. } => Command::Train { run, end: ended },
        Command::Resume {
            from, step, run, ..
        } => Command::Resume {
            from,
            step,
            run,
            end: ended,
        },
        other => other,
    }
}

fn analyze(run: &str) -> Command {
    Command::Analyze { run: run.into() }
}

fn judge(run: &str) -> Command {
    Command::Judge { run: run.into() }
}

fn hash(adapter: &str) -> Command {
    Command::Hash {
        adapter: adapter.into(),
    }
}

fn register(adapter: &str, name: &str) -> Command {
    Command::Register {
        adapter: adapter.into(),
        name: Some(name.into()),
    }
}

/// Every place with a number up to this one. Not every program comes to each.
fn places(version: Version, highest: i64) -> impl Iterator<Item = Place> {
    let steps = Step::of(version).into_iter();
    steps.flat_map(move |step| {
        (0..=highest).map(move |number| Place {
            step,
            number: Some(number),
        })
    })
}

/// One fault more in a scenario, on its first program.
fn with(scenario: &RunScenario, strike: Strike) -> RunScenario {
    let mut scenario = scenario.clone();
    let node = NodeId::of(1);
    scenario.faults.push(Fault { node, strike });
    scenario
}

/// Runs each scenario whose faults all strike, and counts them by the checks that failed.
fn by_checks(scenarios: impl Iterator<Item = RunScenario>) -> BTreeMap<String, usize> {
    let mut seen = BTreeMap::new();
    for (_, checks) in scenarios.filter_map(|s| struck(&s)) {
        *seen.entry(checks).or_insert(0) += 1;
    }
    seen
}

fn kills(w: &RunScenario) -> impl Iterator<Item = RunScenario> + '_ {
    When::ALL.into_iter().flat_map(move |when| {
        places(w.settings.version, 8).map(move |place| with(w, Strike::Kill { at: 1, when, place }))
    })
}

fn pauses(w: &RunScenario) -> impl Iterator<Item = RunScenario> + '_ {
    [1, 2, 3, 5, 8, 13, 21, 34, 55]
        .into_iter()
        .flat_map(move |ticks| {
            places(w.settings.version, 8).map(move |before| {
                with(
                    w,
                    Strike::Pause {
                        at: 1,
                        before,
                        ticks,
                    },
                )
            })
        })
}

/// The disk is full from before each write on: for good, and until before each other write.
fn full_disks(w: &RunScenario) -> impl Iterator<Item = RunScenario> + '_ {
    let writes: Vec<Place> = places(w.settings.version, 8)
        .filter(|p| {
            matches!(
                p.step,
                Step::Write(_) | Step::AppendEvent | Step::CloseEvents | Step::FillCopy
            )
        })
        .collect();
    let ends: Vec<Option<Place>> = std::iter::once(None)
        .chain(writes.iter().copied().map(Some))
        .collect();
    writes.into_iter().flat_map(move |before| {
        let full = move |until| Strike::Full {
            at: 1,
            before,
            until,
        };
        ends.clone()
            .into_iter()
            .map(move |until| with(w, full(until)))
    })
}

/// One program that trains, is judged, resumed, and resumed again.
fn one_program(version: Version, scheduler: Scheduler) -> RunScenario {
    let mut settings = settings(version);
    settings.scheduler = scheduler;
    let lines = [
        train("r"),
        judge("r"),
        resume("r", None, "again"),
        resume("again", None, "more"),
    ];
    scenario(settings, &lines.map(|line| (1, line)))
}

/// Two programs that train under one name, and a judge of both runs.
fn two_trainings(version: Version) -> RunScenario {
    let mut settings = settings(version);
    settings.scheduler = Scheduler::Cosine;
    let workload = [
        (1, train("r")),
        (2, train("r")),
        (1, judge("r")),
        (1, judge("r-2")),
    ];
    scenario(settings, &workload)
}

/// Two programs that register: two adapters under one name with and without known digests, and one adapter twice.
fn registrations(version: Version) -> [RunScenario; 4] {
    let two = [(1, register("x", "a")), (2, register("y", "a"))];
    let known = [
        (1, hash("x")),
        (1, hash("y")),
        (1, register("x", "a")),
        (2, hash("z")),
        (2, hash("z")),
        (2, register("y", "a")),
    ];
    let same = [
        (1, register("x", "a")),
        (2, register("x", "a")),
        (1, register("x", "a")),
    ];
    let renamed = [(1, register("x", "a")), (2, register("x", "b"))];
    let s = settings(version);
    [
        scenario(s.clone(), &two),
        scenario(s.clone(), &known),
        scenario(s.clone(), &same),
        scenario(s, &renamed),
    ]
}

macro_rules! committed {
    ($name:literal) => {
        read(include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/scenarios/neuralsurgeon/",
            $name,
            ".json"
        )))
    };
}

/// ADR-0073's table, first at the commit that the trials looked at and then after the repairs.
#[test]
fn the_model_gives_what_the_trials_showed() {
    let both_runs = "1:0 2:0 again:ok/20-39/lost-0/none r:ok/0-39/lost-0/none";
    let gap = "1:0 2:passed r:ok/0-19,40-59/lost-0/none";
    let said = "1:0 2:failed r:ok/0-19,40-59/lost-20/lost-records";
    let shared = "1:0 2:1 r:ok/5-19/lost-0/none";
    let apart = "1:0 2:0 r:ok/0-19/lost-0/none r-2:ok/0-19/lost-0/none";
    for (scenario, found, repaired) in [
        (committed!("t1-cosine"), (both_runs, "n2"), both_runs),
        (committed!("t1-lambda"), (both_runs, "n2"), both_runs),
        (
            committed!("t1-step"),
            (
                "1:0 2:0 again:ok/21-39/lost-0/none r:ok/0-39/lost-0/none",
                "n2",
            ),
            "1:0 2:0 again:ok/21-39/lost-0/none r:ok/0-39/lost-0/none",
        ),
        // Passed by IntelligenceOS although a third of it is missing; with the fault in that third too.
        (committed!("t3-gap"), (gap, "n4 n5"), said),
        (committed!("t3-hidden-fault"), (gap, "n4 n5"), said),
        // The training ended with an error; now it goes on.
        (
            committed!("t3-full-for-good"),
            ("1:1 2:inconclusive r:running/0-19/lost-0/-", ""),
            "1:0 2:inconclusive r:running/0-19/lost-0/-",
        ),
        (committed!("t4-same-name"), (shared, "n1 n4 n5 n6"), apart),
        (
            committed!("t4-same-name-later"),
            (shared, "n1 n4 n5 n6"),
            apart,
        ),
        // One fails, and says so.
        (
            committed!("t5-first-time"),
            ("1:0 2:1 a@1=x", ""),
            "1:0 2:0 a@1=x a@2=y",
        ),
        (
            committed!("t5-digests-known"),
            ("1:0 2:0 3:0 4:0 a@1=x a@1=y", "n7"),
            "1:0 2:0 3:0 4:0 a@1=x a@2=y",
        ),
        (
            committed!("t6-killed-before-the-last-batch"),
            ("1:killed 2:inconclusive r:ok/-/lost-0/-", "n4"),
            "1:killed 2:inconclusive r:ok/0-39/lost-0/-",
        ),
        // Not tried by hand before the model.
        (
            committed!("resumed-run-resumed"),
            (
                "1:0 2:0 3:0 again:ok/10-39/lost-0/none more:ok/25-39/lost-0/none r:ok/0-39/lost-0/none",
                "n2",
            ),
            "1:0 2:0 3:0 again:ok/10-39/lost-0/none more:ok/25-39/lost-0/none r:ok/0-39/lost-0/none",
        ),
        (
            committed!("queue-too-long"),
            ("1:0 2:passed r:ok/0-5,8-19/lost-2/none", "n5"),
            "1:0 2:failed r:ok/0-5,8-19/lost-2/lost-records",
        ),
        (
            committed!("n1-two-write-one-cache"),
            ("1:0 2:1 a@1=x", "n1"),
            "1:0 2:0 a@1=x a@2=y",
        ),
        (
            committed!("killed-while-two-train"),
            (
                "1:killed 2:1 3:0 again:ok/1-19/lost-0/none r:running/0-4/lost-0/none",
                "n2 n6",
            ),
            "1:killed 2:0 3:0 again:ok/1-19/lost-0/none r:running/0-4/lost-0/- r-2:ok/0-19/lost-0/none",
        ),
    ] {
        let name = &scenario.name;
        let result = struck(&scenario).unwrap();
        assert_eq!((result.0.as_str(), result.1.as_str()), found, "{name}");
        let result = struck(&under(&scenario, Version::Repaired)).unwrap();
        assert_eq!(
            (result.0.as_str(), result.1.as_str()),
            (repaired, ""),
            "{name}"
        );
    }
}

#[test]
fn nothing_fails_in_the_controls() {
    for scenario in [
        committed!("control-resume-no-scheduler"),
        committed!("control-resume-between-changes"),
        committed!("control-fault-found"),
        committed!("control-two-names"),
        committed!("control-one-after-the-other"),
        committed!("control-register-in-turn"),
        committed!("control-stopped-no-scheduler"),
        committed!("control-analyzed-while-training"),
    ] {
        assert!(scenario.faults.is_empty());
        let [found, repaired] = Version::ALL.map(|v| struck(&under(&scenario, v)).unwrap());
        assert_eq!(found.1, "", "{}", scenario.name);
        assert_eq!(found, repaired, "{}", scenario.name);
    }
    // The older snapshot is used, and it is said. What follows is T1.
    let fallback = committed!("fallback-without-state");
    let outcome = "1:killed 2:0 again:ok/6-19/lost-0/none r:running/0-9/lost-0/-";
    for (version, checks) in [(Version::Found, "n2"), (Version::Repaired, "")] {
        let expected = Some((outcome.to_string(), checks.to_string()));
        assert_eq!(struck(&under(&fallback, version)), expected);
    }
}

/// T13 and T14, which the review of the model found: both commits do this.
#[test]
fn an_early_end_and_an_early_analysis_do_harm_at_both_commits() {
    let hidden = "1:killed 2:0 3:passed r:ok/0-39/lost-0/none";
    for (scenario, outcomes, checks) in [
        (
            committed!("t13-stop"),
            ["1:0 2:0 again:ok/13-19/lost-0/none r:ok/0-12/lost-0/none"; 2],
            ["n2", "n2"],
        ),
        (
            committed!("t13-max-steps"),
            ["1:0 2:0 again:ok/11-19/lost-0/none r:ok/0-10/lost-0/none"; 2],
            ["n2", "n2"],
        ),
        (
            committed!("t13-error"),
            ["1:1 2:0 again:ok/11-19/lost-0/none r:error/0-10/lost-0/none"; 2],
            ["n2", "n2"],
        ),
        (
            committed!("ended-between-snapshots"),
            ["1:0 2:0 again:ok/11-19/lost-0/none r:ok/0-12/lost-0/none"; 2],
            ["n2", ""],
        ),
        (
            committed!("t14-analyzed-then-killed"),
            [hidden; 2],
            ["n5", "n5"],
        ),
        (
            committed!("t14-analyzed-then-no-room"),
            [
                "1:1 2:0 3:passed r:ok/0-39/lost-0/none",
                "1:0 2:0 3:passed r:ok/0-39/lost-0/none",
            ],
            ["n5", "n5"],
        ),
    ] {
        for (i, version) in Version::ALL.into_iter().enumerate() {
            let expected = Some((outcomes[i].to_string(), checks[i].to_string()));
            assert_eq!(
                struck(&under(&scenario, version)),
                expected,
                "{}",
                scenario.name
            );
        }
    }
}

/// T13 at every step, as in the trial: 20 steps, a snapshot at each, and the end after steps 2 to 17.
#[test]
fn a_training_that_ended_early_is_not_resumed_exactly() {
    for (scheduler, wrong) in [
        (Scheduler::None, 0),
        (Scheduler::Cosine, 16),
        (Scheduler::Lambda, 16),
        // The rate changes after 5, 10 and 15 steps. The number of calls is one short in every case.
        (Scheduler::Step { every: 5 }, 13),
    ] {
        for version in Version::ALL {
            for by in Cause::ALL {
                let bad = (2..18).filter(|last| {
                    let mut settings = settings(version);
                    (settings.steps, settings.scheduler) = (20, scheduler);
                    (settings.snapshot_every, settings.keep_snapshots) = (1, 99);
                    let lines = [
                        (1, ends(train("r"), *last, by)),
                        (1, resume("r", None, "again")),
                    ];
                    let run = run(&scenario(settings, &lines)).unwrap();
                    measured(&run.report, "resumed_steps_unlike") > 0
                });
                assert_eq!(bad.count(), wrong, "{version:?} {scheduler:?} {by:?}");
            }
        }
    }
}

/// What the program does when it has no room, beyond what the checks ask for.
#[test]
fn a_repaired_program_says_what_it_could_not_write() {
    let mut settings = settings(Version::Repaired);
    // All numbers are written at the end.
    (settings.scheduler, settings.flush_every) = (Scheduler::Cosine, 99);
    let one = scenario(settings, &[(1, train("r"))]);
    let full = |before, number, until: Option<(Step, i64)>| {
        let place = |(step, number)| Place {
            step,
            number: Some(number),
        };
        let strike = Strike::Full {
            at: 1,
            before: place((before, number)),
            until: until.map(place),
        };
        let run = run(&with(&one, strike)).unwrap();
        assert_eq!(measured(&run.report, "faults_not_struck"), 0);
        let mut disk = Rebuilt::default();
        let mut whys = Vec::new();
        for note in notes(run.network.trace()) {
            disk.follow(note);
            if let Note::Exited { code, why, .. } = note {
                whys.push((*code, why.clone()));
            }
        }
        // Nothing that found no room leaves its temporary file.
        assert_eq!(disk.temporary().collect::<Vec<_>>(), [""; 0]);
        (disk, whys)
    };
    let done = [(0, Why::Done)];
    // A snapshot, and its second file, is said to be missing, although all numbers are there.
    for file in [File::Snapshot, File::State] {
        let (disk, whys) = full(Step::Write(file), 2, Some((Step::OptimizerStep, 4)));
        assert_eq!(whys, done);
        assert_eq!(disk.meta("r").unwrap().dropped.steps, 0);
        assert_eq!(disk.findings("r").unwrap(), [Finding::LostRecords]);
    }
    // Events that found no room to the end are counted: the last snapshot's, that of its
    // second file, and that of the numbers.
    let (disk, whys) = full(Step::AppendEvent, 6, Some((Step::Open(File::FinalMeta), 7)));
    assert_eq!(whys, done);
    assert_eq!(disk.meta("r").unwrap().dropped.events, 3);
    assert_eq!(disk.findings("r").unwrap(), [Finding::LostRecords]);
    // No room for the findings alone: that is no error of the training.
    let (disk, whys) = full(Step::Write(File::Findings), 1, None);
    assert_eq!(whys, done);
    assert!(disk.findings("r").is_none());
}

/// At the older commit two programs meet in one directory and in one temporary file.
#[test]
fn what_another_program_took_away_or_cut_short_is_noticed() {
    // A snapshot is gone before its second file is written: then that is not written either.
    let mut not_written = 0;
    // The second program starts a tick later, or one of the two ends at its first rename.
    let mut two = two_trainings(Version::Found);
    two.workload[1].at = 2;
    for s in pauses(&two) {
        let run = run(&s).unwrap();
        let mut disk = Rebuilt::default();
        let mut due = BTreeMap::new();
        for note in notes(run.network.trace()) {
            let start = "runs/r/snapshots/";
            match note {
                Note::Renamed {
                    command,
                    to,
                    ok: true,
                    ..
                } if to.starts_with(&format!("{start}step-")) => {
                    let state = to.replace("step-", "state-");
                    not_written += usize::from(due.insert(*command, state).is_some());
                }
                Note::Opened { command, path } if path.starts_with(&format!("{start}state-")) => {
                    let state = path.trim_end_matches(".tmp");
                    assert!(
                        disk.is_there(&state.replace("state-", "step-")),
                        "{path} is written, and its snapshot is gone"
                    );
                    due.remove(command);
                }
                Note::Joined { command } => {
                    not_written += usize::from(due.remove(command).is_some());
                }
                _ => {}
            }
            disk.follow(note);
        }
    }
    assert!(not_written > 0);
    // A record that is cut short under its final name is an error at the first look, not one that is not there.
    let half = committed!("n1-record-cut-short");
    let report = run(&half).unwrap();
    let mut whys = notes(report.network.trace()).filter_map(|n| match n {
        Note::Exited {
            command: 4, why, ..
        } => Some(why),
        _ => None,
    });
    let path = "registry/adapters/x.json".to_string();
    assert_eq!(whys.next(), Some(&Why::Unreadable(path)));
    let (ended, checks) = struck(&half).unwrap();
    assert_eq!(ended, "1:0 2:0 3:killed 4:1");
    assert_eq!(checks, "n1 n7");
}

/// T1: how many of 36 snapshots a training does not resume from exactly, and how many steps then go wrong.
#[test]
fn a_resumed_training_goes_wrong_from_as_many_snapshots_as_in_the_trials() {
    let snapshots = 2..38;
    for (scheduler, wrong, only_one_step) in [
        (Scheduler::None, 0, false),
        (Scheduler::Cosine, 36, false),
        (Scheduler::Lambda, 36, true),
        (Scheduler::Step { every: 7 }, 5, false),
    ] {
        for version in Version::ALL {
            let mut count = 0;
            for k in snapshots.clone() {
                let mut settings = settings(version);
                (settings.steps, settings.scheduler) = (40, scheduler);
                (settings.snapshot_every, settings.keep_snapshots) = (1, 99);
                let lines = [(1, train("r")), (1, resume("r", Some(k), "again"))];
                let run = run(&scenario(settings, &lines)).unwrap();
                let unlike = measured(&run.report, "resumed_steps_unlike");
                let left = i128::from(39 - k);
                assert!(
                    [0, if only_one_step { 1 } else { left }].contains(&unlike),
                    "{k}"
                );
                count += usize::from(unlike > 0);
            }
            let expected = if version.repaired() { 0 } else { wrong };
            assert_eq!(count, expected, "{version:?} {scheduler:?}");
        }
    }
}

/// T4 and T5 are races. The trials saw one program fail and both end well; some seed gives each.
#[test]
fn the_races_end_in_the_ways_seen() {
    let mut ends = BTreeSet::new();
    let mut all_rows_gone = false;
    for seed in 1..=300 {
        for version in Version::ALL {
            let mut scenario = under(&committed!("t4-same-name"), version);
            (scenario.seed, scenario.jitter) = (seed, 4);
            let (outcome, checks) = struck(&scenario).unwrap();
            if version.repaired() {
                assert_eq!(checks, "", "{outcome}");
                assert!(outcome.starts_with("1:0 2:0 "), "{outcome}");
                continue;
            }
            ends.insert(outcome[..7].to_string());
            // Whose rows those are that are left, by command.
            let run = run(&scenario).unwrap();
            let mut disk = Rebuilt::default();
            notes(run.network.trace()).for_each(|n| disk.follow(n));
            let left = [1, 2].map(|c| disk.rows("r", c).len());
            all_rows_gone |=
                outcome.starts_with("1:0 2:0 ") && checks.contains("n6") && left.contains(&0);
        }
    }
    let ends: Vec<&str> = ends.iter().map(String::as_str).collect();
    assert_eq!(ends, ["1:0 2:0", "1:0 2:1", "1:1 2:0", "1:1 2:1"]);
    assert!(all_rows_gone, "a run without its rows, and nobody noticed");
}

fn notes(trace: &[TraceEvent<super::RunRecords>]) -> impl Iterator<Item = &Note> {
    trace.iter().filter_map(|event| match event {
        TraceEvent::Observed(_, _, note) => Some(note),
        _ => None,
    })
}

/// The checks that failed at the older commit in each kind of run, and that none fails after the repairs.
fn only(runs: impl Fn(Version) -> BTreeMap<String, usize>, known: &[&str], at_least: usize) {
    let found = runs(Version::Found);
    let names: Vec<&str> = found.keys().map(String::as_str).collect();
    assert_eq!(names, known, "{found:?}");
    let repaired = runs(Version::Repaired);
    println!("runs by failed checks: found {found:?}, repaired {repaired:?}");
    assert_eq!(repaired.keys().collect::<Vec<_>>(), [""], "{repaired:?}");
    assert!(repaired[""] >= at_least, "{repaired:?}");
}

#[test]
fn a_training_killed_at_any_step() {
    let cosine = |v| by_checks(kills(&one_program(v, Scheduler::Cosine)));
    only(cosine, &["", "n2", "n4"], 209);
    let lambda = |v| by_checks(kills(&one_program(v, Scheduler::Lambda)));
    only(lambda, &["", "n2", "n4"], 209);
    let none = |v| by_checks(kills(&one_program(v, Scheduler::None)));
    only(none, &["", "n4"], 165);
}

#[test]
fn a_disk_that_is_full_from_any_write_until_any_other() {
    let known = ["", "n2", "n2 n4", "n2 n4 n5", "n4", "n4 n5"];
    let runs = |v| by_checks(full_disks(&one_program(v, Scheduler::Cosine)));
    only(runs, &known, 398);
}

#[test]
fn two_trainings_of_one_name_with_a_kill_or_a_pause_anywhere() {
    let known = ["", "n4 n5 n6", "n4 n6", "n5 n6", "n6"];
    only(|v| by_checks(kills(&two_trainings(v))), &known, 197);
    let known = [
        "",
        "n1 n4 n5 n6",
        "n1 n5 n6",
        "n1 n6",
        "n4 n5 n6",
        "n4 n6",
        "n5 n6",
        "n6",
    ];
    only(|v| by_checks(pauses(&two_trainings(v))), &known, 891);
}

/// `n8` was not tried by hand before the model: the files of a registered adapter can be gone for good.
#[test]
fn two_registrations_with_a_kill_a_pause_or_a_full_disk_anywhere() {
    let runs = |v: Version| {
        let all = registrations(v);
        let faults = all
            .iter()
            .flat_map(|w| kills(w).chain(pauses(w)).chain(full_disks(w)));
        by_checks(faults)
    };
    only(runs, &["", "n1", "n1 n7", "n1 n8", "n7", "n8"], 900);
}

#[test]
fn an_adapter_can_stay_registered_without_its_files() {
    let scenario = committed!("n8-same-adapter");
    let run = run(&scenario).unwrap();
    assert_eq!(measured(&run.report, "faults_not_struck"), 0);
    assert_eq!(
        measured(&run.report, "adapters_without_files_at_the_end"),
        1
    );
    assert_eq!(failed(&run.report), ["n8"]);
    // After the repair the second finds the first one's adapter behind the lock, and removes nothing: the steps that
    // the faults wait for never come.
    let run = super::scenario::run(&under(&scenario, Version::Repaired)).unwrap();
    assert_eq!(measured(&run.report, "faults_not_struck"), 2);
    assert_eq!(
        measured(&run.report, "adapters_without_files_at_the_end"),
        0
    );
    assert_eq!(failed(&run.report), [""; 0]);
    let ended = outcome(run.network.trace(), scenario.workload.len());
    assert_eq!(ended, "1:0 2:0 3:0 a@1=x");
}

/// A resumed run is itself a run to resume from: after the repair both go on exactly, wherever the first two stop.
#[test]
fn a_resumed_run_is_resumed() {
    let one = one_program(Version::Repaired, Scheduler::Cosine);
    let killed_twice = kills(&one).flat_map(|w| {
        let kill = |number| Strike::Kill {
            at: 1,
            when: When::After,
            place: Place {
                step: Step::OptimizerStep,
                number: Some(number),
            },
        };
        (3..7)
            .map(move |number| with(&w, kill(number)))
            .collect::<Vec<_>>()
    });
    let seen = by_checks(killed_twice);
    assert_eq!(seen.keys().collect::<Vec<_>>(), [""], "{seen:?}");
    assert!(seen[""] >= 400, "{seen:?}");
}

/// The program works a rate out call by call, the checker from the step alone.
#[test]
fn an_undisturbed_training_is_what_the_checker_expects() {
    for scheduler in [
        Scheduler::None,
        Scheduler::Cosine,
        Scheduler::Lambda,
        Scheduler::Step { every: 3 },
    ] {
        let mut settings = settings(Version::Found);
        (settings.steps, settings.scheduler) = (20, scheduler);
        let run = run(&scenario(settings, &[(1, train("r"))])).unwrap();
        let mut steps = 0;
        for note in notes(run.network.trace()) {
            if let Note::Stepped { step, with, .. } = note {
                assert_eq!(*with, super::check::uninterrupted(scheduler, *step));
                steps += 1;
            }
        }
        assert_eq!(steps, 20);
    }
}

/// The model's disk and the checker's agree on what is there, whenever the model looks.
fn agree(scenario: &RunScenario) {
    let run = run(scenario).unwrap();
    let mut disk = Rebuilt::default();
    for note in notes(run.network.trace()) {
        let (path, there) = match note {
            Note::Renamed { from, to, ok, .. } => match to.contains("/files/") && disk.is_there(to)
            {
                true => (to, !ok), // a directory is in the way
                false => (from, *ok),
            },
            Note::Removed { path, there, .. } | Note::ReadBack { path, there, .. } => {
                (path, *there)
            }
            Note::CopyMade { path, ok, .. } => (path, !ok),
            _ => {
                disk.follow(note);
                continue;
            }
        };
        assert_eq!(disk.is_there(path), there, "{note}");
        disk.follow(note);
    }
}

#[test]
fn two_readings_of_the_disk_agree() {
    for version in Version::ALL {
        pauses(&two_trainings(version)).for_each(|s| agree(&s));
        for w in registrations(version) {
            kills(&w).chain(pauses(&w)).for_each(|s| agree(&s));
        }
    }
}

/// SplitMix64, for the draws below.
fn draw(state: &mut u64, below: usize) -> usize {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) % below as u64) as usize
}

/// Two or three programs with up to three commands and three faults each way.
fn drawn(number: u64, version: Version) -> RunScenario {
    let mut state = number;
    let mut one = |below| draw(&mut state, below);
    let mut settings = settings(version);
    settings.steps = 4 + one(6) as i64;
    settings.scheduler = [
        Scheduler::None,
        Scheduler::Cosine,
        Scheduler::Lambda,
        Scheduler::Step { every: 2 },
    ][one(4)];
    settings.snapshot_every = 1 + one(3) as i64;
    settings.keep_snapshots = 1 + one(3) as i64;
    settings.flush_every = 1 + one(4) as i64;
    settings.queue = 1 + one(3) as i64;
    settings.bad_step = [None, Some(one(4) as i64)][one(2)];
    let nodes = 2 + one(2) as u32;
    let lines: Vec<(u32, Command)> = (0..2 + one(5))
        .map(|_| {
            let node = 1 + one(nodes as usize) as u32;
            let run = ["r", "q"][one(2)];
            let line = match one(10) {
                0..=2 => train(run),
                3 | 4 => {
                    let from = ["r", "q", "r-2"][one(3)];
                    let step = [None, Some(one(settings.steps as usize) as i64)][one(2)];
                    resume(from, step, run)
                }
                5 => judge(["r", "q", "r-2"][one(3)]),
                6 => hash(["x", "y"][one(2)]),
                7 => analyze(["r", "q", "r-2"][one(3)]),
                _ => register(["x", "y"][one(2)], ["a", "b"][one(4) / 3]),
            };
            let line = match one(4) {
                0 => {
                    let after = one(settings.steps as usize) as i64;
                    ends(line, after, Cause::ALL[one(3)])
                }
                _ => line,
            };
            (node, line)
        })
        .collect();
    let steps = Step::of(version);
    let place = |one: &mut dyn FnMut(usize) -> usize| Place {
        step: steps[one(steps.len())],
        number: [None, Some(one(8) as i64)][one(2)],
    };
    let mut faults = Vec::new();
    for _ in 0..one(4) {
        let node = NodeId::of(1 + one(nodes as usize) as u32);
        let at = 1 + one(60) as i64;
        let here = place(&mut one);
        let strike = match one(3) {
            0 => {
                // After its exit there is nothing left to kill, and the reader refuses it.
                let when = match here.step {
                    Step::Exit => When::Before,
                    _ => When::ALL[one(2)],
                };
                Strike::Kill {
                    at,
                    when,
                    place: here,
                }
            }
            1 => Strike::Pause {
                at,
                before: here,
                ticks: 1 + one(60) as i64,
            },
            _ => {
                let until = [None, Some(place(&mut one))][one(2)];
                Strike::Full {
                    at,
                    before: here,
                    until,
                }
            }
        };
        faults.push(Fault { node, strike });
    }
    let mut scenario = scenario(settings, &lines);
    scenario
        .workload
        .iter_mut()
        .for_each(|w| w.at = 1 + one(80) as i64);
    scenario.jitter = one(4) as i64;
    scenario.nodes = i64::from(nodes);
    scenario.seed = one(1_000_000) as i64;
    scenario.faults = faults;
    scenario
}

/// The checks that this scenario may break after the repairs: `n2` if a training with a scheduler is left early (T13),
/// and `n5` if a run is analyzed by another process (T14).
fn known(scenario: &RunScenario) -> Vec<&'static str> {
    let lines = || scenario.workload.iter().map(|w| &w.line);
    let left = lines().any(|line| line.end().is_some());
    let n2 = left && scenario.settings.scheduler != Scheduler::None;
    let n5 = lines().any(|line| matches!(line, Command::Analyze { .. }));
    let both = [n2.then_some("n2"), n5.then_some("n5")];
    both.into_iter().flatten().collect()
}

/// `CHRONOS_FROM` and `CHRONOS_DRAWS` make the search longer.
#[test]
fn no_drawn_schedule_breaks_the_repaired_program_in_a_new_way() {
    let number = |name: &str, default: u64| match std::env::var(name) {
        Ok(text) => text.parse().unwrap(),
        Err(_) => default,
    };
    let from = number("CHRONOS_FROM", 0);
    let mut exercised: BTreeMap<&str, u64> = BTreeMap::new();
    let mut older = BTreeSet::new();
    let (mut clean, mut broken) = (0, BTreeMap::<String, u64>::new());
    for i in from..from + number("CHRONOS_DRAWS", 20_000) {
        let drawn_now = drawn(i, Version::Repaired);
        let report = run(&drawn_now).unwrap().report;
        let known = known(&drawn_now);
        clean += u64::from(known.is_empty());
        for id in failed(&report) {
            assert!(known.contains(&id), "draw {i}: {:?}", report.checks);
            *broken.entry(id.to_string()).or_default() += 1;
        }
        for check in &report.checks {
            *exercised.entry(check.id).or_default() += u64::from(check.observations > 0);
        }
        if i % 10 == 0 {
            let report = run(&drawn(i, Version::Found)).unwrap().report;
            older.extend(failed(&report).into_iter().map(str::to_string));
        }
    }
    println!("nothing may fail in {clean}; fails in {broken:?}; exercised {exercised:?}; older {older:?}");
    assert!(broken.keys().eq(["n2", "n5"]), "{broken:?}");
    assert!(exercised.values().all(|n| *n > 50), "{exercised:?}");
    let all = ["n1", "n2", "n4", "n5", "n6", "n7", "n8"];
    assert!(older.iter().map(String::as_str).eq(all), "{older:?}");
}

#[test]
fn a_scenario_is_read_back_as_it_was_and_gives_the_same_bytes() {
    let mut all = vec![
        committed!("t1-step"),
        committed!("t3-hidden-fault"),
        committed!("n8-same-adapter"),
    ];
    all.extend((0..200).map(|i| drawn(i, Version::Found)));
    for scenario in all {
        let again = RunScenario::from_json(&scenario.resolved()).unwrap();
        assert_eq!(again, scenario);
        let hash = |s| run(s).unwrap().trace_sha256;
        assert_eq!(hash(&again), hash(&scenario));
    }
}

#[test]
fn a_scenario_that_makes_no_sense_is_refused() {
    let text = include_str!("../../scenarios/neuralsurgeon/n8-same-adapter.json");
    read(text);
    for (from, to, says) in [
        ("run-6f4e202", "run-0000000", "Expected one of the models"),
        ("\"loss\": 0", "\"loss\": 1", "loss must be 0"),
        ("\"nodes\": 2", "\"nodes\": 5", "nodes must be 1 to 4"),
        (
            "\"nodes\": 2",
            "\"nodes\": 2, \"every\": 3",
            "Only the scheduler step has an every",
        ),
        (
            "\"nodes\": 2",
            "\"nodes\": 2, \"scheduler\": \"warm\"",
            "Unknown scheduler warm",
        ),
        (
            "\"nodes\": 2",
            "\"nodes\": 2, \"scheduler\": \"step\"",
            "Missing the key every",
        ),
        (
            "\"nodes\": 2",
            "\"nodes\": 2, \"bad_step\": 20",
            "bad_step must be 0 to 19",
        ),
        ("\"n2\"", "\"n3\"", "Unknown node n3"),
        (
            "\"register\": {",
            "\"train\": {\"run\": \"r\"}, \"register\": {",
            "has one of train",
        ),
        (
            "\"adapter\": \"x\"",
            "\"adapter\": \"../x\"",
            "adapter is one word",
        ),
        (
            "\"after\": \"remove-files\"",
            "\"after\": \"claim-dir\"",
            "Unknown step claim-dir",
        ),
        (
            "\"after\": \"remove-files\"",
            "\"after\": \"exit\"",
            "cannot be killed",
        ),
        (
            "\"kind\": \"kill\"",
            "\"kind\": \"clock\"",
            "Unknown fault clock",
        ),
        (
            "\"after\": \"remove-files\"",
            "\"after\": \"exit\", \"before\": \"exit\"",
            "names one step",
        ),
    ] {
        assert!(text.contains(from), "{from}");
        let changed = Json::parse(&text.replace(from, to)).unwrap();
        let error = RunScenario::from_json(&changed).unwrap_err().to_string();
        assert!(error.contains(says), "{from} -> {to}: {error}");
    }
}

/// Every committed file is named in a test above.
#[test]
fn no_committed_scenario_is_forgotten() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/scenarios/neuralsurgeon");
    let source = include_str!("tests.rs");
    for file in std::fs::read_dir(dir).unwrap() {
        let name = file.unwrap().file_name().into_string().unwrap();
        let word = name.strip_suffix(".json").unwrap();
        assert!(
            source.contains(&format!("committed!(\"{word}\")")),
            "{word}"
        );
    }
}
