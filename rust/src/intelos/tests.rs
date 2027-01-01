//! The control plane's tests (ADR-0076, W1): the committed scenarios against what the trials showed, the answers of the
//! real programs, a kill and a pause at every step, random runs, and the reader's refusals. Every run here is a
//! simulated result; the `real-answers-*.jsonl` of EXP-0114 hold what the real programs answered.

use super::ledger::{Detail, Ledger, Record, EVALUATION};
use super::outcome::outcome;
use super::posture;
use super::scenario::{run, ControlRun, ControlScenario, Fault, Place, What, Work};
use super::{
    About, Binding, Change, Claim, Command, Envelope, Note, Project, Status, Step, Trained, Version,
};
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::simulation::SplitMix64;
use std::collections::BTreeMap;

macro_rules! file {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../scenarios/intelos/", $name, ".json")),
        )
    };
}

const FILES: [(&str, &str); 29] = [
    file!("binding-unreadable"),
    file!("clock-was-ahead"),
    file!("commit-unreadable"),
    file!("compared-with-other-weights"),
    file!("data-during-a-deploy"),
    file!("evaluated-on-a-part"),
    file!("evaluation-during-a-deploy"),
    file!("evaluation-fails-while-it-serves"),
    file!("evidence-keeps-changing"),
    file!("killed-deploys"),
    file!("killed-gateway"),
    file!("ledger-unreadable"),
    file!("ledger-unwritable"),
    file!("outcome-lost"),
    file!("policy-changes-while-it-serves"),
    file!("policy-during-a-deploy"),
    file!("quiet"),
    file!("refused"),
    file!("report-comes-back"),
    file!("report-fails-later"),
    file!("rollback-after-a-failed-training"),
    file!("rollback-overtaken"),
    file!("rollback-to-a-waived-training"),
    file!("simulation-alone"),
    file!("three-programs"),
    file!("too-old"),
    file!("two-deploys-at-once"),
    file!("two-rollbacks"),
    file!("two-rollbacks-by-number"),
];

fn read(text: &str) -> ControlScenario {
    ControlScenario::from_json(&Json::parse(text).unwrap()).unwrap()
}

fn named(name: &str, version: Version) -> ControlScenario {
    let (_, text) = FILES.iter().find(|(n, _)| *n == name).unwrap();
    ControlScenario {
        version,
        ..read(text)
    }
}

/// The first part of each failed check's id, in the checks' order.
fn failed(run: &ControlRun) -> String {
    let bad = run.report.checks.iter().filter(|c| c.status() == "fail");
    let ids: Vec<&str> = bad.map(|c| c.id.split('-').next().unwrap()).collect();
    ids.join(" ")
}

fn measured(run: &ControlRun, name: &str) -> i128 {
    let measured = &run.report.extra.as_ref().unwrap().measurements;
    measured.get(name).unwrap().as_int().unwrap()
}

fn outcome_of(run: &ControlRun, scenario: &ControlScenario) -> String {
    outcome(run.network.trace(), scenario.workload.len())
}

