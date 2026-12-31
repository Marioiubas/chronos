//! The Constellation model's tests (ADR-0075, K1): the committed scenarios against what the trials showed, the calls of
//! the real program, a fault at every call and at every step of a task, random runs, and the reader's refusals. Every
//! run here is a simulated result; `real-calls-*.jsonl` holds what the real executor did on scripted devices.

use super::device::{Kind, Machine};
use super::outcome::outcome;
use super::scenario::{run, ExecRun, ExecScenario, Fault, What, Work};
use super::task::Step;
use super::{
    joined, Answer, Call, Cause, Command, Device, Ending, File, Note, Trouble, Value, Version,
};
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::simulation::SplitMix64;
use std::collections::{BTreeMap, BTreeSet};

macro_rules! file {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../scenarios/constellation/", $name, ".json")),
        )
    };
}

const FILES: [(&str, &str); 19] = [
    file!("t1-refused-calculation"),
    file!("t1-failed-read"),
    file!("t2-two-without-memory"),
    file!("t3-free-fails"),
    file!("t4-infinite-output"),
    file!("t5-old-result-stays"),
    file!("t5-disk-full"),
    file!("t6-restore-fails-again"),
    file!("t6-wait-fails-again"),
    file!("wait-without-memory"),
    file!("old-work-still-out"),
    file!("late-result"),
    file!("hangs-for-ever"),
    file!("both-devices-fail"),
    file!("allowed-device-only"),
    file!("killed-task"),
    file!("no-fault"),
    file!("no-fault-task"),
    file!("no-fault-crowded"),
];

fn read(text: &str) -> ExecScenario {
    ExecScenario::from_json(&Json::parse(text).unwrap()).unwrap()
}

fn named(name: &str, version: Version) -> ExecScenario {
    let (_, text) = FILES.iter().find(|(n, _)| *n == name).unwrap();
    ExecScenario {
        version,
        ..read(text)
    }
}

fn notes(run: &ExecRun) -> impl Iterator<Item = (i64, &Note)> {
    run.network.trace().iter().filter_map(|event| match event {
        TraceEvent::Observed(time, _, note) => Some((time.ticks() as i64, note)),
        _ => None,
    })
}

/// The first part of each failed check's id, in the checks' order.
fn failed(run: &ExecRun) -> String {
    let bad = run.report.checks.iter().filter(|c| c.status() == "fail");
    let ids: Vec<&str> = bad.map(|c| c.id.split('-').next().unwrap()).collect();
    ids.join(" ")
}

fn measured(run: &ExecRun, name: &str) -> i128 {
    let measured = &run.report.extra.as_ref().unwrap().measurements;
    measured.get(name).unwrap().as_int().unwrap()
}

