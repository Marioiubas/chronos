//! The NeuralSurgeon model's tests (ADR-0073, N1): the committed scenarios against what the trials showed, a kill, a
//! pause and a full disk at every step, and the reader's refusals. Every run here is a simulated result.

use super::outcome::outcome;
use super::program::{Place, Strike};
use super::rebuilt::Rebuilt;
use super::scenario::{run, Fault, RunScenario, Work};
use super::{
    Cause, Command, End, File, Finding, Note, Scheduler, Settings, Status, Step, Unfinished,
    Version, When, Why,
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
        for version in &Version::ALL[1..] {
            let result = struck(&under(&scenario, *version)).unwrap();
            assert_eq!(
                (result.0.as_str(), result.1.as_str()),
                (repaired, ""),
                "{name}"
            );
        }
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
        let [found, later @ ..] = Version::ALL.map(|v| struck(&under(&scenario, v)).unwrap());
        assert_eq!(found.1, "", "{}", scenario.name);
        assert!(later.iter().all(|l| *l == found), "{}", scenario.name);
    }
    // The older snapshot is used, and it is said. What follows is T1.
    let fallback = committed!("fallback-without-state");
    let outcome = "1:killed 2:0 again:ok/6-19/lost-0/none r:running/0-9/lost-0/-";
    for (version, checks) in Version::ALL.into_iter().zip(["n2", "", "", ""]) {
        let expected = Some((outcome.to_string(), checks.to_string()));
        assert_eq!(struck(&under(&fallback, version)), expected);
    }
}