/// Each scenario with the outcome and the failed checks at `209ae9f`, and at `f9a021b`.
#[rustfmt::skip]
const SHOWED: [(&str, [(&str, &str); 2]); 29] = [
    ("binding-unreadable", [("1:recorded 2:pass", "w6"), ("1:recorded 2:inconclusive", "")]),
    ("clock-was-ahead", [("1:recorded 2:recorded 3:recorded 4:pass x=a", "w1 w6"), ("1:recorded 2:recorded 3:refused:evaluation 4:inconclusive", "")]),
    ("commit-unreadable", [("1:recorded 2:pass 4:pass 6:inconclusive", "w6"), ("1:recorded 2:pass 4:inconclusive 6:inconclusive", "")]),
    ("compared-with-other-weights", [("1:recorded 2:recorded 3:recorded 4:recorded 6:recorded 7:recorded x=b", "w16"), ("1:recorded 2:recorded 3:recorded 4:recorded 6:recorded 7:refused:incumbent x=a", "")]),
    ("data-during-a-deploy", [("1:recorded 2:recorded 3:recorded 5:refused:evaluation x=a", "w1"), ("1:recorded 2:recorded 3:recorded 5:refused:evaluation x=a", "w1")]),
    ("evaluated-on-a-part", [("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:serving 7:served:a x=b", "w15"), ("1:recorded 2:recorded:inconclusive 3:refused:evaluation 4:recorded 5:refused:evaluation 6:serving 7:denied", "")]),
    ("evaluation-during-a-deploy", [("1:recorded 2:recorded 3:recorded 4:recorded:fail x=a", "w1"), ("1:recorded 2:recorded 3:refused:evaluation 4:recorded:fail", "")]),
    ("evaluation-fails-while-it-serves", [("1:recorded 2:recorded 3:recorded 4:serving 5:recorded:fail 6:served:a 7:denied x=a", ""), ("1:recorded 2:recorded 3:recorded 4:serving 5:recorded:fail 6:served:a 7:denied x=a", "")]),
    ("evidence-keeps-changing", [("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded x=a", ""), ("1:recorded 2:recorded 3:refused:keeps-changing 4:recorded 5:recorded 6:recorded", "")]),
    ("killed-deploys", [("1:recorded 2:recorded 3:recorded 4:killed 5:killed 6:killed 7:killed 8:recorded 9:pass x=b", ""), ("1:recorded 2:recorded 3:recorded 4:killed 5:killed 6:killed 7:killed 8:recorded 9:pass x=b", "")]),
    ("killed-gateway", [("1:recorded 2:recorded 3:recorded 4:serving 5:killed 6:unreachable 7:serving 8:served:a x=a", "w14"), ("1:recorded 2:recorded 3:recorded 4:serving 5:killed 6:unreachable 7:serving 8:served:a x=a", "")]),
    ("ledger-unreadable", [("1:recorded 2:recorded 3:recorded 4:serving 5:served:a 6:served:a 7:served:a 8:served:a x=a", "w5 w12 w14"), ("1:recorded 2:recorded 3:recorded 4:serving 5:served:a 6:no-record 7:no-evidence 8:served:a x=a", "")]),
    ("ledger-unwritable", [("1:recorded 2:recorded 3:recorded 4:serving 5:served:a 6:denied 7:error 8:error 9:error 10:pass x=a", "w5 w13 w14"), ("1:recorded 2:recorded 3:recorded 4:serving 5:no-record 6:denied 7:error 8:error 9:error 10:pass x=a", "w13")]),
    ("outcome-lost", [("1:recorded 2:recorded 3:recorded 4:serving 5:served:a x=a", "w5 w14"), ("1:recorded 2:recorded 3:recorded 4:serving 5:served:a x=a", "")]),
    ("policy-changes-while-it-serves", [("1:recorded 2:recorded 3:recorded 4:recorded 5:serving 7:recorded 8:served:a 9:error 10:refused:model x=a", ""), ("1:recorded 2:recorded 3:recorded 4:recorded 5:serving 7:recorded 8:served:a 9:error 10:refused:model x=a", "")]),
    ("policy-during-a-deploy", [("1:recorded 2:recorded 3:recorded 5:recorded x=a", "w3"), ("1:recorded 2:recorded 3:refused:policy 5:recorded", "")]),
    ("quiet", [("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:recorded 8:recorded 9:recorded 10:recorded 11:recorded 12:pass 13:pass 14:recorded 15:serving 16:served:a 17:served:b 18:served:a 19:served:b x=a", ""), ("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:recorded 8:recorded 9:recorded 10:recorded 11:recorded 12:pass 13:pass 14:recorded 15:serving 16:served:a 17:served:b 18:served:a 19:served:b x=a", "")]),
    ("refused", [("1:recorded 2:refused:policy 3:recorded 4:refused:model 5:refused:evaluation 6:refused:not-deployed 7:recorded 8:refused:nothing-earlier 9:recorded:fail 10:refused:evaluation 11:refused:evaluation 12:recorded 13:refused:not-better 14:unchanged 15:pass 16:serving 17:bad-request x=a", ""), ("1:recorded 2:refused:policy 3:recorded 4:refused:model 5:refused:evaluation 6:refused:not-deployed 7:recorded 8:refused:nothing-earlier 9:recorded:fail 10:refused:evaluation 11:refused:evaluation 12:recorded 13:refused:not-better 14:unchanged 15:pass 16:serving 17:bad-request x=a", "")]),
    ("report-comes-back", [("1:recorded 2:recorded 3:already 4:fail 5:already", "w7"), ("1:recorded 2:recorded 3:recorded 4:pass 5:already", "")]),
    ("report-fails-later", [("1:recorded 2:pass 3:already 4:pass 5:already", "w7"), ("1:recorded 2:pass 3:recorded 4:inconclusive 5:already", "")]),
    ("rollback-after-a-failed-training", [("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:recorded:fail 8:refused:training 9:recorded x=f", "w2"), ("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:recorded:fail 8:refused:training 9:refused:training x=a", "")]),
    ("rollback-overtaken", [("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:recorded 8:recorded x=a", "w8"), ("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:refused:another-one 8:recorded x=c", "")]),
    ("rollback-to-a-waived-training", [("1:recorded 2:recorded 3:recorded:fail 4:recorded 5:refused:training 6:recorded 7:recorded 8:recorded 9:recorded:fail 10:recorded 11:recorded x=f", "w2"), ("1:recorded 2:recorded 3:recorded:fail 4:recorded 5:refused:training 6:recorded 7:recorded 8:recorded 9:recorded:fail 10:recorded 11:refused:training x=a", "")]),
    ("simulation-alone", [("1:recorded 2:inconclusive 3:pass 4:recorded 5:recorded 6:refused:evaluation 7:inconclusive 8:inconclusive 9:serving 10:denied", ""), ("1:recorded 2:inconclusive 3:pass 4:recorded 5:recorded 6:refused:evaluation 7:inconclusive 8:inconclusive 9:serving 10:denied", "")]),
    ("three-programs", [("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:serving 7:recorded 8:recorded 9:recorded:fail 10:served:b 11:denied 12:denied x=a y=a", "w1"), ("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:serving 7:refused:evaluation 8:refused:evaluation 9:recorded:fail 10:served:b 11:served:b 12:bad-request x=b", "")]),
    ("too-old", [("1:recorded 2:recorded 3:recorded 4:serving 5:served:a 6:served:a 7:denied 8:refused:evaluation 9:inconclusive x=a", ""), ("1:recorded 2:recorded 3:recorded 4:serving 5:served:a 6:served:a 7:denied 8:refused:evaluation 9:inconclusive x=a", "")]),
    ("two-deploys-at-once", [("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:recorded 8:recorded x=c", "w8"), ("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:recorded 8:recorded x=c", "")]),
    ("two-rollbacks", [("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:recorded x=b", "w18"), ("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:recorded x=b", "w18")]),
    ("two-rollbacks-by-number", [("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:recorded x=b", "w17"), ("1:recorded 2:recorded 3:recorded 4:recorded 5:recorded 6:recorded 7:refused:another-one x=a", "")]),
];