/// Each scenario with the outcome and the failed checks at `0a79ab6`, and at `f38e3d1`.
#[rustfmt::skip]
const SHOWED: [(&str, [(&str, &str); 2]); 19] = [
    ("t1-refused-calculation", [("1:ok/d0:device-error:quarantined:c&d&e/d0", "k4"), ("1:ok/d0:device-error:quarantined:c&d&e/d0", "")]),
    ("t1-failed-read", [("1:ok/d0:device-error:quarantined:c&e/d0", "k4"), ("1:ok/d0:device-error:quarantined:c&e/d0", "")]),
    ("t2-two-without-memory", [("1:ok/d0:out-of-memory:quarantined:c&e&f/d0 2:ok/none/d0", "k5"), ("1:ok/d0:out-of-memory:excluded:c&e&f/none 2:ok/none/none", "")]),
    ("t3-free-fails", [("1:ok/none/none 2:ok/none/none", "k4 k5 k6 k9"), ("1:ok/d0:device-error:quarantined:none/d0 2:ok/none/d0", "")]),
    ("t4-infinite-output", [("1:0 result.json:1:ok report.txt", "k8"), ("1:1 result.json:1:failed report.txt", "")]),
    ("t5-old-result-stays", [("1:0 2:1 result.json:1:ok report.txt", "k8"), ("1:0 2:1", "")]),
    ("t5-disk-full", [("1:0 2:1 result.json:1:ok report.txt result.tmp", "k8"), ("1:0 2:1 report.txt", "")]),
    ("t6-restore-fails-again", [("1:ok/d0:timeout:quarantined:c&e/d0 2:restored/none/none 3:ok/none/none", "k5 k6 k9"), ("1:ok/d0:timeout:quarantined:c&e/d0 2:restored/device-error/d0 3:ok/none/d0", "")]),
    ("t6-wait-fails-again", [("1:ok/d0:timeout:quarantined:c&e/d0 2:restored/none/none 3:ok/d0:timeout:quarantined:c&e/d0", "k5 k9"), ("1:ok/d0:timeout:quarantined:c&e/d0 2:restored/device-error/d0 3:ok/none/d0", "")]),
    ("wait-without-memory", [("1:ok/d0:out-of-memory:quarantined:c&e/d0", "k2 k5"), ("1:ok/d0:out-of-memory:quarantined:c&e/d0", "")]),
    // What the model found: the documents of `f38e3d1` promise more than its code does.
    ("old-work-still-out", [("1:ok/d0:timeout:quarantined:c&e/d0 2:restored/none/none 3:ok/d0:device-error:quarantined:c&d&e/d0", "k4"), ("1:ok/d0:timeout:quarantined:c&e/d0 2:restored/none/none 3:ok/d0:device-error:quarantined:c&d&e/d0", "k4")]),
    ("late-result", [("1:ok/d0:timeout:quarantined:c&e/d0 2:ok/none/d0 3:restored/none/none 4:ok/none/none", "k4"), ("1:ok/d0:timeout:quarantined:c&e/d0 2:ok/none/d0 3:restored/none/none 4:ok/none/none", "")]),
    ("hangs-for-ever", [("1:ok/d0:timeout:quarantined:c&e/d0 2:restored/none/none 3:ok/d0:timeout:quarantined:c&e/d0 4:restored/none/none 5:ok/d0:timeout:quarantined:c&e/d0", ""), ("1:ok/d0:timeout:quarantined:c&e/d0 2:restored/none/none 3:ok/d0:timeout:quarantined:c&e/d0 4:restored/none/none 5:ok/d0:timeout:quarantined:c&e/d0", "")]),
    ("both-devices-fail", [("1:failed:no-device:device-error/d0+d1", "k4"), ("1:failed:no-device:device-error/d0+d1", "")]),
    ("allowed-device-only", [("1:failed:no-device:device-error/d0 2:ok/d1:out-of-memory:excluded:c&d&e/d0", "k4"), ("1:failed:no-device:device-error/d0 2:ok/d1:out-of-memory:excluded:c&d&e/d0", "")]),
    ("killed-task", [("1:0 2:killed result.json:1:ok report.txt", "k8"), ("1:0 2:killed report.txt", "")]),
    ("no-fault", [("1:ok/none/none 2:ok/none/none 3:restored/none/none 4:ok/none/none", ""), ("1:ok/none/none 2:ok/none/none 3:restored/none/none 4:ok/none/none", "")]),
    ("no-fault-task", [("1:0 2:0 result.json:2:ok report.txt", ""), ("1:0 2:0 result.json:2:ok report.txt", "")]),
    ("no-fault-crowded", [("1:ok/none/none 2:ok/none/none", ""), ("1:ok/none/none 2:ok/none/none", "")]),
];

#[test]
fn the_model_gives_what_the_trials_showed() {
    for ((name, showed), (file, _)) in SHOWED.iter().zip(FILES) {
        assert_eq!(*name, file);
        for (version, (ended, checks)) in Version::ALL.into_iter().zip(showed) {
            for seed in 0..20 {
                let scenario = ExecScenario {
                    seed,
                    ..named(name, version)
                };
                let run = run(&scenario).unwrap();
                let got = outcome(run.network.trace(), scenario.workload.len());
                assert_eq!((got.as_str(), failed(&run).as_str()), (*ended, *checks));
                assert_eq!(
                    measured(&run, "faults_that_struck"),
                    scenario.faults.len() as i128,
                    "{name} {version:?}"
                );
                assert_eq!(run.report.model, version.model());
            }
        }
    }
}