/// T13 and T14, which the review of the model found: the first two commits do this, and the later ones do not.
#[test]
fn an_early_end_and_an_early_analysis_did_harm_until_they_were_repaired() {
    let missing = "1:killed 2:0 3:inconclusive r:ok/0-39/lost-0/-";
    let hidden = "1:killed 2:0 3:passed r:ok/0-39/lost-0/none";
    for (scenario, outcomes, checks) in [
        (
            committed!("t13-stop"),
            ["1:0 2:0 again:ok/13-19/lost-0/none r:ok/0-12/lost-0/none"; 3],
            ["n2", "n2", ""],
        ),
        (
            committed!("t13-max-steps"),
            ["1:0 2:0 again:ok/11-19/lost-0/none r:ok/0-10/lost-0/none"; 3],
            ["n2", "n2", ""],
        ),
        (
            committed!("t13-error"),
            ["1:1 2:0 again:ok/11-19/lost-0/none r:error/0-10/lost-0/none"; 3],
            ["n2", "n2", ""],
        ),
        (
            committed!("ended-between-snapshots"),
            ["1:0 2:0 again:ok/11-19/lost-0/none r:ok/0-12/lost-0/none"; 3],
            ["n2", "", ""],
        ),
        (
            committed!("t14-analyzed-then-killed"),
            [hidden, hidden, missing],
            ["n5", "n5", ""],
        ),
        (
            committed!("t14-analyzed-then-no-room"),
            [
                "1:1 2:0 3:passed r:ok/0-39/lost-0/none",
                "1:0 2:0 3:passed r:ok/0-39/lost-0/none",
                "1:0 2:0 3:inconclusive r:ok/0-39/lost-0/-",
            ],
            ["n5", "n5", ""],
        ),
    ] {
        for (i, version) in Version::ALL.into_iter().enumerate() {
            let i = i.min(2); // the last two do the same here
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
fn a_training_that_ended_early_was_not_resumed_exactly() {
    for (scheduler, wrong) in [
        (Scheduler::None, 0),
        (Scheduler::Cosine, 16),
        (Scheduler::Lambda, 16),
        // The rate changes after 5, 10 and 15 steps. The number of calls is one short in every case.
        (Scheduler::Step { every: 5 }, 13),
    ] {
        for version in Version::ALL {
            for by in Cause::ALL.into_iter().filter(|by| by.is_seen()) {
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
                let wrong = if version.settled() { 0 } else { wrong };
                assert_eq!(bad.count(), wrong, "{version:?} {scheduler:?} {by:?}");
            }
        }
    }
}

/// After one or two steps nothing tells whether the loop calls the scheduler every time. The resumed training goes wrong,
/// and what goes on from its snapshots does too; the program says that it may.
#[test]
fn a_run_too_short_to_tell_is_warned_about() {
    let left = |line: &Command, last, version| {
        let mut settings = settings(version);
        (settings.steps, settings.scheduler) = (20, Scheduler::Cosine);
        (settings.snapshot_every, settings.keep_snapshots) = (1, 99);
        let lines = [
            (1, ends(line.clone(), last, Cause::MaxSteps)),
            (1, resume("r", None, "again")),
            (1, resume("again", Some(9), "more")),
        ];
        let run = run(&scenario(settings, &lines)).unwrap();
        let said: Vec<Unfinished> = notes(run.network.trace())
            .filter_map(|n| match n {
                Note::EndedEarly { left, .. } => Some(*left),
                _ => None,
            })
            .collect();
        let unlike = measured(&run.report, "resumed_steps_unlike");
        (said, unlike, failed(&run.report).join(" "))
    };
    let train = train("r");
    for (last, said, unlike) in [
        (0, Unfinished::Unknown, 19 + 10),
        (1, Unfinished::Unknown, 18 + 10),
        (2, Unfinished::Missing, 0),
        (3, Unfinished::Missing, 0),
    ] {
        let expected = (vec![said], unlike, String::new());
        assert_eq!(left(&train, last, Version::Settled), expected, "{last}");
        assert_eq!(left(&train, last, Version::Kept), expected, "{last}");
        let (said, unlike, failed) = left(&train, last, Version::Repaired);
        assert_eq!((said, failed.as_str()), (Vec::new(), "n2"), "{last}");
        assert_eq!(unlike, i128::from(19 - last) + 10, "{last}");
    }
}

/// Every end that leaves the loop before its last step, as the real program resumed it (EXP-0099, EXP-0101): exactly and without
/// a word (`.`), exactly with the missing step made and said (`m`), wrongly with a warning that nothing tells (`?`), or
/// wrongly and in silence (`X`). A resumed training counts its own steps alone.
#[test]
fn each_early_end_is_resumed_as_by_the_real_program() {
    each_early_end(Version::Settled);
    each_early_end(Version::Kept);
}

fn each_early_end(version: Version) {
    let one = |scheduler, first: Option<i64>, last: i64, by: Cause| {
        let mut settings = settings(version);
        (settings.steps, settings.scheduler) = (20, scheduler);
        (settings.snapshot_every, settings.keep_snapshots) = (1, 99);
        let mut lines = vec![(1, train("r")), (1, resume("r", first, "again"))];
        let ended = first.is_some() as usize;
        lines[ended].1 = ends(lines[ended].1.clone(), last, by);
        lines.extend(first.map(|_| (1, resume("again", None, "more"))));
        let run = run(&scenario(settings, &lines)).unwrap();
        let exact = measured(&run.report, "resumed_steps_unlike") == 0;
        let said = notes(run.network.trace()).find_map(|n| match n {
            Note::EndedEarly { left, .. } => Some(*left),
            _ => None,
        });
        let letter = match (said, exact) {
            (None, true) => '.',
            (None, false) => 'X',
            (Some(Unfinished::Missing), true) => 'm',
            (Some(Unfinished::Unknown), false) => '?',
            other => panic!("{scheduler:?} {first:?} {last} {by:?}: {other:?}"),
        };
        // The README of `1c74c4f` says of `break` alone that it can be silent. After an error it promises the missing
        // step, and a later error is one too. That of `afa2700` promises a warning after a later error, and says that
        // Ctrl-C within the scheduler is silent.
        let broken = match by {
            _ if version.kept() => letter == 'X' && by == Cause::LateError,
            Cause::LateError => matches!(letter, 'X' | '?'),
            _ => letter == 'X' && by != Cause::Break,
        };
        let expected = if broken { "n2" } else { "" };
        assert_eq!(failed(&run.report).join(" "), expected, "{last} {by:?}");
        letter
    };
    let steps = Scheduler::Step { every: 5 };
    for scheduler in [Scheduler::None, Scheduler::Cosine, Scheduler::Lambda, steps] {
        for by in Cause::ALL {
            let letters = match by {
                _ if scheduler == Scheduler::None => "..................",
                by if by.is_seen() => "??mmmmmmmmmmmmmmmm",
                Cause::Interrupt if scheduler == steps => "....X....X..",
                Cause::Interrupt => "XXXXXXXXXXXX",
                Cause::LateError if version.kept() => "????????????",
                _ => "XX??????????",
            };
            let ended = (0..letters.len()).map(|last| one(scheduler, None, last as i64, by));
            assert_eq!(ended.collect::<String>(), letters, "{scheduler:?} {by:?}");
        }
        let resumed = (6..12).map(|last| one(scheduler, Some(5), last, Cause::MaxSteps));
        let letters = if scheduler == Scheduler::None {
            "......"
        } else {
            "??mmmm"
        };
        assert_eq!(resumed.collect::<String>(), letters, "{scheduler:?}");
    }
}

/// `max_steps` counts the steps of the whole training: one that goes on after it does one more.
#[test]
fn max_steps_counts_from_the_first_step_of_the_whole_training() {
    let mut settings = settings(Version::Settled);
    (settings.steps, settings.snapshot_every) = (20, 1);
    settings.keep_snapshots = 99;
    let late = ends(resume("r", Some(10), "again"), 4, Cause::MaxSteps);
    let run = run(&scenario(settings, &[(1, train("r")), (1, late)])).unwrap();
    let last = notes(run.network.trace()).filter_map(|n| match n {
        Note::Stepped {
            command: 2, step, ..
        } => Some(*step),
        _ => None,
    });
    assert_eq!(last.collect::<Vec<_>>(), [11]);
}

/// What the heartbeat decides: a run that has one is told of, and nothing is saved; one whose last is too old, or that
/// was killed, has findings about its steps so far.
#[test]
fn only_a_run_without_a_fresh_heartbeat_gets_findings_from_others() {
    let mut settings = settings(Version::Settled);
    (settings.steps, settings.bad_step, settings.flush_every) = (6, Some(1), 2);
    settings.snapshot_every = 0;
    let base = scenario(settings, &[(1, train("r")), (2, analyze("r"))]);
    // What the analysis saw and left, when it is the last to do anything.
    let looks = |strike: Strike, wait: i64| {
        let mut scenario = with(&base, strike);
        scenario.workload[1].at = wait;
        let run = run(&scenario).unwrap();
        let (mut live, mut saved) = (Vec::new(), false);
        for note in notes(run.network.trace()) {
            match note {
                Note::StatusRead {
                    command: 2,
                    live: Some(is),
                    ..
                } => live.push(*is),
                Note::Renamed { command: 2, to, .. } => saved |= to.ends_with("findings.json"),
                Note::Exited { command: 2, .. } => return (live, saved),
                _ => {}
            }
        }
        panic!("the analysis does not end")
    };
    let place = |step, number| Place {
        step,
        number: Some(number),
    };
    let pause = |step, number| Strike::Pause {
        at: 1,
        before: place(step, number),
        ticks: 100,
    };
    let kill = |step, number| Strike::Kill {
        at: 1,
        when: When::Before,
        place: place(step, number),
    };
    // It comes to its look two ticks after it starts. The loop stands still from its fourth step on, with the third at
    // tick 12.
    for step in [pause(Step::OptimizerStep, 3), kill(Step::OptimizerStep, 3)] {
        assert_eq!(looks(step, 15), (vec![true], false));
        assert_eq!(looks(step, 25), (vec![true], false));
        assert_eq!(looks(step, 26), (vec![false], true));
    }
    // It has one before its first step, from its first meta.json on.
    assert_eq!(looks(pause(Step::OptimizerStep, 0), 6), (vec![true], false));
    // Each step renews it, and not only what is written.
    let mut rare = base.clone();
    (rare.settings.flush_every, rare.settings.steps) = (99, 40);
    rare.workload[1].at = 35;
    let first_look = |scenario: &RunScenario| {
        let run = run(scenario).unwrap();
        let found = notes(run.network.trace()).find_map(|n| match n {
            Note::StatusRead { live, .. } => *live,
            _ => None,
        });
        found
    };
    assert_eq!(first_look(&rare), Some(true));
    // Without room it is not renewed.
    let full = Strike::Full {
        at: 1,
        before: place(Step::OptimizerStep, 1),
        until: None,
    };
    assert_eq!(first_look(&with(&rare, full)), Some(false));
    let run = run(&with(&under(&rare, Version::Kept), full)).unwrap();
    let is_full = |n: &&Note| matches!(n, Note::DiskFull { full: true });
    let after = notes(run.network.trace()).skip_while(|n| !is_full(n));
    let beats: BTreeSet<bool> = after
        .filter_map(|n| match n {
            Note::Beat { ok, .. } => Some(*ok),
            _ => None,
        })
        .collect();
    assert_eq!(beats, BTreeSet::from([false]));
}

/// The last heartbeat can be the first file without room. Then the run stays `running`, and room does not come from it.
#[test]
fn the_last_heartbeat_may_find_no_room() {
    let text = include_str!("../../scenarios/neuralsurgeon/n5-slow-run-killed.json");
    let start = text.find("\"faults\"").unwrap();
    let end = text.find("\"description\"").unwrap();
    let full = r#""faults": [{"at": 1, "kind": "full", "node": "n1", "before": "heartbeat", "number": 1}], "#;
    let text = [&text[..start], full, &text[end..]].concat();
    let scenario = read(&text);
    let run = run(&scenario).unwrap();
    let beats = notes(run.network.trace()).filter_map(|n| match n {
        Note::Beat { ok, .. } => Some(*ok),
        _ => None,
    });
    assert_eq!(beats.last(), Some(false));
    assert_eq!(failed(&run.report), [""; 0]);
    let ended = outcome(run.network.trace(), 3);
    assert!(ended.contains("r:running/"), "{ended}");
}

/// The end of a run removes the findings of others twice. At `1c74c4f` it takes its heartbeat away before its last files.
/// Since the repair of T17 it writes one more before its last `meta.json`, and takes it away after that.
#[test]
fn the_end_of_a_run_goes_in_the_order_of_the_source() {
    let expected = [
        "snapshots/state-2",
        "no heartbeat",
        "stats/part-0",
        "scalars/part-0",
        "tensors.json",
        "no findings.json",
        "meta.json",
        "no findings.json",
        "findings.json",
    ];
    assert_eq!(end_of_a_run(Version::Settled), expected);
    let expected = [
        "snapshots/state-2",
        "stats/part-0",
        "scalars/part-0",
        "tensors.json",
        "heartbeat",
        "no findings.json",
        "meta.json",
        "no findings.json",
        "no heartbeat",
        "findings.json",
    ];
    assert_eq!(end_of_a_run(Version::Kept), expected);
}

fn end_of_a_run(version: Version) -> Vec<String> {
    let mut settings = settings(version);
    (settings.steps, settings.scheduler) = (3, Scheduler::Cosine);
    (settings.snapshot_every, settings.flush_every) = (1, 99);
    let run = run(&scenario(settings, &[(1, train("r"))])).unwrap();
    let mut words = Vec::new();
    for note in notes(run.network.trace()) {
        match note {
            Note::Scheduled { calls: 3, .. } => words.clear(),
            Note::Renamed { to, .. } => words.push(to.trim_start_matches("runs/r/").to_string()),
            Note::Removed { path, .. } => {
                words.push(format!("no {}", path.trim_start_matches("runs/r/")))
            }
            Note::Beat { ok: true, .. } => words.push("heartbeat".into()),
            Note::HeartbeatGone { .. } => words.push("no heartbeat".into()),
            _ => {}
        }
    }
    words
}

/// Without room for `tensors.json` a run stays `running`, with what others found in it. If an error ended it, that error
/// still goes on. Either way it is over, and has no heartbeat.
#[test]
fn a_run_without_room_for_its_last_files_stays_unfinished() {
    stays_unfinished(Version::Settled);
    stays_unfinished(Version::Kept);
}

fn stays_unfinished(version: Version) {
    let mut settings = settings(version);
    (settings.steps, settings.bad_step, settings.flush_every) = (6, Some(1), 2);
    for (file, stays) in [(File::Tensors, true), (File::FinalMeta, false)] {
        for (by, code) in [(None, 0), (Some(Cause::Error), 1)] {
            let line = by.map_or(train("r"), |by| ends(train("r"), 5, by));
            let mut scenario = scenario(settings.clone(), &[(1, line), (2, analyze("r"))]);
            scenario.workload[1].at = 40;
            let first = |step| Place { step, number: None };
            let strikes = [
                Strike::Pause {
                    at: 1,
                    before: Place {
                        step: Step::OptimizerStep,
                        number: Some(4),
                    },
                    ticks: 60,
                },
                Strike::Full {
                    at: 1,
                    before: first(Step::Write(file)),
                    until: None,
                },
            ];
            let node = NodeId::of(1);
            scenario
                .faults
                .extend(strikes.map(|strike| Fault { node, strike }));
            let run = run(&scenario).unwrap();
            let mut disk = Rebuilt::default();
            let mut end = None;
            for note in notes(run.network.trace()) {
                disk.follow(note);
                if let Note::Exited {
                    command: 1,
                    code,
                    why,
                } = note
                {
                    end = Some((*code, why.clone()));
                }
            }
            assert_eq!(end, Some((code, Why::Incomplete)), "{file:?}");
            assert_eq!(disk.meta("r").unwrap().status, Status::Running);
            assert_eq!(disk.findings("r").is_some(), stays, "{file:?}");
            let gone = notes(run.network.trace()).any(|n| matches!(n, Note::HeartbeatGone { .. }));
            assert!(gone, "{version:?} {file:?}");
        }
    }
}

/// T14 and T15 at every moment: three programs, one that trains, one that analyzes, and one that reads as IntelligenceOS
/// does. The fault is in the last step, so that findings about a part of the run have none.
fn overtaken(version: Version, analyzed_at: i64, read_at: i64) -> RunScenario {
    let mut settings = settings(version);
    (settings.steps, settings.bad_step, settings.snapshot_every) = (6, Some(5), 0);
    let lines = [(1, train("r")), (2, analyze("r")), (3, judge("r"))];
    let mut scenario = scenario(settings, &lines);
    scenario.workload[1].at = analyzed_at;
    scenario.workload[2].at = read_at;
    scenario
}

/// The analysis begins at every tick, and stands still before any of its steps for any of these times.
fn overtaken_anywhere(version: Version) -> impl Iterator<Item = RunScenario> {
    let steps: &[(Step, i64)] = match version.settled() {
        true => &[
            (Step::ReadStatus, 1),
            (Step::ReadStatus, 2),
            (Step::Open(File::Findings), 1),
            (Step::Rename(File::Findings), 1),
            (Step::ReadStatus, 3),
            (Step::RemoveFindings, 3),
            (Step::Analyze, 2),
            (Step::Rename(File::Findings), 2),
        ],
        false => &[
            (Step::Open(File::Findings), 1),
            (Step::Rename(File::Findings), 1),
        ],
    };
    (4..60).flat_map(move |at| {
        steps.iter().flat_map(move |&(step, number)| {
            (0..40).step_by(3).map(move |ticks| {
                let mut scenario = overtaken(version, at, 4_000);
                let before = Place {
                    step,
                    number: Some(number),
                };
                if ticks > 0 {
                    let strike = Strike::Pause {
                        at: 1,
                        before,
                        ticks,
                    };
                    let node = NodeId::of(2);
                    scenario.faults.push(Fault { node, strike });
                }
                scenario
            })
        })
    })
}

#[test]
fn an_analysis_that_the_end_of_the_run_overtakes_starts_again() {
    let partly = |version| {
        let (mut again, mut wrong, mut all) = (0, 0, 0);
        for s in overtaken_anywhere(version) {
            let run = run(&s).unwrap();
            if measured(&run.report, "faults_not_struck") > 0 {
                continue; // the analysis did not come to that step
            }
            all += 1;
            let second = |n: &Note| matches!(n, Note::Analyzed { command: 2, .. });
            again += usize::from(notes(run.network.trace()).filter(|n| second(n)).count() == 2);
            // It removes what it wrote itself, and nothing if the run had ended before it wrote.
            let wrote = |n: &Note| matches!(n, Note::Renamed { command: 2, .. });
            let removed = |n: &Note| matches!(n, Note::Removed { command: 2, .. });
            let mut before = notes(run.network.trace()).take_while(|n| !removed(n));
            let removes = notes(run.network.trace()).any(removed);
            assert!(!removes || before.any(wrote));
            let failed = failed(&run.report);
            assert!(failed.is_empty() || failed == ["n5"], "{failed:?}");
            let ended = outcome(run.network.trace(), 3);
            // Before the last repair the check also speaks when the run's own findings replace the wrong ones later.
            assert!(!ended.contains("3:passed") || !failed.is_empty(), "{ended}");
            wrong += failed.len();
        }
        println!("{version:?}: {all} runs, {again} start again, {wrong} are wrong");
        (again > 0, wrong > 0)
    };
    assert_eq!(partly(Version::Repaired), (false, true));
    assert_eq!(partly(Version::Settled), (true, false));
    assert_eq!(partly(Version::Kept), (true, false));
}

/// What the repair of T13 leaves: a warning or the README says it, and otherwise the check does. At `afa2700` a warning
/// or the README says each of them.
#[test]
fn what_ends_a_training_unseen() {
    for (scenario, failed, last) in [
        (committed!("t13-too-short"), "", 1),
        (committed!("t18-break"), "", 1),
        (committed!("t18-late-error"), "n2", 1),
        (committed!("t18-interrupt"), "n2", 9),
    ] {
        let run = run(&scenario).unwrap();
        assert!(measured(&run.report, "resumed_steps_unlike") > 0);
        let status = match failed {
            "" => "ok",
            _ => "error",
        };
        let first = i64::from(status == "error");
        let ended = format!(
            "1:{first} 2:0 again:ok/{}-19/lost-0/none r:{status}/0-{last}/lost-0/none",
            last + 1
        );
        let expected = Some((ended, failed.to_string()));
        assert_eq!(struck(&scenario), expected, "{}", scenario.name);
        let expected = expected.map(|(ended, _)| (ended, String::new()));
        let kept = under(&scenario, Version::Kept);
        assert_eq!(struck(&kept), expected, "{}", scenario.name);
    }
    // After more than two steps the snapshot does not tell how the loop ended. Since `afa2700` the program says so.
    let later = committed!("t18-late-error-later");
    for (version, failed) in [(Version::Settled, "n2"), (Version::Kept, "")] {
        let ended = "1:1 2:0 again:ok/7-19/lost-0/none r:error/0-6/lost-0/none";
        let expected = Some((ended.to_string(), failed.to_string()));
        assert_eq!(struck(&under(&later, version)), expected);
    }
}

/// What the repair of T14 leaves: findings about a part of the run stay next to `ok` if the analysis is killed before it
/// removes them, or the run between its last `meta.json` and the removal; and without any fault they are there for a
/// moment, in which someone can read them.
#[test]
fn what_the_last_repair_leaves() {
    for (scenario, ended) in [
        (
            committed!("n5-analysis-killed"),
            "1:0 2:killed 3:passed r:ok/0-5/lost-0/none",
        ),
        (
            committed!("n5-run-killed"),
            "1:killed 2:0 3:passed r:ok/0-5/lost-0/none",
        ),
        (
            committed!("n5-read-in-between"),
            "1:0 2:0 3:passed r:ok/0-5/lost-0/bad-step-5",
        ),
    ] {
        let expected = Some((ended.to_string(), "n5".to_string()));
        assert_eq!(struck(&scenario), expected, "{}", scenario.name);
    }
    // The same if an error ended the run, and if the part has findings of its own.
    for bad_step in [None, Some(1)] {
        let mut scenario = committed!("n5-analysis-killed");
        let line = scenario.workload[0].line.clone();
        scenario.workload[0].line = ends(line, 5, Cause::Error);
        scenario.settings.bad_step = bad_step;
        assert_eq!(struck(&scenario).unwrap().1, "n5", "{bad_step:?}");
    }
    // Nobody is killed, and nobody looks: the file that stays is the right one.
    let mut unread = committed!("n5-read-in-between");
    unread.workload[2].at = 1_000;
    let ended = "1:0 2:0 3:failed r:ok/0-5/lost-0/bad-step-5";
    assert_eq!(struck(&unread), Some((ended.to_string(), String::new())));
}

/// T17 is gone: in the same orders the analysis is told that the run goes on, and saves nothing.
#[test]
fn a_run_with_a_heartbeat_gets_no_findings_about_a_part() {
    for (scenario, ended) in [
        (
            committed!("n5-analysis-killed"),
            "1:0 2:0 3:failed r:ok/0-5/lost-0/bad-step-5",
        ),
        (
            committed!("n5-run-killed"),
            "1:killed 2:0 3:inconclusive r:ok/0-5/lost-0/-",
        ),
        (
            committed!("n5-read-in-between"),
            "1:0 2:0 3:failed r:ok/0-5/lost-0/bad-step-5",
        ),
    ] {
        let scenario = under(&scenario, Version::Kept);
        let run = run(&scenario).unwrap();
        let got = outcome(run.network.trace(), scenario.workload.len());
        assert_eq!(got, ended, "{}", scenario.name);
        assert_eq!(failed(&run.report), [""; 0]);
        assert_eq!(measured(&run.report, "partial_findings_excused"), 0);
        let wrote = |n: &Note| matches!(n, Note::Opened { command: 2, .. });
        assert!(!notes(run.network.trace()).any(wrote));
    }
}

/// `tensors.json` is written right before `meta.json`, so without room the program does not come to `meta.json`. The
/// ticks are those of the real program (EXP-0102).
#[test]
fn a_running_run_without_room_does_not_come_to_its_meta_file() {
    let opened_while_full = |version| {
        let scenario = under(&committed!("t3-gap"), version);
        let run = run(&scenario).unwrap();
        let mut full = false;
        let mut opened = 0;
        for note in notes(run.network.trace()) {
            match note {
                Note::DiskFull { full: now } => full = *now,
                Note::Opened { path, .. } if full => opened += i32::from(path.contains("meta")),
                _ => {}
            }
        }
        opened
    };
    assert!(opened_while_full(Version::Settled) > 0);
    assert_eq!(opened_while_full(Version::Kept), 0);
}

/// The one moment that `docs/FORMAT.md` leaves at `afa2700`: a run without a heartbeat for longer than 15 seconds, whose
/// end begins just while an analysis saves its findings. The check counts it and does not fail.
#[test]
fn the_moment_that_the_documents_leave() {
    for (scenario, ended) in [
        (
            committed!("n5-slow-run-read-in-between"),
            "1:0 2:0 3:passed r:ok/0-5/lost-0/bad-step-5",
        ),
        (
            committed!("n5-slow-run-analysis-killed"),
            "1:0 2:killed 3:passed r:ok/0-5/lost-0/none",
        ),
        (
            committed!("n5-slow-run-killed"),
            "1:killed 2:0 3:passed r:ok/0-5/lost-0/none",
        ),
        // Taken for dead when it was only busy, and then still again until its last heartbeat.
        (
            committed!("n5-slow-run-twice"),
            "1:0 2:killed 3:passed r:ok/0-5/lost-0/none",
        ),
        // The last heartbeat says when the run looked at the clock, and not when it was written.
        (
            committed!("n5-slow-run-old-heartbeat"),
            "1:0 2:killed 3:passed r:ok/0-5/lost-0/none",
        ),
    ] {
        let expected = Some((ended.to_string(), String::new()));
        assert_eq!(struck(&scenario), expected, "{}", scenario.name);
        let report = run(&scenario).unwrap().report;
        assert!(measured(&report, "partial_findings_excused") > 0);
    }
}

/// If the run was only busy, it has a heartbeat again before its end begins, and the documents name no such moment. The
/// real program does the same (EXP-0102). It makes no difference whether a step follows.
#[test]
fn an_analysis_that_looked_too_early_can_still_save() {
    let scenario = committed!("t20-run-goes-on");
    let expected = "1:0 2:killed 3:passed r:ok/0-5/lost-0/none";
    assert_eq!(
        struck(&scenario),
        Some((expected.to_string(), "n5".to_string()))
    );
    assert_eq!(
        measured(&run(&scenario).unwrap().report, "partial_findings_excused"),
        0
    );
    let mut last = committed!("n5-slow-run-analysis-killed");
    let Strike::Pause { before, .. } = &mut last.faults[0].strike else {
        panic!("not a pause")
    };
    before.step = Step::QueueBatch;
    let same = Some((expected.to_string(), "n5".to_string()));
    assert_eq!(struck(&last), same);
}

/// Nor do the documents name a run that came to its last heartbeat in time and stood still only then. The real program
/// does the same.
#[test]
fn an_end_that_stands_still_can_be_taken_for_dead() {
    let scenario = committed!("t20-end-stands-still");
    let expected = "1:0 2:killed 3:passed r:ok/0-5/lost-0/none";
    assert_eq!(
        struck(&scenario),
        Some((expected.to_string(), "n5".to_string()))
    );
    let report = run(&scenario).unwrap().report;
    assert_eq!(measured(&report, "partial_findings_excused"), 0);
}

/// Another run that trains says nothing of this one.
#[test]
fn the_heartbeat_of_another_run_does_not_count() {
    let mut scenario = committed!("n5-slow-run-analysis-killed");
    scenario.nodes = 4;
    scenario.workload.push(Work {
        at: 50,
        node: NodeId::of(4),
        line: train("q"),
    });
    let (_, checks) = struck(&scenario).unwrap();
    assert_eq!(checks, "");
    let report = run(&scenario).unwrap().report;
    assert!(measured(&report, "partial_findings_excused") > 0);
}

/// A run without room does steps and cannot say so. It ends without a heartbeat, as the documents say.
#[test]
fn a_heartbeat_without_room_does_not_end_the_excuse() {
    let text = r#"{"schema":"chronos-scenario/1","name":"tried","model":"neuralsurgeon-run-afa2700","scenario":"tried","seed":468571,
        "conditions":{"jitter":2,"loss":0},"cluster":{"nodes":3,"steps":4,"scheduler":"none","snapshot_every":2,"keep_snapshots":1,
        "flush_every":3,"queue":1,"bad_step":3},"horizon":5000,
        "workload":[{"at":1,"node":"n1","train":{"run":"r"}},{"at":34,"node":"n2","analyze":{"run":"r"}},{"at":99,"node":"n3","judge":{"run":"r"}}],
        "faults":[{"at":34,"kind":"pause","node":"n2","before":"write-findings","ticks":51},
                  {"at":6,"kind":"full","node":"n1","before":"rename-stats","until":"close-events"}]}"#;
    let report = run(&read(text)).unwrap().report;
    assert_eq!(failed(&report), [""; 0]);
    assert!(measured(&report, "partial_findings_excused") > 0);
}

/// Where each heartbeat comes: after the first `meta.json`; then after the numbers, the snapshot and the rotation of each
/// step, but before the snapshot of a stop; none is left out.
#[test]
fn a_heartbeat_comes_after_the_files_of_a_step() {
    let order = |end: Option<(i64, Cause)>| {
        let mut settings = settings(Version::Kept);
        (
            settings.steps,
            settings.flush_every,
            settings.keep_snapshots,
        ) = (4, 2, 1);
        let line = match end {
            Some((after, by)) => ends(train("r"), after, by),
            None => train("r"),
        };
        let run = run(&scenario(settings, &[(1, line)])).unwrap();
        let said = notes(run.network.trace()).filter_map(|n| match n {
            Note::Stepped { step, .. } => Some(step.to_string()),
            Note::Beat { ok: true, .. } => Some("beat".into()),
            Note::Renamed { to, .. } if to.ends_with("/meta.json") => Some("meta".into()),
            Note::Renamed { to, .. } => to.contains("/snapshots/step-").then(|| "snap".into()),
            Note::Removed { path, .. } => path.contains("/snapshots/step-").then(|| "old".into()),
            Note::Joined { .. } => Some("end".into()),
            _ => None,
        });
        let said: Vec<String> = said.collect();
        said.join(" ")
    };
    let (first, last) = ("meta beat 0 snap beat 1 meta beat 2 snap", "end beat meta");
    assert_eq!(order(None), format!("{first} old beat 3 meta beat {last}"));
    for by in [
        Cause::Break,
        Cause::Error,
        Cause::MaxSteps,
        Cause::LateError,
    ] {
        assert_eq!(
            order(Some((1, by))),
            format!("meta beat 0 snap beat 1 meta beat {last}"),
            "{by:?}"
        );
    }
    // A stop takes a snapshot, after the heartbeat unless one is due anyway.
    assert_eq!(
        order(Some((1, Cause::Stop))),
        format!("meta beat 0 snap beat 1 meta beat snap old {last}")
    );
    assert_eq!(
        order(Some((2, Cause::Stop))),
        format!("{first} old beat {last}")
    );
}

/// How often `neuralsurgeon analyze` looks at the status and reads the run, and what it leaves.
#[test]
fn the_command_looks_before_and_after_its_analysis() {
    let looked = |at: i64, faults: &str| {
        let text = format!(
            r#"{{"schema":"chronos-scenario/1","name":"cli","model":"neuralsurgeon-run-afa2700","scenario":"cli","seed":1,
            "conditions":{{"jitter":0,"loss":0}},"cluster":{{"nodes":3,"steps":6,"snapshot_every":0,"flush_every":2,"bad_step":5}},
            "workload":[{{"at":1,"node":"n1","train":{{"run":"r"}}}},{{"at":{at},"node":"n2","analyze":{{"run":"r"}}}},
                        {{"at":300,"node":"n3","judge":{{"run":"r"}}}}],"faults":[{faults}]}}"#
        );
        let scenario = read(&text);
        let run = run(&scenario).unwrap();
        assert_eq!(measured(&run.report, "faults_not_struck"), 0, "{faults}");
        let count = |of: fn(&&Note) -> bool| notes(run.network.trace()).filter(of).count();
        let looks = count(|n| matches!(n, Note::StatusRead { command: 2, .. }));
        let read = count(|n| matches!(n, Note::Analyzed { command: 2, .. }));
        (looks, read, outcome(run.network.trace(), 3))
    };
    let pause = |node, before, number, ticks| {
        format!(
            r#"{{"at":1,"kind":"pause","node":"{node}","before":"{before}","number":{number},"ticks":{ticks}}}"#
        )
    };
    let kill = |node, before, number| {
        format!(r#"{{"at":1,"kind":"kill","node":"{node}","before":"{before}","number":{number}}}"#)
    };
    let (whole, none) = (
        "r:ok/0-5/lost-0/bad-step-5",
        "1:killed 2:0 3:inconclusive r:ok/0-5/lost-0/-",
    );
    // The run has ended: one look, and one analysis.
    assert_eq!(looked(100, ""), (1, 1, format!("1:0 2:0 3:failed {whole}")));
    // It goes on: it is told, and nothing is saved.
    let live = [kill("n1", "analyze", 1), pause("n1", "join", 1, 14)].join(",");
    assert_eq!(looked(20, &live), (3, 1, none.into()));
    // It was killed: what is known of it is saved.
    assert_eq!(looked(100, &kill("n1", "join", 1)).0, 5);
    // It ends between the analysis and the command's second look, and its own analysis never comes.
    let late = [pause("n2", "read-status", 5, 40), kill("n1", "analyze", 1)].join(",");
    let ended = format!("1:killed 2:0 3:failed {whole}");
    assert_eq!(looked(20, &late), (3, 2, ended.clone()));
    // The same after findings about a part were saved, with nothing to be seen of the run.
    let saved = [
        pause("n1", "open-stats", 2, 40),
        pause("n2", "read-status", 5, 60),
        kill("n1", "analyze", 1),
    ];
    assert_eq!(looked(44, &saved.join(",")), (5, 2, ended.clone()));
    // The run ends between the command's first look and the analysis, which sees all of it. The command analyzes again.
    let soon = [pause("n2", "analyze", 1, 40), kill("n1", "analyze", 1)].join(",");
    assert_eq!(looked(20, &soon), (2, 2, ended));
}

/// The call that Ctrl-C took from the scheduler is excused in every training that goes on from there, and also if its
/// state came only after the snapshot had been loaded.
#[test]
fn an_interrupted_call_is_excused_wherever_it_is_missing() {
    let mut settings = settings(Version::Kept);
    (settings.steps, settings.scheduler) = (20, Scheduler::Cosine);
    settings.snapshot_every = 1;
    let first = ends(train("r"), 5, Cause::Interrupt);
    let second = ends(resume("r", None, "b"), 10, Cause::Error);
    let chain = scenario(
        settings,
        &[(1, first), (1, second), (1, resume("b", None, "c"))],
    );
    let mut late = chain.clone();
    (late.settings.steps, late.settings.flush_every) = (6, 5);
    late.nodes = 2;
    late.workload.truncate(2);
    late.workload[0].line = ends(train("r"), 0, Cause::Interrupt);
    late.workload[1] = Work {
        at: 14,
        node: NodeId::of(2),
        line: resume("r", None, "b"),
    };
    let places = [(1, Step::Rename(File::State), 12), (2, Step::LoadState, 20)];
    for (node, step, ticks) in places {
        let before = Place {
            step,
            number: Some(0),
        };
        let strike = Strike::Pause {
            at: 1,
            before,
            ticks,
        };
        let node = NodeId::of(node);
        late.faults.push(Fault { node, strike });
    }
    for scenario in [chain, late] {
        let run = run(&scenario).unwrap();
        assert!(measured(&run.report, "resumed_steps_unlike") > 0);
        assert_eq!(failed(&run.report), [""; 0]);
    }
}

/// Where a kill must fall to leave findings about a part of the run for good. The same three places came out when the
/// real program was tried in every order (EXP-0099).
#[test]
fn only_three_places_for_a_kill_leave_wrong_findings() {
    places_for_a_kill(Version::Settled);
}

/// The same three at `afa2700`, where the run stands still for longer than a heartbeat lasts. That nothing stays without
/// that is what `a_run_with_a_heartbeat_gets_no_findings_about_a_part` asks.
#[test]
fn only_a_run_that_stood_still_leaves_wrong_findings_after_a_kill() {
    places_for_a_kill(Version::Kept);
}

fn places_for_a_kill(version: Version) {
    let mut wrong = BTreeSet::new();
    let mut runs = 0;
    let slow = |ticks, scenario: &mut RunScenario| {
        for (step, ticks) in [(Step::ReadStatus, 3), (Step::Rename(File::Findings), ticks)] {
            let before = Place {
                step,
                number: Some(1),
            };
            if ticks > 0 {
                let strike = Strike::Pause {
                    at: 1,
                    before,
                    ticks,
                };
                let node = NodeId::of(2);
                scenario.faults.push(Fault { node, strike });
            }
        }
    };
    let all: Vec<Place> = places(version, 6).collect();
    let stood = Strike::Pause {
        at: 1,
        before: Place {
            step: Step::Open(File::Stats),
            number: Some(2),
        },
        ticks: 40,
    };
    let (starts, waits): (_, &[i64]) = match version.kept() {
        true => (44..47, &[0, 18, 20, 22, 24, 26, 28, 30, 32, 34, 36]),
        false => (18..24, &[0, 1, 2, 3, 4, 6, 8, 12]),
    };
    for (at, ticks) in starts.flat_map(|at| waits.iter().map(move |t| (at, *t))) {
        for (node, &place) in [1, 2]
            .into_iter()
            .flat_map(|n| all.iter().map(move |p| (n, p)))
        {
            let mut scenario = overtaken(version, at, 4_000);
            if version.kept() {
                scenario = with(&scenario, stood);
            }
            slow(ticks, &mut scenario);
            let (at, when) = (1, When::Before);
            let strike = Strike::Kill { at, when, place };
            let node = NodeId::of(node);
            scenario.faults.push(Fault { node, strike });
            let Some((ended, checks)) = struck(&scenario) else {
                continue;
            };
            runs += 1;
            // The rest have a finding, and are not about the whole run either.
            let left = match version.kept() {
                true => {
                    assert_eq!(checks, "");
                    ended.contains("3:passed")
                }
                false => {
                    assert!(!ended.contains("3:passed") || checks == "n5", "{ended}");
                    checks == "n5"
                }
            };
            if left {
                wrong.insert(format!(
                    "{node} {} {}",
                    place.step.word(),
                    place.number.unwrap()
                ));
            }
        }
    }
    println!("{runs} runs with a kill");
    let expected = [
        "n1 remove-findings 2",
        "n2 read-status 3",
        "n2 remove-findings 3",
    ];
    assert!(wrong.iter().eq(expected), "{wrong:?}");
}

/// What the program does when it has no room, beyond what the checks ask for.
#[test]
fn a_repaired_program_says_what_it_could_not_write() {
    (Version::ALL[1..].iter()).for_each(|v| says_what_it_could_not_write(*v));
}

fn says_what_it_could_not_write(version: Version) {
    let mut settings = settings(version);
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
    let last = match version.settled() {
        true => (Step::Open(File::Tensors), 1),
        false => (Step::Open(File::FinalMeta), 7),
    };
    let (disk, whys) = full(Step::AppendEvent, 6, Some(last));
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

/// The checks that failed at the first commit in each kind of run, and that none fails after the repairs.
fn only(runs: impl Fn(Version) -> BTreeMap<String, usize>, known: &[&str], at_least: usize) {
    let found = runs(Version::Found);
    let names: Vec<&str> = found.keys().map(String::as_str).collect();
    assert_eq!(names, known, "{found:?}");
    let later = [Version::Repaired, Version::Settled, Version::Kept].map(runs);
    println!("runs by failed checks: found {found:?}, later {later:?}");
    for later in later {
        assert_eq!(later.keys().collect::<Vec<_>>(), [""], "{later:?}");
        assert!(later[""] >= at_least, "{later:?}");
    }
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
    only(runs, &known, 315);
    // Fewer than before `afa2700`, and for one reason: without room a running program no longer comes to its `meta.json`,
    // so no disk gets room there.
    let until = |v| -> BTreeSet<String> {
        let program = one_program(v, Scheduler::Cosine);
        let struck = full_disks(&program).filter(|s| struck(s).is_some());
        struck.map(|s| format!("{:?}", s.faults[0])).collect()
    };
    let (settled, kept) = (until(Version::Settled), until(Version::Kept));
    let gone: Vec<&String> = settled.difference(&kept).collect();
    assert!(gone.len() > 80, "{}", gone.len());
    for fault in gone {
        let end = fault.split("until: ").nth(1).unwrap();
        assert!(end.contains("Write(Meta)"), "{fault}");
    }
    assert!(kept.is_subset(&settled));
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
    for version in &Version::ALL[1..] {
        let run = super::scenario::run(&under(&scenario, *version)).unwrap();
        assert_eq!(measured(&run.report, "faults_not_struck"), 2);
        assert_eq!(
            measured(&run.report, "adapters_without_files_at_the_end"),
            0
        );
        assert_eq!(failed(&run.report), [""; 0]);
        let ended = outcome(run.network.trace(), scenario.workload.len());
        assert_eq!(ended, "1:0 2:0 3:0 a@1=x");
    }
}

/// A resumed run is itself a run to resume from: after the repair both go on exactly, wherever the first two stop.
#[test]
fn a_resumed_run_is_resumed() {
    (Version::ALL[1..].iter()).for_each(|v| is_resumed_after_two_kills(*v));
}

fn is_resumed_after_two_kills(version: Version) {
    let one = one_program(version, Scheduler::Cosine);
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
                    ends(
                        line,
                        after,
                        Cause::ALL[one(if version.settled() { 6 } else { 3 })],
                    )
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

/// The checks that this scenario may break. `n2`: if a training with a scheduler is left early (T13), and since that was
/// repaired only if it is left in a way that is not seen (T18). `n5`: if a run is analyzed by another process (T14), and
/// since that was repaired only if someone is killed or reads as well. At `afa2700` nothing may break any.
fn known(scenario: &RunScenario) -> Vec<&'static str> {
    if scenario.settings.version.kept() {
        return Vec::new();
    }
    let lines = || scenario.workload.iter().map(|w| &w.line);
    let left = lines().any(|line| line.end().is_some());
    let settled = scenario.settings.version.settled();
    let unseen = |line: &Command| {
        let by = line.end().map(|end| end.by);
        matches!(by, Some(Cause::LateError | Cause::Interrupt))
    };
    let left = left && !settled || lines().any(unseen);
    let n2 = left && scenario.settings.scheduler != Scheduler::None;
    let killed = |f: &Fault| matches!(f.strike, Strike::Kill { .. });
    let n5 = lines().any(|line| matches!(line, Command::Analyze { .. }))
        && (!settled
            || scenario.faults.iter().any(killed)
            || lines().any(|line| matches!(line, Command::Judge { .. })));
    let both = [n2.then_some("n2"), n5.then_some("n5")];
    both.into_iter().flatten().collect()
}

#[test]
fn no_drawn_schedule_breaks_the_repaired_program_in_a_new_way() {
    search(Version::Repaired, &["n2", "n5"]);
}

#[test]
fn no_drawn_schedule_breaks_the_settled_program_in_a_new_way() {
    search(Version::Settled, &["n2"]);
}

#[test]
fn no_drawn_schedule_breaks_the_last_program() {
    search(Version::Kept, &[]);
}

/// The draws above seldom have an analysis meet the end of its run. Here each has one, and up to four faults at the
/// steps where the two can meet.
#[test]
fn a_drawn_analysis_goes_wrong_only_with_a_kill_or_a_reader() {
    drawn_analysis(Version::Settled);
}

/// At `afa2700` it goes wrong only for a run that had no fresh heartbeat when the analysis looked. If the run ends then, it
/// is the moment that the documents name. If it trains on first, or
/// stands still only after its last heartbeat, they do not name it (T20).
#[test]
fn a_drawn_analysis_goes_wrong_only_if_the_run_stood_still() {
    drawn_analysis(Version::Kept);
}

/// Whether an analysis saved what it had found after its run, which it had seen without a fresh heartbeat, had one again
/// before its end began. Or it looked only after the last one, when the end stood still.
fn taken_for_dead(trace: &[TraceEvent<super::RunRecords>]) -> bool {
    let mut looked: BTreeMap<u64, String> = BTreeMap::new();
    let mut dirs = BTreeMap::new();
    let (mut ending, mut again) = (BTreeSet::new(), BTreeSet::new());
    let mut over: BTreeSet<String> = BTreeSet::new();
    notes(trace).any(|note| {
        match note {
            Note::DirReady { command, dir, .. } => {
                dirs.insert(*command, dir.clone());
            }
            Note::StatusRead {
                command,
                dir,
                live: Some(false),
                ..
            } => {
                looked.insert(*command, dir.clone());
                again.remove(command);
                if over.contains(dir) {
                    again.insert(*command);
                }
            }
            Note::Beat { command, .. } if ending.contains(command) => {
                over.extend(dirs.get(command).cloned());
            }
            Note::Joined { command } => {
                ending.insert(*command);
            }
            Note::Beat {
                command, ok: true, ..
            } => {
                let its = looked.iter().filter(|(_, dir)| dirs.get(command) == Some(dir));
                again.extend(its.map(|(analysis, _)| *analysis));
            }
            _ => {}
        }
        matches!(note, Note::Renamed { command, to, .. } if to.ends_with("/findings.json") && again.contains(command))
    })
}

fn drawn_analysis(version: Version) {
    let (mut again, mut wrong, mut excused) = (0, [0, 0], 0);
    for i in 0..20_000 {
        let mut state = i;
        let mut one = |below| draw(&mut state, below) as i64;
        let reads = one(2) == 1;
        let read_at = if reads { 20 + one(60) } else { 4_000 };
        let mut scenario = overtaken(version, 12 + one(28), read_at);
        (scenario.seed, scenario.jitter) = (i as i64, one(3));
        scenario.settings.flush_every = 1 + one(4);
        let findings = [Step::Open, Step::Write, Step::Rename].map(|step| step(File::Findings));
        let looks = [Step::Analyze, Step::ReadStatus, Step::RemoveFindings];
        let ends = [
            Step::RemoveHeartbeat,
            Step::Join,
            Step::Rename(File::FinalMeta),
            // The last one has a step more. The draws of the older one stay as they were.
            Step::Heartbeat,
        ];
        let ends = &ends[..ends.len() - usize::from(!version.kept())];
        let of_run = [ends, &looks[..], &findings[..]].concat();
        let of_analysis = [&looks[..], &findings[..]].concat();
        scenario.faults.clear();
        for _ in 0..one(5) {
            let (node, steps) = [(1, &of_run), (2, &of_analysis)][one(2) as usize];
            let before = Place {
                step: steps[one(steps.len()) as usize],
                number: [None, Some(1 + one(3))][one(2) as usize],
            };
            let (at, when) = (1, When::Before);
            let strike = match one(8) {
                0 => Strike::Kill {
                    at,
                    when,
                    place: before,
                },
                1 => Strike::Full {
                    at,
                    before,
                    until: None,
                },
                _ => Strike::Pause {
                    at,
                    before,
                    ticks: 1 + one(20),
                },
            };
            let node = NodeId::of(node);
            scenario.faults.push(Fault { node, strike });
        }
        // Half of these runs stand still long enough for the heartbeat to get old, in their last step or in their end, and
        // the analysis before it saves what it found. Otherwise the two would seldom meet in that moment.
        if version.kept() && one(2) == 1 {
            // After its last heartbeat all numbers are on the disk. So there the analysis has read them earlier.
            let (still, number, held) = [
                (Step::QueueBatch, Some(2), 0),
                (Step::Open(File::Stats), Some(2), 0),
                (Step::Open(File::FinalMeta), None, 20 + one(30)),
            ][one(3) as usize];
            let places = [
                (2, Step::ReadStatus, Some(1), held),
                (1, still, number, 16 + one(40)),
                (2, Step::Rename(File::Findings), Some(1), 10 + one(40)),
            ];
            for (node, step, number, ticks) in places.into_iter().filter(|p| p.3 > 0) {
                let before = Place { step, number };
                let strike = Strike::Pause {
                    at: 1,
                    before,
                    ticks,
                };
                let node = NodeId::of(node);
                scenario.faults.push(Fault { node, strike });
            }
            scenario.workload[1].at = [30 + one(30), 10 + one(15)][usize::from(held > 0)];
            scenario.workload[2].at = 60 + one(50);
        }
        let run = run(&scenario).unwrap();
        let analyzed = |n: &&Note| matches!(n, Note::Analyzed { command: 2, .. });
        again += usize::from(notes(run.network.trace()).filter(analyzed).count() == 2);
        let failed = failed(&run.report);
        if version.kept() {
            excused += measured(&run.report, "partial_findings_excused");
        }
        if failed.is_empty() {
            continue;
        }
        assert_eq!(failed, ["n5"], "draw {i}");
        let kills = |f: &Fault| matches!(f.strike, Strike::Kill { .. });
        let killed = scenario.faults.iter().any(kills);
        assert!(killed || scenario.workload[2].at < 1_000, "draw {i}");
        if version.kept() {
            assert!(taken_for_dead(run.network.trace()), "draw {i}");
        }
        wrong[usize::from(killed)] += 1;
    }
    println!(
        "{again} start again; wrong with a reader alone {}, with a kill {}; excused {excused}",
        wrong[0], wrong[1]
    );
    assert!(
        again > 100 && (excused > 10) == version.kept(),
        "{again} {excused}"
    );
    assert!(wrong.iter().all(|w| *w > 0), "{wrong:?}");
}

/// `CHRONOS_FROM` and `CHRONOS_DRAWS` make the search longer.
fn search(version: Version, breaks: &[&str]) {
    let number = |name: &str, default: u64| match std::env::var(name) {
        Ok(text) => text.parse().unwrap(),
        Err(_) => default,
    };
    let from = number("CHRONOS_FROM", 0);
    let mut exercised: BTreeMap<&str, u64> = BTreeMap::new();
    let mut older = BTreeSet::new();
    let (mut clean, mut broken) = (0, BTreeMap::<String, u64>::new());
    let mut too_early = 0;
    for i in from..from + number("CHRONOS_DRAWS", 20_000) {
        let drawn_now = drawn(i, version);
        let ran = run(&drawn_now).unwrap();
        let report = ran.report;
        let known = known(&drawn_now);
        clean += u64::from(known.is_empty());
        for id in failed(&report) {
            if version.kept() && id == "n5" && taken_for_dead(ran.network.trace()) {
                too_early += 1;
                continue;
            }
            assert!(known.contains(&id), "draw {i}: {:?}", report.checks);
            *broken.entry(id.to_string()).or_default() += 1;
        }
        for check in &report.checks {
            *exercised.entry(check.id).or_default() += u64::from(check.observations > 0);
        }
        if i % 10 == 0 && version == Version::Repaired {
            let report = run(&drawn(i, Version::Found)).unwrap().report;
            older.extend(failed(&report).into_iter().map(str::to_string));
        }
    }
    println!("nothing may fail in {clean}; fails in {broken:?}; exercised {exercised:?}; older {older:?}");
    println!("saved by an analysis after its run had a heartbeat again: {too_early}");
    assert!(broken.keys().eq(breaks), "{broken:?}");
    assert!(exercised.values().all(|n| *n > 50), "{exercised:?}");
    let all = ["n1", "n2", "n4", "n5", "n6", "n7", "n8"];
    let looked = version == Version::Repaired;
    assert!(
        !looked || older.iter().map(String::as_str).eq(all),
        "{older:?}"
    );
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
            "\"after\": \"read-status\"",
            "Unknown step read-status",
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