#[test]
fn the_model_gives_what_the_trials_showed() {
    for ((name, showed), (file, _)) in SHOWED.iter().zip(FILES) {
        assert_eq!(*name, file);
        // The corrected models end as the first ones did: no fault here holds a record until its age matters.
        for (version, (ended, checks)) in Version::ALL.into_iter().zip(showed.iter().cycle()) {
            for seed in 0..20 {
                let scenario = ControlScenario {
                    seed,
                    ..named(name, version)
                };
                let run = run(&scenario).unwrap();
                let got = outcome_of(&run, &scenario);
                assert_eq!(
                    (got.as_str(), failed(&run).as_str()),
                    (*ended, *checks),
                    "{name} {version:?}"
                );
                assert_eq!(measured(&run, "commands_not_over"), 0);
                assert_eq!(run.report.model, version.model());
            }
        }
    }
}

/// The commit that a model is of.
fn commit_of(version: Version) -> &'static str {
    let of = version.model().strip_prefix("intelos-control-").unwrap();
    of.split('+').next().unwrap()
}

const REAL_SCENARIOS: &str =
    include_str!("../../../docs/06-experiments/data/exp-0114/real-answers-scenarios.jsonl");
const REAL_CASES: &str =
    include_str!("../../../docs/06-experiments/data/exp-0114/real-answers-cases.jsonl");

/// The model's outcome in the words of the script that drove the real programs. It does not see which of two equal
/// models `auto` takes, since prices decide that; and where it killed a program that would have refused, the two
/// leave the same.
fn in_their_words(got: &str, real: &str, scenario: &ControlScenario) -> String {
    let words: Vec<String> = got
        .split(' ')
        .zip(real.split(' ').map(Some).chain(std::iter::repeat(None)))
        .map(|(word, other)| {
            let Some((command, answer)) = word.split_once(':') else {
                return word.into();
            };
            let line = &scenario.workload[command.parse::<usize>().unwrap() - 1].line;
            let auto = matches!(line, Command::Ask { model, .. } if model == "auto");
            let killed = format!("{command}:killed");
            if auto && answer.starts_with("served:") {
                format!("{command}:served:*")
            } else if answer.starts_with("refused:") && other == Some(killed.as_str()) {
                killed
            } else {
                word.into()
            }
        })
        .collect();
    words.join(" ")
}

/// Whether a gate could count what NeuralSurgeon says of a failed training. The two scripts of EXP-0114 told it that every
/// run had ended well, and the third revision of the models takes it as the harness does, which passes the failure on.
fn neuralsurgeon_was_told_otherwise(scenario: &ControlScenario) -> bool {
    let mut lines = scenario.workload.iter().map(|w| &w.line);
    let failed = |line: &Command| {
        matches!(
            line,
            Command::Train {
                result: Trained::Failed,
                ..
            }
        )
    };
    scenario.version.reviewed()
        && lines.any(failed)
        && lines.any(|line| matches!(line, Command::Gate { .. }))
}

/// What the real programs answered at both commits, in words, to the committed scenarios, to twelve written for what
/// damaged copies of the model showed to be untested, and to random ones (EXP-0114).
#[test]
fn the_model_answers_as_the_real_programs_did() {
    let (mut compared, mut left_out) = (0, 0);
    for line in REAL_SCENARIOS.lines().chain(REAL_CASES.lines()) {
        let line = Json::parse(line).unwrap();
        let read = match line.get("scenario").unwrap() {
            Json::Str(name) => named(name, Version::Found),
            json => ControlScenario::from_json(json).unwrap(),
        };
        for version in Version::ALL {
            let scenario = ControlScenario {
                version,
                ..read.clone()
            };
            if neuralsurgeon_was_told_otherwise(&scenario) {
                left_out += 1;
                continue;
            }
            let commit = commit_of(version);
            let real = line.get(commit).unwrap().as_str().unwrap();
            let got = outcome_of(&run(&scenario).unwrap(), &scenario);
            let got = in_their_words(&got, real, &scenario);
            assert_eq!(got, real, "{} {commit}", scenario.name);
            compared += 1;
        }
    }
    assert_eq!((compared, left_out), (1680, 40));
}

const REAL_CODES: &str =
    include_str!("../../../docs/06-experiments/data/exp-0114/real-answers-with-codes.jsonl");