/// What a run does to the devices and answers, in the words of the comparison with the real program.
fn as_compared(run: &ExecRun) -> String {
    let list = |devices: &[Device]| joined(devices);
    let mut lines: Vec<String> = Vec::new();
    // Memory is freed in the order of a hash map: frees that follow each other are compared as a set.
    let mut frees: Vec<String> = Vec::new();
    for (_, note) in notes(run) {
        let line = match note {
            Note::Called {
                device: d,
                call,
                answer,
            } => match call {
                Call::Free { .. } => {
                    frees.push(format!("free {d} {answer}"));
                    continue;
                }
                Call::Reserve { .. } => format!("reserve {d} {answer}"),
                Call::CopyIn { buffer, .. } => format!("copy-in {d} {buffer} {answer}"),
                Call::CopyOut { buffer, .. } => format!("copy-out {d} {buffer} {answer}"),
                Call::Submit { inputs, output, .. } => {
                    format!("submit {d} {} -> {output} {answer}", joined(inputs))
                }
                Call::Wait { ticket } => format!("wait {d} {ticket} {answer}"),
                Call::Abandon { ticket } => format!("abandon {d} {ticket}"),
            },
            Note::Started { command, .. } => format!("--- {command}"),
            Note::RunEnded {
                ending,
                quarantined,
                ..
            } => {
                let ended = match ending {
                    Ending::Ran { report, .. } => {
                        let mut report: Vec<String> =
                            report.iter().map(|e| e.to_string()).collect();
                        report.sort();
                        format!("ok {}", joined(&report))
                    }
                    // The real error does not say whether it was the limit that ended the run.
                    Ending::Failed(Cause::TooManyRecoveries(t)) => format!("failed {}", t.word()),
                    Ending::Failed(Cause::NoDevice(None)) => "failed no-device".into(),
                    Ending::Failed(Cause::NoDevice(Some(t))) => {
                        format!("failed no-device {}", t.word())
                    }
                };
                format!("ended {ended} quarantined {}", list(quarantined))
            }
            Note::Restored {
                failed,
                quarantined,
                ..
            } => format!(
                "restored {} quarantined {}",
                failed.map_or("none", Trouble::word),
                list(quarantined)
            ),
            _ => continue,
        };
        frees.sort();
        lines.append(&mut frees);
        lines.push(line);
    }
    frees.sort();
    lines.append(&mut frees);
    lines.push(format!(
        "memory {}",
        measured(run, "buffers_taken_at_the_end")
    ));
    lines.join("; ")
}

/// Eighty cases of the random comparison with the real executor, chosen because they show the most different things, and
/// nine that a reviewer or a damaged copy of this model asked for. EXP-0108 says how they were made.
#[test]
fn every_call_is_the_one_that_the_real_program_made() {
    let data = [
        include_str!("../../../docs/06-experiments/data/exp-0108/real-calls-0a79ab6.jsonl"),
        include_str!("../../../docs/06-experiments/data/exp-0108/real-calls-f38e3d1.jsonl"),
    ];
    for (version, cases) in Version::ALL.into_iter().zip(data) {
        let mut calls = 0;
        for case in cases.lines() {
            let case = Json::parse(case).unwrap();
            let scenario = ExecScenario::from_json(case.get("scenario").unwrap()).unwrap();
            assert_eq!(scenario.version, version);
            let run = run(&scenario).unwrap();
            let real = case.get("real").unwrap().as_str().unwrap();
            assert_eq!(as_compared(&run), real, "{}", scenario.name);
            calls += measured(&run, "device_calls");
        }
        assert_eq!(cases.lines().count(), 89);
        assert!(calls > 4000, "{calls}");
    }
}

fn device_fault(at: i64, device: Device, call: Kind, trouble: Trouble, number: i64) -> Fault {
    Fault {
        at,
        what: What::Device {
            device,
            call,
            trouble,
        },
        number,
        times: Some(1),
    }
}

/// How many runs had a fault that struck, and in how many each check failed.
#[derive(Debug, Default, PartialEq)]
struct Seen {
    struck: usize,
    by_check: BTreeMap<String, usize>,
    /// The runs in which `k4` failed and memory was freed on a device with old work outstanding.
    of_old_work: usize,
}