/// The same with another script, which the reviewing agent wrote, and with the number that each program or service
/// gave with its answer. It sees no more than the first one which of two equal models `auto` takes, or whose
/// evaluation the message of a promotion means.
#[test]
fn the_model_ends_as_the_real_programs_did() {
    let (mut compared, mut left_out) = (0, 0);
    for line in REAL_CODES.lines() {
        let line = Json::parse(line).unwrap();
        let read = ControlScenario::from_json(line.get("scenario").unwrap()).unwrap();
        for version in Version::ALL {
            let scenario = ControlScenario {
                version,
                ..read.clone()
            };
            if neuralsurgeon_was_told_otherwise(&scenario) {
                left_out += 1;
                continue;
            }
            let run = run(&scenario).unwrap();
            let mut codes = BTreeMap::new();
            for event in run.network.trace() {
                if let TraceEvent::Observed(_, _, Note::Said { command, code, .. }) = event {
                    codes.insert(*command, *code);
                }
            }
            let told = |word: &str| {
                let Some((command, answer)) = word.split_once(':') else {
                    return Some(word.to_string());
                };
                let command: u64 = command.parse().unwrap();
                let code = codes.get(&command).map(|code| format!("({code})"));
                let code = code.unwrap_or_default();
                match &scenario.workload[command as usize - 1].line {
                    Command::Change(_) => None,
                    Command::Ask { model, .. }
                        if model == "auto" && answer.starts_with("served") =>
                    {
                        Some(format!("{command}:served:*{code}"))
                    }
                    Command::Promote { .. } if answer == "refused:incumbent" => {
                        Some(format!("{command}:refused:evaluation{code}"))
                    }
                    _ => Some(format!("{word}{code}")),
                }
            };
            let got = outcome_of(&run, &scenario);
            let got: Vec<String> = got.split(' ').filter_map(told).collect();
            let commit = commit_of(version);
            let real = line.get(commit).unwrap().as_str().unwrap();
            assert_eq!(got.join(" "), real, "{} {commit}", scenario.name);
            compared += 1;
        }
    }
    assert_eq!((compared, left_out), (2308, 92));
}

const REAL_AGES: &str =
    include_str!("../../../docs/06-experiments/data/exp-0116/real-answers-ages.jsonl");

/// What the real programs answered where the time of a record matters (EXP-0116): every random case in which a first
/// model was wrong, and some of the others. The corrected models are right in all of them.
#[test]
fn the_corrected_model_dates_records_as_the_real_programs_do() {
    let (mut compared, mut wrong) = (0, 0);
    for line in REAL_AGES.lines() {
        let line = Json::parse(line).unwrap();
        let read = ControlScenario::from_json(line.get("scenario").unwrap()).unwrap();
        for version in Version::ALL {
            let scenario = ControlScenario {
                version,
                ..read.clone()
            };
            let run = run(&scenario).unwrap();
            let commit = commit_of(version);
            let text = |key: &str| line.get(key).unwrap().as_str().unwrap();
            let real = (text(commit), text(&format!("{commit} failed")));
            let mut checks: Vec<String> =
                failed(&run).split_whitespace().map(String::from).collect();
            checks.sort_by_key(|c| c[1..].parse::<i64>().unwrap());
            let mut theirs: Vec<&str> = real.1.split_whitespace().collect();
            theirs.sort_by_key(|c| c[1..].parse::<i64>().unwrap());
            let got = outcome_of(&run, &scenario);
            let same = got == real.0 && checks == theirs;
            if version.dates_as_read() {
                assert!(same, "{} {version:?}: {got}, {checks:?}", scenario.name);
                compared += 1;
            } else {
                wrong += usize::from(!same);
            }
        }
    }
    // The 99 that EXP-0116 counts, but for one in which only the number of attempts differs.
    assert_eq!((compared, wrong), (930, 98));
}

fn steps_of(version: Version) -> impl Iterator<Item = Step> {
    Step::ALL
        .iter()
        .copied()
        .filter(move |s| version.has_step(*s))
}

/// How many runs had a fault that struck, and in how many each check failed.
#[derive(Debug, Default)]
struct Seen {
    struck: usize,
    by_check: BTreeMap<String, usize>,
    of_w1: Vec<String>,
}

impl Seen {
    fn add(&mut self, scenario: &ControlScenario) {
        let run = run(scenario).unwrap();
        assert_eq!(measured(&run, "commands_not_over"), 0, "{scenario:?}");
        self.struck += usize::from(measured(&run, "faults_that_struck") > 0);
        for id in failed(&run).split_whitespace() {
            *self.by_check.entry(id.into()).or_default() += 1;
        }
        let w1 = &run.report.checks[0];
        self.of_w1
            .extend(w1.violations.iter().map(|v| v.message.clone()));
    }

    fn checks(&self) -> Vec<&str> {
        self.by_check.keys().map(String::as_str).collect()
    }
}

/// One program is killed or held up before every step of every command, while the next ones go on.
#[test]
fn a_kill_and_a_pause_at_every_step() {
    for (version, checks) in [
        (Version::Found, vec!["w14", "w17", "w18", "w2", "w8"]),
        // Two rollbacks by operators who do not say which deployment they mean.
        (Version::Repaired, vec!["w18"]),
        (Version::FoundM2, vec!["w14", "w17", "w18", "w2", "w8"]),
        (Version::RepairedM2, vec!["w18"]),
        (Version::FoundM3, vec!["w14", "w17", "w18", "w2", "w8"]),
        (Version::RepairedM3, vec!["w18"]),
        (Version::FoundM4, vec!["w14", "w17", "w18", "w2", "w8"]),
        (Version::RepairedM4, vec!["w18"]),
    ] {
        let mut seen = Seen::default();
        for name in [
            "quiet",
            "refused",
            "two-rollbacks-by-number",
            "rollback-to-a-waived-training",
        ] {
            let base = named(name, version);
            for command in 1..=base.workload.len() as u64 {
                for before in steps_of(version) {
                    let place = Place {
                        command,
                        before,
                        number: 0,
                    };
                    for what in [
                        What::Kill(place),
                        What::Pause(place, 30),
                        What::Pause(place, 200),
                    ] {
                        seen.add(&ControlScenario {
                            faults: vec![Fault {
                                at: 1,
                                what,
                                until: None,
                            }],
                            ..base.clone()
                        });
                    }
                }
            }
        }
        assert_eq!(seen.checks(), checks, "{version:?} {seen:#?}");
        assert!(seen.struck > 1000, "{seen:?}");
    }
}

/// Up to fourteen commands on three models, often several at once, with up to three faults.
fn random(version: Version, seed: i64) -> ControlScenario {
    let mut stream = SplitMix64::stream(seed, &[114]);
    let mut below = |bound: i64| stream.next_bounded(bound).unwrap();
    let mut scenario = named("quiet", version);
    scenario.name = format!("random-{seed}");
    (scenario.seed, scenario.jitter) = (seed, below(4));
    scenario.config.max_age = [None, Some(150), Some(600)][below(3) as usize];
    scenario.workload.truncate(5);
    scenario.faults.clear();
    let mut at = 110;
    let count = 4 + below(11);
    for i in 0..count {
        let model = ["a", "b", "f"][below(3) as usize].to_string();
        let alias = ["x", "x", "y"][below(3) as usize].to_string();
        let result = [
            Status::Pass,
            Status::Pass,
            Status::Inconclusive,
            Status::Fail,
        ][below(4) as usize];
        let (api, half) = (below(3) == 0, below(2) == 0);
        let line = match below(20) {
            0..=2 => Command::Evaluate {
                model,
                result,
                part: below(4) == 0,
            },
            3..=6 => Command::Deploy {
                alias,
                model,
                waive: !api && below(3) == 0,
                api,
            },
            7..=9 => {
                let deploys = |w: &(usize, &Work)| {
                    matches!(w.1.line, Command::Deploy { .. } | Command::Promote { .. })
                };
                let earlier: Vec<u64> = scenario
                    .workload
                    .iter()
                    .enumerate()
                    .filter(deploys)
                    .map(|(i, _)| i as u64 + 1)
                    .collect();
                let saw = earlier.last().filter(|_| half).copied();
                Command::Rollback {
                    alias,
                    saw,
                    names: saw.is_some() && below(2) == 0,
                    api,
                }
            }
            10 => Command::Promote {
                alias,
                model,
                better: below(4) > 0,
                waive: false,
            },
            11 => Command::Train {
                model: "f".into(),
                weights: ["w1", "w1", "w2"][below(3) as usize].into(),
                result: [Trained::Passed, Trained::Warned, Trained::Failed][below(3) as usize],
            },
            12 => Command::Read {
                subject: "app".into(),
                report: format!("r{}", below(3)),
                commit: 1 + below(2),
                result,
            },
            13 => {
                let sent = scenario.workload.iter().rev().find_map(|w| match &w.line {
                    Command::Ingest(e) => Some(e.clone()),
                    _ => None,
                });
                let simulated = below(4) == 0;
                // Now and then the same file comes again.
                Command::Ingest(sent.filter(|_| below(3) == 0).unwrap_or(Envelope {
                    source: if simulated { "chronos" } else { "bench" }.into(),
                    about: match half {
                        true => About::Model(model),
                        false => About::Subject("s1".into()),
                    },
                    id: format!("e{i}"),
                    result,
                    weights: None,
                    part: half && below(3) == 0,
                    claim: match simulated {
                        true => Claim::False,
                        false => Claim::No,
                    },
                    binding: [Binding::Nothing, Binding::Nothing, Binding::Wrong]
                        [below(3) as usize],
                }))
            }
            14 => Command::Gate {
                requires: if half {
                    vec!["codeproof".into()]
                } else {
                    vec![]
                },
            },
            15 => match below(4) {
                0 => Command::Change(Change::Data(2 + i)),
                1 => {
                    let now = Project {
                        commit: 1 + below(2),
                        readable: half,
                    };
                    Command::Change(Change::Project {
                        name: "app".into(),
                        now,
                    })
                }
                _ => {
                    let mut config = scenario.config.clone();
                    config.models.remove(if half { "b" } else { "f" });
                    Command::Change(Change::Config(config))
                }
            },
            16 => Command::Approve,
            17 => Command::Serve,
            _ => Command::Ask {
                model: ["x", "y", "auto", "a"][below(4) as usize].into(),
                task: half,
            },
        };
        scenario.workload.push(Work { at, line });
        at += [1, 3, 10, 25, 70][below(5) as usize];
    }
    let steps: Vec<Step> = steps_of(version).collect();
    for _ in 0..below(4) {
        let after = 100 + below(at - 100);
        let what = match below(8) {
            0 => What::Clock([20_000, -20_000, 100][below(3) as usize]),
            1 => What::Unreadable,
            2 => What::Unwritable,
            kind => {
                let command = 6 + below(count) as u64;
                let before = steps[below(steps.len() as i64) as usize];
                let place = Place {
                    command,
                    before,
                    number: 0,
                };
                match kind {
                    3 | 4 => What::Kill(place),
                    _ => What::Pause(place, 5 + below(60)),
                }
            }
        };
        if let What::Kill(p) | What::Pause(p, _) = what {
            if matches!(
                scenario.workload[p.command as usize - 1].line,
                Command::Change(_)
            ) {
                continue;
            }
        }
        let until =
            matches!(what, What::Unreadable | What::Unwritable).then(|| after + 20 + below(200));
        scenario.faults.push(Fault {
            at: after,
            what,
            until,
        });
    }
    scenario
}