impl Seen {
    /// Returns whether a fault struck.
    fn add(&mut self, scenario: &ExecScenario) -> bool {
        let run = run(scenario).unwrap();
        let struck = measured(&run, "faults_that_struck") > 0;
        self.struck += usize::from(struck);
        for id in failed(&run).split_whitespace() {
            *self.by_check.entry(id.into()).or_default() += 1;
            self.of_old_work += usize::from(id == "k4" && old_work(&run));
        }
        struck
    }

    fn checks(&self) -> Vec<&str> {
        self.by_check.keys().map(String::as_str).collect()
    }
}

/// One fault at every call of every device, once and for good, in runs that go on for several commands.
#[test]
fn a_fault_at_every_call() {
    for (version, checks) in [
        (Version::Found, vec!["k2", "k4", "k5", "k6", "k9"]),
        // `k4` as in `old-work-still-out`: work that hung is still out after a restore, and the device fails again.
        (Version::Repaired, vec!["k4"]),
    ] {
        let mut seen = Seen::default();
        for name in ["no-fault", "no-fault-crowded", "t2-two-without-memory"] {
            let mut base = named(name, version);
            base.faults.clear();
            // Three more commands: a run, a restore of the device, and a run.
            let after = base.workload.last().unwrap().at;
            let everywhere = Command::Run {
                devices: (0..base.devices as u32).map(Device).collect(),
            };
            for device in (0..base.devices as u32).map(Device) {
                let mut base = base.clone();
                for (later, line) in [
                    (200, everywhere.clone()),
                    (400, Command::Restore { device }),
                    (600, everywhere.clone()),
                ] {
                    let at = after + later;
                    base.workload.push(Work { at, line });
                }
                let faults = Kind::ALL.into_iter().flat_map(|call| {
                    let troubles = Trouble::ALL.into_iter();
                    let troubles =
                        troubles.filter(move |t| call != Kind::Work || *t != Trouble::Timeout);
                    troubles.map(move |t| device_fault(1, device, call, t, 0))
                });
                let hangs = [Some(1), Some(2), Some(3), Some(5), None].map(|waits| Fault {
                    what: What::Hang { device, waits },
                    ..device_fault(1, device, Kind::Work, Trouble::DeviceError, 0)
                });
                for fault in faults.chain(hangs) {
                    for times in [Some(1), Some(2), None] {
                        for number in 0.. {
                            let mut scenario = base.clone();
                            scenario.faults.push(Fault {
                                number,
                                times,
                                ..fault
                            });
                            if !seen.add(&scenario) {
                                break;
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(seen.checks(), checks, "{version:?} {seen:?}");
        assert!(seen.struck > 3000, "{seen:?}");
        if version.repaired() {
            assert_eq!(seen.of_old_work, seen.by_check["k4"]);
        }
    }
}

/// A kill before every step and a full disk at every file, alone and in a folder that holds an older result.
#[test]
fn a_kill_and_a_full_disk_at_every_step_of_a_task() {
    for version in Version::ALL {
        let mut seen = BTreeMap::new();
        let kills = Step::of(version)
            .into_iter()
            .map(|before| (What::Kill { before }, before.word()));
        let full = [File::Result, File::Report].map(|file| (What::Full { file }, file.word()));
        for (what, word) in kills.chain(full) {
            for number in [0, 1] {
                let mut scenario = named("no-fault-task", version);
                scenario.faults = vec![Fault {
                    at: 1,
                    what,
                    number,
                    times: Some(1),
                }];
                let run = run(&scenario).unwrap();
                assert_eq!(measured(&run, "faults_that_struck"), 1);
                if !failed(&run).is_empty() {
                    seen.insert((number, word), failed(&run));
                }
            }
        }
        let bad: Vec<(i64, &str)> = seen.keys().copied().collect();
        // At `0a79ab6` an older `ok` stays until the new file has its name, whatever ends the task before.
        let expected = match version {
            // With no room for the report, the task fails after its result is there.
            Version::Found => vec![
                (0, "report"),
                (1, "rename-result"),
                (1, "report"),
                (1, "result"),
                (1, "run"),
                (1, "write-result"),
            ],
            Version::Repaired => vec![],
        };
        assert_eq!(bad, expected);
        assert!(seen.values().all(|v| v == "k8"));
    }
}

/// What the reviewer's damaged copies of the model did differently and no test noticed.
#[test]
fn tasks_that_a_reviewer_asked_for() {
    let hang = What::Hang {
        device: Device(0),
        waits: None,
    };
    let fault = |what| Fault {
        what,
        ..device_fault(1, Device(0), Kind::Submit, Trouble::DeviceError, 0)
    };
    let submit = device_fault(1, Device(0), Kind::Submit, Trouble::DeviceError, 0).what;
    let full = What::Full { file: File::Report };
    let one = vec![Device(0)];
    let all = vec![Device(0), Device(1)];
    let done = |name: &str, devices: Vec<Device>, tasks: i64, faults: Vec<Fault>| {
        let mut scenario = named(name, Version::Repaired);
        let task = |i: i64| Work {
            at: 1 + 100 * i,
            line: Command::Task {
                devices: devices.clone(),
                ready: true,
            },
        };
        scenario.workload = (0..tasks).map(task).collect();
        scenario.faults = faults;
        let run = run(&scenario).unwrap();
        assert_eq!(failed(&run), "", "{name}");
        // Only the first task has a fault, so only one plans again.
        assert!(measured(&run, "plans_after_a_fault") <= 1);
        outcome(run.network.trace(), tasks as usize)
    };
    let calm = "no-fault-task";
    // The task may use one device, and that one fails.
    let faults = vec![fault(submit)];
    assert_eq!(
        done(calm, one, 1, faults),
        "1:1 result.json:1:failed report.txt"
    );
    // There is no room for the report, and its temporary file goes too.
    assert_eq!(done(calm, all.clone(), 1, vec![fault(full)]), "1:1");
    // A process that ends takes its work on the device with it: the next one does not wait for it.
    assert_eq!(
        done(calm, all, 2, vec![fault(hang)]),
        "1:0 2:0 result.json:2:ok report.txt"
    );
    // The second of two outputs is infinite.
    let mut scenario = named("t4-infinite-output", Version::Repaired);
    scenario.graph.operations[0].infinite = false;
    scenario.graph.operations.last_mut().unwrap().infinite = true;
    let first = scenario.graph.operations[0].makes;
    let last = scenario.graph.operations.last().unwrap().makes;
    assert_ne!(first, last);
    scenario.graph.returns = vec![first, last];
    let run = run(&scenario).unwrap();
    let got = outcome(run.network.trace(), 1);
    assert_eq!(
        (got.as_str(), failed(&run).as_str()),
        ("1:1 result.json:1:failed report.txt", "")
    );
}

/// Twenty operations that each use the one before three times: the checks look at each tensor once.
#[test]
fn a_long_chain_is_checked_at_once() {
    let mut scenario = named("no-fault", Version::Repaired);
    let operation = |i: usize| super::graph::Operation {
        makes: i + 1,
        from: vec![i; 3],
        on: vec![Device(0), Device(1)],
        infinite: false,
    };
    scenario.graph = super::graph::Graph {
        tensors: (0..21).map(|i| format!("t{i}")).collect(),
        inputs: 1,
        operations: (0..20).map(operation).collect(),
        returns: vec![20],
    };
    assert_eq!(failed(&run(&scenario).unwrap()), "");
}

/// A horizon that is too short leaves commands that are not over, and the numbers say so.
#[test]
fn a_run_that_the_horizon_cuts() {
    for (name, commands) in [("no-fault", 4), ("no-fault-task", 2), ("killed-task", 2)] {
        let mut scenario = named(name, Version::Repaired);
        assert_eq!(measured(&run(&scenario).unwrap(), "commands_not_over"), 0);
        scenario.horizon = 8;
        assert_eq!(
            measured(&run(&scenario).unwrap(), "commands_not_over"),
            commands
        );
    }
}

/// A random graph on two or three devices, and up to six commands with up to four faults.
fn random(version: Version, seed: i64) -> ExecScenario {
    let mut stream = SplitMix64::stream(seed, &[108]);
    let mut below = |bound: i64| stream.next_bounded(bound).unwrap();
    let devices = 2 + below(2);
    let mut names = vec!["a".to_string(), "b".to_string()];
    let mut operations = Vec::new();
    for i in 0..1 + below(8) {
        let latest = names.len() as i64;
        let from: Vec<Json> = (0..1 + below(3))
            .map(|_| Json::str(&names[(latest - 1 - below(latest.min(5))) as usize]))
            .collect();
        let makes = format!("t{i}");
        let on = Json::str(format!("d{}", below(devices)));
        operations.push(Json::object([
            ("makes", Json::str(&makes)),
            ("from", Json::Array(from)),
            ("on", Json::Array(vec![on])),
        ]));
        names.push(makes);
    }
    let last = Json::str(names.last().unwrap());
    let cluster = Json::object([
        ("devices", Json::int(devices)),
        ("recoveries", Json::int(below(4))),
        ("operations", Json::Array(operations)),
        ("outputs", Json::Array(vec![last])),
    ]);
    let all = Json::object::<0>([]);
    let work = Json::object([
        ("at", Json::int(1)),
        ("node", Json::str("n1")),
        ("run", all),
    ]);
    let json = Json::object([
        ("schema", Json::str("chronos-scenario/1")),
        ("name", Json::str("random")),
        ("model", Json::str(version.model())),
        ("scenario", Json::str("random")),
        ("seed", Json::int(seed)),
        (
            "conditions",
            Json::object([("jitter", Json::int(below(6))), ("loss", Json::int(0))]),
        ),
        ("cluster", cluster),
        ("horizon", Json::int(100_000)),
        ("workload", Json::Array(vec![work])),
        ("faults", Json::Array(vec![])),
    ]);
    let mut scenario = ExecScenario::from_json(&json).unwrap();
    for i in 1..1 + below(6) {
        let line = match below(3) {
            0 => Command::Restore {
                device: Device(below(devices) as u32),
            },
            _ => {
                let without = below(devices + 2);
                let devices = (0..devices).filter(|d| *d != without);
                Command::Run {
                    devices: devices.map(|d| Device(d as u32)).collect(),
                }
            }
        };
        let at = 1 + 1000 * i;
        scenario.workload.push(Work { at, line });
    }
    for _ in 0..below(5) {
        let device = Device(below(devices) as u32);
        let at = 1 + 1000 * below(scenario.workload.len() as i64);
        let call = Kind::ALL[below(7) as usize];
        let trouble = Trouble::ALL[below(3) as usize];
        let mut fault = device_fault(at, device, call, trouble, below(8));
        if below(5) == 0 || (call == Kind::Work && trouble == Trouble::Timeout) {
            let waits = (below(3) > 0).then(|| 1 + below(4));
            fault.what = What::Hang { device, waits };
        }
        fault.times = (below(4) > 0).then(|| 1 + below(2));
        scenario.faults.push(fault);
    }
    scenario
}

#[test]
fn random_runs_break_only_what_is_known() {
    // `k4` at the repaired commit is what `old-work-still-out` shows.
    for (version, checks) in [
        // `k7`: T3 passes over every error of `free`, also too little memory, and the device is used again.
        (Version::Found, vec!["k2", "k4", "k5", "k6", "k7", "k9"]),
        (Version::Repaired, vec!["k4"]),
    ] {
        let mut seen = Seen::default();
        for seed in 0..6000 {
            let scenario = random(version, seed);
            let run = run(&scenario).unwrap();
            // Each step has a tick of its own, and every command is over before the next. A wait is over in the tick in
            // which the calculation is.
            let (mut last, mut step) = (0, 0);
            for (time, note) in notes(&run) {
                assert!(time >= last, "seed {seed}: {note}");
                last = time;
                if matches!(note, Note::Called { .. }) {
                    assert!(time > step, "seed {seed}: {note}");
                    step = time;
                }
            }
            seen.add(&scenario);
        }
        assert_eq!(seen.checks(), checks, "{seen:?}");
        if version.repaired() {
            assert_eq!(seen.of_old_work, seen.by_check["k4"]);
        }
        assert!(seen.struck > 2000, "{seen:?}");
    }
}

/// Whether memory was freed on a device that has given-up work of an earlier command outstanding.
fn old_work(run: &ExecRun) -> bool {
    let mut old: BTreeSet<Device> = BTreeSet::new();
    let mut given_up: BTreeMap<_, Device> = BTreeMap::new();
    let mut freed = false;
    for (_, note) in notes(run) {
        match note {
            Note::Started { .. } => old = given_up.values().copied().collect(),
            Note::Called {
                device,
                call,
                answer,
            } => match call {
                Call::Abandon { ticket } => {
                    given_up.insert(*ticket, *device);
                }
                Call::Wait { ticket } if !matches!(answer, Answer::Refused(_)) => {
                    given_up.remove(ticket);
                }
                Call::Free { .. } => freed |= old.contains(device),
                _ => {}
            },
            _ => {}
        }
    }
    freed
}

#[test]
fn a_run_repeats_and_a_scenario_reads_back() {
    for version in Version::ALL {
        for seed in 0..200 {
            let scenario = random(version, seed);
            let again = ExecScenario::from_json(&scenario.resolved()).unwrap();
            assert_eq!(again, scenario);
            let sha = |s: &ExecScenario| run(s).unwrap().trace_sha256;
            assert_eq!(sha(&scenario), sha(&again));
        }
    }
    for (name, text) in FILES {
        let scenario = read(text);
        assert_eq!(scenario.name, name);
        assert_eq!(
            ExecScenario::from_json(&scenario.resolved()).unwrap(),
            scenario
        );
    }
}

/// The seed decides how long a calculation takes and the order in which memory is freed, and nothing that a command
/// answers.
#[test]
fn the_seed_changes_the_order_and_not_the_answers() {
    let scenario = named("no-fault-crowded", Version::Repaired);
    let runs = (0..20).map(|seed| {
        let scenario = ExecScenario {
            seed,
            ..scenario.clone()
        };
        run(&scenario).unwrap()
    });
    let (mut traces, mut calls) = (BTreeSet::new(), BTreeSet::new());
    for run in runs {
        calls.insert(as_compared(&run));
        traces.insert(run.trace_sha256);
    }
    assert_eq!((traces.len(), calls.len()), (20, 1));
}

#[test]
fn what_a_file_may_not_say() {
    let good = FILES[0].1;
    for (from, to, message) in [
        (
            "constellation-exec-0a79ab6",
            "constellation-exec-000",
            "Expected one of the models",
        ),
        ("\"loss\": 0", "\"loss\": 1", "loss must be 0"),
        ("\"devices\": 2", "\"devices\": 1", "devices"),
        ("\"devices\": 2", "\"devices\": 4", "devices"),
        ("\"node\": \"n1\"", "\"node\": \"n2\"", "the host is n1"),
        (
            "\"device\": \"d0\"",
            "\"device\": \"d9\"",
            "Unknown device d9",
        ),
        (
            "\"call\": \"submit\"",
            "\"call\": \"think\"",
            "Unknown call think",
        ),
        ("\"device-error\"", "\"sad\"", "Unknown fault sad"),
        ("\"run\": {}", "\"walk\": {}", "walk"),
        (
            "\"run\": {}",
            "\"run\": {\"devices\": [\"d0\", \"d0\"]}",
            "names d0 twice",
        ),
        (
            "\"run\": {}",
            "\"run\": {\"devices\": []}",
            "at least one device",
        ),
    ] {
        assert!(good.contains(from), "{from}");
        let bad = good.replacen(from, to, 1);
        let error = Json::parse(&bad)
            .and_then(|json| ExecScenario::from_json(&json))
            .unwrap_err()
            .to_string();
        assert!(error.contains(message), "{from} -> {to}: {error}");
    }
    let refused = |bad: String| {
        let error = ExecScenario::from_json(&Json::parse(&bad).unwrap()).unwrap_err();
        error.to_string()
    };
    let nine = format!("\"from\": [{}]", ["\"a\""; 9].join(", "));
    let from = good.find("\"from\"").unwrap();
    let end = from + good[from..].find(']').unwrap();
    let many = format!("{}{nine}{}", &good[..from], &good[end + 1..]);
    assert!(refused(many).contains("made from 1 to 8 tensors"));
    let work = good.find("\"workload\": [").unwrap() + 12;
    let end = work + good[work..].find("],").unwrap();
    let empty = format!("{}[]{}", &good[..work], &good[end + 1..]);
    assert!(refused(empty).contains("at least one command"));
    let faults = good.find("\"faults\": [").unwrap() + 11;
    let late = r#"{"at": 1999, "kind": "device-error", "device": "d0", "call": "free"}"#;
    let bad = format!("{}{late}, {}", &good[..faults], &good[faults..]);
    assert!(refused(bad).contains("after the last command"));
    for fault in [
        r#"{"at": 1, "kind": "full", "file": "report"}"#,
        r#"{"at": 1, "kind": "kill", "before": "run"}"#,
    ] {
        let bad = format!("{}{fault}, {}", &good[..faults], &good[faults..]);
        assert!(refused(bad).contains("strike a task"), "{fault}");
    }
    let hang = good
        .replace("\"device-error\"", "\"timeout\"")
        .replace("\"call\": \"submit\"", "\"call\": \"work\"");
    let error = ExecScenario::from_json(&Json::parse(&hang).unwrap()).unwrap_err();
    assert!(error.to_string().contains("is a hang"));
}

/// The repaired documents: planning again because a device failed before the run began "does not count as a recovery".
#[test]
fn a_fault_before_the_start_is_no_recovery() {
    let (d0, d1) = (Device(0), Device(1));
    let mut scenario = named("no-fault-crowded", Version::Repaired);
    scenario.recoveries = 1;
    let all = scenario.workload[0].line.clone();
    let lines = [all.clone(), Command::Restore { device: d0 }, all];
    let work = |(i, line)| Work {
        at: 1 + 200 * i as i64,
        line,
    };
    scenario.workload = lines.into_iter().enumerate().map(work).collect();
    // `d0` hangs, is restored, and fails when the next run asks for its old work. Then `d1` fails in that run.
    let hang = What::Hang {
        device: d0,
        waits: None,
    };
    scenario.faults = vec![
        Fault {
            what: hang,
            ..device_fault(1, d0, Kind::Work, Trouble::DeviceError, 0)
        },
        device_fault(401, d0, Kind::Wait, Trouble::DeviceError, 0),
        device_fault(401, d1, Kind::Submit, Trouble::DeviceError, 0),
    ];
    let done = run(&scenario).unwrap();
    let outcome = outcome(done.network.trace(), 3);
    let third = outcome.split(' ').nth(2).unwrap();
    assert_eq!(
        third,
        "3:ok/d0:device-error:quarantined:none+d1:device-error:quarantined:c&d&e&f&g&h&i/d0+d1"
    );
    assert_eq!(failed(&done), "");
    // The next fault is one recovery too many.
    let what = device_fault(401, d1, Kind::Submit, Trouble::DeviceError, 0);
    scenario.recoveries = 0;
    scenario.faults[2] = what;
    let done = run(&scenario).unwrap();
    let outcome = super::outcome::outcome(done.network.trace(), 3);
    assert!(outcome.contains("3:failed:too-many-recoveries:device-error"));
}

/// The devices are not kind to a host that does not wait, which is why `k1` means something.
#[test]
fn a_host_that_does_not_wait_reads_something_else() {
    let d0 = Device(0);
    let given = Value::given("a");
    let made = Value::made("c", std::slice::from_ref(&given), true);
    let mut early = 0;
    for seed in 0..50 {
        for fails in [false, true] {
            let faults = [device_fault(1, d0, Kind::Work, Trouble::DeviceError, 0)];
            let mut machine = Machine::new(seed, 5, &faults[..usize::from(fails)]);
            machine.begin(1).unwrap();
            let input = machine.reserve(d0).unwrap().unwrap();
            let output = machine.reserve(d0).unwrap().unwrap();
            assert_eq!(machine.copy_in(d0, input, "a", &given).unwrap(), None);
            let sent = machine.submit(d0, "c", true, vec![input], output);
            let ticket = sent.unwrap().unwrap();
            let read = |machine: &mut Machine| machine.copy_out(d0, output, "c").unwrap();
            early += usize::from(read(&mut machine) != Ok(made.clone()));
            let answer = machine.wait(d0, ticket).unwrap();
            assert_eq!(answer == Answer::Ok, !fails);
            assert_eq!(read(&mut machine) == Ok(made.clone()), !fails);
        }
    }
    // Fifty that fail, and most of the others.
    assert!(early > 80, "{early}");
}