/// What changed between the look at the evidence and the record, when `w1` fails at `f9a021b`: the repair looks for
/// newer records, and a file or the clock is none.
const NO_RECORD: [&str; 3] = ["is too old", "was made with data", "is from the future"];

#[test]
fn random_runs() {
    for (version, checks) in [
        (
            Version::Found,
            vec![
                "w1", "w12", "w13", "w14", "w15", "w17", "w18", "w2", "w3", "w5", "w6", "w7", "w8",
            ],
        ),
        (Version::Repaired, vec!["w1", "w13", "w18"]),
        (
            Version::FoundM2,
            vec![
                "w1", "w12", "w13", "w14", "w15", "w17", "w18", "w2", "w3", "w5", "w6", "w7", "w8",
            ],
        ),
        (Version::RepairedM2, vec!["w1", "w13", "w18"]),
        (
            Version::FoundM3,
            vec![
                "w1", "w12", "w13", "w14", "w15", "w17", "w18", "w2", "w3", "w5", "w6", "w7", "w8",
            ],
        ),
        (Version::RepairedM3, vec!["w1", "w13", "w18"]),
        (
            Version::FoundM4,
            vec![
                "w1", "w12", "w13", "w14", "w15", "w17", "w18", "w2", "w3", "w5", "w6", "w7", "w8",
            ],
        ),
        (Version::RepairedM4, vec!["w1", "w13", "w18"]),
    ] {
        let mut seen = Seen::default();
        for seed in 0..10_000 {
            seen.add(&random(version, seed));
        }
        assert_eq!(seen.checks(), checks, "{version:?} {seen:#?}");
        assert!(seen.struck > 4000, "{seen:?}");
        if version.repaired() {
            let known = |m: &String| NO_RECORD.iter().any(|why| m.contains(why));
            let other: Vec<&String> = seen.of_w1.iter().filter(|m| !known(m)).collect();
            assert!(other.is_empty(), "{other:?}");
        }
    }
}

#[test]
fn a_scenario_is_written_as_it_is_read() {
    for (name, text) in FILES {
        let scenario = read(text);
        assert_eq!(scenario.name, name);
        assert_eq!(
            read(&scenario.resolved().compact()).resolved(),
            scenario.resolved()
        );
    }
    for seed in 0..200 {
        let scenario = random(Version::Repaired, seed);
        let again = read(&scenario.resolved().compact());
        assert_eq!(again.resolved(), scenario.resolved());
    }
}

/// The limits themselves: a record of the greatest age and one of the greatest skew count.
#[test]
fn the_age_and_the_skew_that_still_count() {
    let scenario = named("too-old", Version::Repaired);
    let config = super::Config {
        max_age: Some(100),
        ..scenario.config
    };
    let inputs = posture::Inputs {
        data: 1,
        projects: BTreeMap::new(),
    };
    let detail = Detail::Evaluation {
        weights: None,
        data: Some(1),
        part: false,
    };
    let record = Record {
        seq: 1,
        after: 0,
        at: 5000,
        source: "intelos".into(),
        subject: "t/a".into(),
        kind: EVALUATION,
        status: Some(Status::Pass),
        payload: "1".into(),
        claim: Claim::No,
        binding: Binding::Nothing,
        commit: 1,
        detail,
    };
    let mut ledger = Ledger::default();
    ledger.append(record);
    let counts = |version, now| {
        let records = posture::latest(&ledger);
        posture::count(version, &config, now, records, &inputs)[0].counts
    };
    for version in Version::ALL {
        assert_eq!(counts(version, 5099), Status::Pass);
        // The clock goes on within a tick, so at the limit the real age is over it.
        let at_the_limit = match version.dates_as_read() {
            true => Status::Inconclusive,
            false => Status::Pass,
        };
        assert_eq!(counts(version, 5100), at_the_limit);
        assert_eq!(counts(version, 5101), Status::Inconclusive);
        assert_eq!(counts(version, 2000), Status::Pass);
        let ahead = match version.repaired() {
            true => Status::Inconclusive,
            false => Status::Pass,
        };
        assert_eq!(counts(version, 1999), ahead);
    }
}

/// A gateway that cannot read its ledger chooses from evidence of up to three refreshes, and not one tick longer. It
/// sends nothing even so, since it cannot record the request.
#[test]
fn how_long_a_gateway_lives_on_what_it_has() {
    let mut base = named("ledger-unreadable", Version::Repaired);
    let broken = base.faults[0].at;
    let asks = |w: &&Work| matches!(w.line, Command::Ask { .. });
    let line = base.workload.iter().find(asks).unwrap().line.clone();
    base.workload.retain(|w| w.at < broken);
    base.faults[0].until = None;
    let command = base.workload.len() + 1;
    let mut answers = Vec::new();
    for later in 1..200 {
        let mut scenario = base.clone();
        let line = line.clone();
        scenario.workload.push(Work {
            at: broken + later,
            line,
        });
        let run = run(&scenario).unwrap();
        assert_eq!(failed(&run), "", "{later}");
        let age = run
            .network
            .trace()
            .iter()
            .rev()
            .find_map(|event| match event {
                TraceEvent::Observed(
                    _,
                    _,
                    Note::Routed {
                        looked, refreshed, ..
                    },
                ) => Some(looked - refreshed),
                _ => None,
            });
        let chosen = outcome_of(&run, &scenario).contains(&format!("{command}:no-record"));
        answers.push((age.unwrap(), chosen));
    }
    assert!(answers.contains(&(149, true)) && answers.contains(&(150, false)));
    assert!(answers.iter().all(|(age, chosen)| *chosen == (*age < 150)));
}

/// The requests share one connection to the ledger: whoever refreshes the evidence finishes before the next one reads.
#[test]
fn requests_refresh_one_after_the_other() {
    for version in Version::ALL {
        let mut scenario = named("quiet", version);
        let asks = |w: &&Work| matches!(w.line, Command::Ask { .. });
        let at = scenario.workload.last().unwrap().at + 100;
        let line = scenario.workload.iter().find(asks).unwrap().line.clone();
        let first = scenario.workload.len() as u64 + 1;
        for i in 0..2 {
            let line = line.clone();
            scenario.workload.push(Work { at: at + i, line });
        }
        let run = run(&scenario).unwrap();
        let mut reads = Vec::new();
        for event in run.network.trace() {
            if let TraceEvent::Observed(_, _, Note::Read { command, .. }) = event {
                if *command >= first {
                    reads.push(*command);
                }
            }
        }
        assert_eq!(reads.len(), 6);
        assert!(reads.is_sorted(), "{reads:?}");
    }
}

/// A horizon that is too short leaves commands that are not over, and the numbers say so.
#[test]
fn a_run_that_the_horizon_cuts() {
    let mut scenario = named("two-rollbacks", Version::Repaired);
    assert_eq!(measured(&run(&scenario).unwrap(), "commands_not_over"), 0);
    scenario.horizon = 90;
    assert_eq!(measured(&run(&scenario).unwrap(), "commands_not_over"), 2);
}

#[test]
fn what_the_reader_refuses() {
    let good = |work: &str, fault: &str| {
        format!(
            r#"{{"schema":"chronos-scenario/1","name":"n","model":"intelos-control-f9a021b","scenario":"n","seed":1,"conditions":{{"jitter":0,"loss":0}},"cluster":{{"models":[{{"name":"a"}},{{"name":"f","weights":"w","base":"a"}}]}},"workload":[{{"at":1,"node":"n1","data":{{"version":1}}}},{{"at":2,"node":"n1",{work}}}],"faults":[{fault}]}}"#
        )
    };
    let refused = |text: String| match Json::parse(&text) {
        Ok(json) => match ControlScenario::from_json(&json) {
            Ok(_) => panic!("read: {text}"),
            Err(error) => error.to_string(),
        },
        Err(error) => panic!("no JSON: {error} {text}"),
    };
    let deploy = r#""deploy":{"model":"a"}"#;
    read(&good(deploy, ""));
    for (from, to, why) in [
        ("\"loss\":0", "\"loss\":1", "loss must be 0"),
        (
            "intelos-control-f9a021b",
            "intelos-control-1",
            "Expected one of the models",
        ),
        ("\"seed\":1", "\"seed\":-1", "must not be negative"),
        ("{\"name\":\"a\"}", "{\"name\":\"f\"}", "given once"),
        ("{\"name\":\"a\"}", "{\"name\":\"auto\"}", "given once"),
        ("\"base\":\"a\"", "\"base\":\"f\"", "is no other model"),
        ("\"base\":\"a\"", "\"base\":\"z\"", "is no other model"),
        ("\"base\":\"a\"", "\"size\":\"a\"", "size"),
        (
            "\"node\":\"n1\",\"deploy\"",
            "\"node\":\"n2\",\"deploy\"",
            "Unknown node n2",
        ),
        ("\"version\":1", "\"version\":0", "version"),
        (
            r#"{"name":"a"},{"name":"f","weights":"w","base":"a"}"#,
            "",
            "has 1 to 10 models",
        ),
    ] {
        let text = good(deploy, "");
        assert!(text.contains(from), "{from}");
        let says = refused(text.replacen(from, to, 1));
        assert!(says.contains(why), "{says}");
    }
    let more: String = (0..9).map(|i| format!(r#"{{"name":"m{i}"}},"#)).collect();
    let says = refused(good(deploy, "").replacen(
        "{\"name\":\"a\"}",
        &format!("{more}{{\"name\":\"a\"}}"),
        1,
    ));
    assert!(says.contains("has 1 to 10 models"), "{says}");
    let Json::Object(mut fields) = Json::parse(&good(deploy, "")).unwrap() else {
        unreachable!();
    };
    for (key, value) in &mut fields {
        if key == "workload" {
            *value = Json::Array(vec![]);
        }
    }
    let says = refused(Json::Object(fields).compact());
    assert!(says.contains("at least one command"), "{says}");
    for (work, why) in [
        (r#""deploy":{"model":"a"},"serve":{}"#, "has one of"),
        (r#""sell":{}"#, "sell"),
        (
            r#""deploy":{"model":"a","alias":"f"}"#,
            "is a model and the name of a deployment",
        ),
        (
            r#""deploy":{"model":"a","waive":true,"via":"api"}"#,
            "takes no waiver",
        ),
        (
            r#""deploy":{"model":"a","waive":1}"#,
            "must be true or false",
        ),
        (r#""rollback":{"names":true}"#, "says which with saw"),
        (r#""rollback":{"saw":1}"#, "is no earlier deploy"),
        (r#""rollback":{"saw":2}"#, "is no earlier deploy"),
        (
            r#""evaluate":{"model":"a","result":"good"}"#,
            "Unknown result good",
        ),
        (r#""gate":{"requires":["a b"]}"#, "SOURCE or SOURCE/SUBJECT"),
        (
            r#""envelope":{"source":"intelos","model":"a","id":"e","result":"pass"}"#,
            "has its own commands",
        ),
        (
            r#""envelope":{"source":"b","id":"e","result":"pass"}"#,
            "about a model or a subject",
        ),
        (
            r#""envelope":{"source":"b","subject":"t/a","id":"e","result":"pass"}"#,
            "without a slash",
        ),
        (
            r#""envelope":{"source":"chronos","model":"a","id":"e","result":"pass","simulation":"valid"}"#,
            "A valid simulation",
        ),
        (
            r#""envelope":{"source":"chronos","model":"a","id":"e","result":"pass"}"#,
            "has to satisfy the contract",
        ),
        (
            r#""envelope":{"source":"b","subject":"simulation:s","id":"e","result":"pass"}"#,
            "has to satisfy the contract",
        ),
        (
            r#""envelope":{"source":"b","subject":"simulation:s","id":"e","result":"pass","simulation":"valid"}"#,
            "A valid simulation",
        ),
        (
            r#""envelope":{"source":"chronos","subject":"s","id":"e","result":"pass","simulation":"valid"}"#,
            "A valid simulation",
        ),
        (r#""deploy":{"model":"a","alias":"X"}"#, "lowercase letters"),
        (
            r#""deploy":{"model":"a","alias":"-x"}"#,
            "lowercase letters",
        ),
        (r#""gate":{"requires":["b/"]}"#, "SOURCE or SOURCE/SUBJECT"),
        (r#""gate":{"requires":["B/s"]}"#, "SOURCE or SOURCE/SUBJECT"),
        (r#""gate":{"requires":["/s"]}"#, "SOURCE or SOURCE/SUBJECT"),
        (
            r#""gate":{"requires":["b/a s"]}"#,
            "SOURCE or SOURCE/SUBJECT",
        ),
        (
            r#""gate":{"requires":["neuralsurgeon"]}},{"at":3,"node":"n1","train":{"model":"f","weights":"w","result":"pass"}"#,
            "no gate can require it",
        ),
        (
            r#""envelope":{"source":"b","subject":"s","id":"e","result":"pass","part":true}"#,
            "belong to an evaluation",
        ),
        (
            r#""envelope":{"source":"b","model":"a","id":"e","result":"pass","binding":"commit"}"#,
            "about a project",
        ),
        (
            r#""envelope":{"source":"b","subject":"s","id":"e","result":"pass"}},{"at":3,"node":"n1","envelope":{"source":"b","subject":"s","id":"e","result":"fail"}"#,
            "The same id is the same file",
        ),
    ] {
        let says = refused(good(work, ""));
        assert!(says.contains(why), "{says}");
    }
    let named = |letters: usize| {
        let name = format!("a_b-{}", "c".repeat(letters - 4));
        good(&format!(r#""deploy":{{"model":"a","alias":"{name}"}}"#), "")
    };
    ControlScenario::from_json(&Json::parse(&named(64)).unwrap()).unwrap();
    assert!(refused(named(65)).contains("1 to 64"));
    for (fault, why) in [
        (r#"{"at":1,"kind":"fire"}"#, "Unknown fault fire"),
        (
            r#"{"at":1,"kind":"kill","command":1,"before":"append"}"#,
            "is no program",
        ),
        (
            r#"{"at":1,"kind":"kill","command":3,"before":"append"}"#,
            "command",
        ),
        (
            r#"{"at":1,"kind":"kill","command":2,"before":"lunch"}"#,
            "Unknown before lunch",
        ),
        (
            r#"{"at":1,"kind":"pause","command":2,"before":"append"}"#,
            "ticks",
        ),
        (r#"{"at":5,"kind":"unreadable","until":5}"#, "until"),
        (r#"{"at":5,"kind":"clock"}"#, "by"),
    ] {
        let says = refused(good(deploy, fault));
        assert!(says.contains(why), "{says}");
    }
    // A step that came with the repair is none of the first model's.
    let text = good(
        deploy,
        r#"{"at":1,"kind":"kill","command":2,"before":"read-newest"}"#,
    );
    read(&text);
    let says = refused(text.replace("f9a021b", "209ae9f"));
    assert!(says.contains("Unknown before read-newest"), "{says}");
}
