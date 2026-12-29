//! ADR-0073 N3: the scenarios of the NeuralSurgeon campaign, and the rule that chose them. They were committed with their
//! predictions before any of them ran on the real program, so neither may change afterwards.

use chronos::differential::Prediction;
use chronos::evidence::Json;
use chronos::exploration::{Point, Space};
use chronos::neuralsurgeon::outcome::outcome;
use chronos::neuralsurgeon::program::Strike;
use chronos::neuralsurgeon::scenario::{run, Fault, RecordRun, RunScenario};
use chronos::neuralsurgeon::{Command, Scheduler, Version};
use chronos::simulation::SplitMix64;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const SPACES: &str = "docs/06-experiments/data/exp-0103/spaces";
const SCENARIOS: &str = "rust/differential/neuralsurgeon-run";
const PINS: [&str; 2] = ["neuralsurgeon-run-6f4e202", "neuralsurgeon-run-afa2700"];
/// How many scenarios each space gives.
const GIVES: [(&str, usize); 6] = [
    ("neuralsurgeon-two-writers", 15),
    ("neuralsurgeon-full-disk", 10),
    ("neuralsurgeon-resumed-again", 10),
    ("neuralsurgeon-adapters", 9),
    ("neuralsurgeon-readers", 9),
    ("neuralsurgeon-no-faults", 6),
];
const ORDER_SEED: i64 = 20_261_228;
const ORDER_KEY: i64 = 73;
/// Every command and every pause is also moved alone by that many ticks.
const MOVED: [i64; 4] = [-2, -1, 1, 2];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The same file under another commit's model.
fn read(text: &str, model: &str) -> RunScenario {
    let mut json = Json::parse(text).unwrap();
    let Json::Object(fields) = &mut json else {
        panic!("not an object")
    };
    for (key, value) in fields {
        if key == "model" {
            *value = Json::str(model);
        }
    }
    RunScenario::from_json(&json).unwrap()
}

fn measured(run: &RecordRun, name: &str) -> i64 {
    match run.report.extra.as_ref().unwrap().measurements.get(name) {
        Some(Json::Int(i)) => *i as i64,
        other => panic!("{name}: {other:?}"),
    }
}

fn failing(run: &RecordRun) -> String {
    let failing = run.report.checks.iter().filter(|c| c.status() == "fail");
    let ids: Vec<&str> = failing.map(|c| c.id.split('-').next().unwrap()).collect();
    ids.join("+")
}

/// What makes a real run differ from its prediction: another outcome, or another check that fails. And whether each fault
/// struck.
fn told(s: &RunScenario) -> (String, String, i64) {
    let run = run(s).unwrap();
    let outcome = outcome(run.network.trace(), s.workload.len());
    (outcome, failing(&run), measured(&run, "faults_not_struck"))
}

/// The scenario with each command and each pause moved alone.
fn moved(s: &RunScenario) -> Vec<RunScenario> {
    let mut all = Vec::new();
    for by in MOVED {
        for i in 0..s.workload.len() {
            let mut other = s.clone();
            other.workload[i].at = (other.workload[i].at + by).max(1);
            all.push(other);
        }
        for i in 0..s.faults.len() {
            let mut other = s.clone();
            if let Strike::Pause { ticks, .. } = &mut other.faults[i].strike {
                *ticks += by;
                all.push(other);
            }
        }
    }
    all
}

/// How far a result stays the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Holds {
    /// If a command or a pause moves by a tick or two, and if steps take a tick more.
    Whatever,
    /// Only in the order of steps that the ticks give. The harness counts the same ticks as the model.
    InThisOrder,
}

fn full(s: &RunScenario) -> bool {
    let full = |f: &Fault| matches!(f.strike, Strike::Full { .. });
    s.faults.iter().any(full)
}

/// `None` if a fault does not strike, or if the harness cannot be trusted to give the order.
fn holds(s: &RunScenario) -> Option<Holds> {
    let first = told(s);
    if first.2 != 0 {
        return None;
    }
    let uneven = (1..=20).map(|seed| {
        let mut s = s.clone();
        (s.jitter, s.seed) = (1, seed);
        s
    });
    let mut others = moved(s).into_iter().chain(uneven);
    if others.all(|other| told(&other) == first) {
        return Some(Holds::Whatever);
    }
    // On a full disk the oldest model takes a step or two that the real program does not take (EXP-0100).
    (!full(s) || s.settings.version != Version::Found).then_some(Holds::InThisOrder)
}

/// At both commits: the weaker of the two.
fn both_hold(text: &str) -> Option<Holds> {
    let [a, b] = PINS.map(|model| holds(&read(text, model)));
    Some(a?.max(b?))
}

/// A way to say what a run is about: its commands, and what fails at each commit.
struct Candidate {
    text: String,
    commands: String,
    schedule: String,
    class: String,
}

fn candidates(space: &Space) -> Vec<Candidate> {
    let mut points = space.points();
    let mut random = SplitMix64::stream(ORDER_SEED, &[ORDER_KEY]);
    for i in (1..points.len()).rev() {
        points.swap(i, random.next_bounded(i as i64 + 1).unwrap() as usize);
    }
    let one = |point: &Point| {
        let text = space.scenario(point).ok()?;
        let class = PINS.map(|m| failing(&run(&read(&text, m)).unwrap()));
        Some(Candidate {
            commands: space.labels(point).join(" "),
            schedule: space.schedule(point).unwrap_or("none".into()),
            class: class.join(" / "),
            text,
        })
    };
    points.iter().filter_map(one).collect()
}

/// The rule: in a drawn order, the first run of each class whose result holds whatever happens, a class with fewer runs
/// first; then the first run of each other class; then more that hold whatever happens, commands not used yet first. A run
/// without its fault is left to the group without faults.
fn choose(name: &str, gives: usize) -> Vec<(Candidate, Holds)> {
    let text = std::fs::read_to_string(root().join(format!("{SPACES}/{name}.json"))).unwrap();
    let space = Space::parse(&text).unwrap();
    let mut all = candidates(&space);
    all.retain(|c| space.generate.is_none() || c.schedule != "none");
    if name == "neuralsurgeon-full-disk" {
        all.retain(|c| c.schedule.contains("full:"));
    }
    let mut sizes: BTreeMap<String, usize> = BTreeMap::new();
    for c in &all {
        *sizes.entry(c.class.clone()).or_default() += 1;
    }
    let mut classes: Vec<(usize, String)> = sizes.into_iter().map(|(c, n)| (n, c)).collect();
    classes.sort();
    let mut chosen: Vec<(Candidate, Holds)> = Vec::new();
    let mut without = Vec::new();
    for (size, class) in classes {
        let of = |wanted| {
            let fits = |c: &Candidate| c.class == class && both_hold(&c.text) == Some(wanted);
            all.iter().position(fits)
        };
        let found = of(Holds::Whatever);
        println!("{name}: {size} runs fail {class:?}, one that holds: {found:?}");
        match found {
            Some(i) if chosen.len() < gives => chosen.push((all.remove(i), Holds::Whatever)),
            Some(_) => {}
            None => without.extend(of(Holds::InThisOrder).map(|i| all[i].text.clone())),
        }
    }
    for text in without {
        if chosen.len() < gives {
            let i = all.iter().position(|c| c.text == text).unwrap();
            chosen.push((all.remove(i), Holds::InThisOrder));
        }
    }
    for fresh in [true, false] {
        let mut i = 0;
        while i < all.len() && chosen.len() < gives {
            let used = chosen.iter().any(|(c, _)| c.commands == all[i].commands);
            if used != fresh && both_hold(&all[i].text) == Some(Holds::Whatever) {
                chosen.push((all.remove(i), Holds::Whatever));
            } else {
                i += 1;
            }
        }
    }
    chosen
}

/// The trials in which a check failed on the real program at the pin before this campaign, or `new`. T1 to T19 are those
/// of the repair requests; EXP-0100 has the run of `n8-same-adapter`.
fn known(s: &RunScenario, check: &str) -> String {
    let lines = || s.workload.iter().map(|w| &w.line);
    let writes = |l: &&Command| matches!(l, Command::Train { .. } | Command::Resume { .. });
    let mut names = BTreeSet::new();
    let one_name = !lines()
        .filter(writes)
        .filter_map(Command::run)
        .all(|name| names.insert(name));
    let resumed = lines().any(|l| matches!(l, Command::Resume { .. }));
    let left = lines().any(|l| l.end().is_some());
    let analyzed = lines().any(|l| matches!(l, Command::Analyze { .. }));
    let killed = |f: &Fault| matches!(f.strike, Strike::Kill { .. });
    let killed = s.faults.iter().any(killed);
    let scheduled = s.settings.scheduler != Scheduler::None;
    let trials: Vec<(&str, bool)> = match check {
        "n1" => vec![("T4", one_name)],
        "n2" => vec![
            ("T1", resumed && scheduled),
            ("T4", one_name),
            ("T13 or T18", left && scheduled),
        ],
        "n4" => vec![("T3", full(s)), ("T4", one_name), ("T6", killed)],
        "n5" => vec![("T3", full(s)), ("T4", one_name), ("T14", analyzed)],
        "n6" => vec![("T4", one_name)],
        "n7" => vec![("T5", true)],
        "n8" => vec![("EXP-0100", true)],
        _ => vec![],
    };
    let of = trials.into_iter().filter(|t| t.1).map(|t| t.0);
    let of: Vec<&str> = of.collect();
    match of.is_empty() {
        true => "new".into(),
        false => of.join(" or "),
    }
}

/// What a scenario says of itself: that it was not tried, and which of its failures were seen before in another one.
fn description(text: &str, made: &str, holds: Holds) -> String {
    let fails = PINS.map(|model| {
        let scenario = read(text, model);
        let class = failing(&run(&scenario).unwrap());
        let checks = class.split('+').filter(|c| !c.is_empty());
        let checks: Vec<String> = checks
            .map(|c| format!("{c} ({})", known(&scenario, c)))
            .collect();
        let pin = model.rsplit('-').next().unwrap();
        match checks.is_empty() {
            true => format!("none at {pin}"),
            false => format!("{} at {pin}", checks.join(", ")),
        }
    });
    let order = match holds {
        Holds::Whatever => "",
        Holds::InThisOrder => " The result depends on the exact order of the steps.",
    };
    format!(
        "Not tried. {made} Checks predicted to fail, and the trials that showed such a failure before, or new: {}.{order}",
        fails.join("; ")
    )
}

/// The file of a scenario, one command or fault in each line.
fn file(text: &str, name: &str, made: &str, holds: Holds) -> String {
    let json = Json::parse(text).unwrap();
    let list = |key: &str| {
        let items = json.get(key).and_then(Json::as_array).unwrap_or_default();
        let lines: Vec<String> = items
            .iter()
            .map(|i| format!("    {}", i.compact()))
            .collect();
        match lines.is_empty() {
            true => "[]".to_string(),
            false => format!("[\n{}\n  ]", lines.join(",\n")),
        }
    };
    format!(
        "{{\n  \"schema\": \"chronos-scenario/1\",\n  \"name\": \"{name}\",\n  \"model\": \"{}\",\n  \"scenario\": \"{name}\",\n  \"seed\": 1,\n  \"conditions\": {{\"jitter\": 0, \"loss\": 0}},\n  \"cluster\": {},\n  \"horizon\": {},\n  \"workload\": {},\n  \"faults\": {},\n  \"description\": {}\n}}\n",
        PINS[1],
        json.get("cluster").unwrap().compact(),
        json.get("horizon").unwrap().compact(),
        list("workload"),
        list("faults"),
        Json::str(description(text, made, holds)).compact(),
    )
}

/// Every scenario of the campaign, by name.
fn scenarios() -> BTreeMap<String, String> {
    let chosen: Vec<(&str, Vec<(Candidate, Holds)>)> = std::thread::scope(|scope| {
        let threads = GIVES.map(|(name, gives)| scope.spawn(move || (name, choose(name, gives))));
        threads.map(|t| t.join().unwrap()).into()
    });
    let mut all = BTreeMap::new();
    for (space, chosen) in chosen {
        for (c, holds) in chosen {
            let group = space.trim_start_matches("neuralsurgeon-");
            let mut words = c
                .commands
                .split(' ')
                .map(|w| w.split('=').next_back().unwrap());
            let mut name = format!("{group}-{}", words.next().unwrap());
            if words.next() == Some("cosine") {
                name.push_str("-cosine");
            }
            if all.contains_key(&name) {
                let free = |n: &i32| !all.contains_key(&format!("{name}-{n}"));
                name = format!("{name}-{}", (2..).find(free).unwrap());
            }
            let made = format!(
                "Generated from the space {space}: {}, events {}.",
                c.commands, c.schedule
            );
            all.insert(name.clone(), file(&c.text, &name, &made, holds));
        }
    }
    all
}

/// Wrote the committed files, once. It never replaces one.
#[test]
#[ignore = "writes the scenario files"]
fn write_the_scenarios() {
    std::fs::create_dir_all(root().join(SCENARIOS)).unwrap();
    for (name, text) in scenarios() {
        let path = root().join(format!("{SCENARIOS}/{name}.json"));
        assert!(!path.exists(), "{name} is there already");
        std::fs::write(path, text).unwrap();
    }
}

#[test]
fn the_scenarios_are_what_the_rule_gives() {
    let given = scenarios();
    let files = std::fs::read_dir(root().join(SCENARIOS)).unwrap();
    let files: BTreeSet<String> = files
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    let names: BTreeSet<String> = given.keys().map(|n| format!("{n}.json")).collect();
    assert_eq!(files, names);
    for (name, text) in given {
        let committed =
            std::fs::read_to_string(root().join(format!("{SCENARIOS}/{name}.json"))).unwrap();
        assert!(committed == text, "{name} is not what the rule gives");
    }
}

const PREDICTIONS: &str = "docs/06-experiments/data/exp-0103/predictions";

fn pin(model: &str) -> &str {
    model.rsplit('-').next().unwrap()
}

fn committed(model: &str) -> Vec<(String, String)> {
    let folder = root().join(format!("{PREDICTIONS}/{}", pin(model)));
    let files = std::fs::read_dir(&folder).unwrap();
    let names = files.map(|e| e.unwrap().file_name().into_string().unwrap());
    let end = "-prediction.json";
    let names = names.filter_map(|n| n.strip_suffix(end).map(String::from));
    let read = |n: String| {
        let text = std::fs::read_to_string(folder.join(format!("{n}{end}"))).unwrap();
        (n, text)
    };
    let mut all: Vec<(String, String)> = names.map(read).collect();
    all.sort();
    all
}

fn chronos(args: &[&str]) -> std::process::Output {
    let mut program = std::process::Command::new(env!("CARGO_BIN_EXE_chronos"));
    program.args(args).current_dir(root()).output().unwrap()
}

/// They are committed before any run of these scenarios on the real program, so a change here would move a prediction
/// after the fact: a new model name is needed instead.
#[test]
fn the_118_committed_predictions() {
    std::thread::scope(|scope| {
        for model in PINS {
            scope.spawn(move || {
                let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(model);
                std::fs::create_dir_all(&out).unwrap();
                let all = committed(model);
                assert_eq!(all.len(), 59, "{model}");
                for (name, committed) in all {
                    let scenario = format!("{SCENARIOS}/{name}.json");
                    let run = chronos(&[
                        "predict",
                        &scenario,
                        out.to_str().unwrap(),
                        "runs=10",
                        &format!("model={model}"),
                    ]);
                    assert!(run.status.success(), "{name}: {run:?}");
                    let now = out.join(format!("{name}-prediction.json"));
                    let now = std::fs::read_to_string(now).unwrap();
                    assert!(committed == now, "{model} {name} is not what was committed");
                }
            });
        }
    });
}

/// One result each, and every fault strikes. The description says which checks fail and where.
#[test]
fn a_prediction_has_one_result_and_its_scenario_says_what_was_known() {
    let mut new = Vec::new();
    for model in PINS {
        let pin = pin(model);
        for (name, text) in committed(model) {
            let p = Prediction::parse(&text).unwrap();
            assert_eq!(p.outcomes.len(), 1, "{model} {name}");
            let missed = p.measurements.iter().find(|m| m.0 == "faults_not_struck");
            assert_eq!(missed.map(|m| (m.1, m.2)), Some((0, 0)), "{model} {name}");
            let scenario = root().join(format!("{SCENARIOS}/{name}.json"));
            let scenario = std::fs::read_to_string(scenario).unwrap();
            let mut fails = Vec::new();
            for property in &p.properties {
                assert_ne!(property.predicted(), "varies", "{model} {name}");
                if property.predicted() == "fails" {
                    let id = property.id.split('-').next().unwrap();
                    let trial = known(&read(&scenario, model), id);
                    if trial == "new" {
                        new.push(format!("{name} {pin} {id}"));
                    }
                    fails.push(format!("{id} ({trial})"));
                }
            }
            assert!(fails.is_empty() || model == PINS[0], "{model} {name}");
            if fails.is_empty() {
                fails.push("none".into());
            }
            assert!(
                scenario.contains("\"description\": \"Not tried. "),
                "{name}"
            );
            let said = format!("{} at {pin}", fails.join(", "));
            assert!(scenario.contains(&said), "{name} does not say {said}");
        }
    }
    // Written by hand from the records of the trials, so that `known` does not only agree with itself.
    let by_hand = [
        "readers-analyzed-then-resumed 6f4e202 n1",
        "readers-analyzed-then-resumed-2 6f4e202 n1",
    ];
    assert_eq!(new, by_hand);
}

/// Each campaign file is read, with every scenario and prediction it names, and has no run yet to compare.
#[test]
fn the_two_campaigns_are_whole() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("neuralsurgeon-campaigns");
    let nothing = out.join("nothing");
    std::fs::create_dir_all(nothing.join("linux/observations")).unwrap();
    for model in PINS {
        let file = format!("rust/campaigns/{model}.json");
        let folder = out.join(model);
        let run = chronos(&[
            "campaign",
            &file,
            nothing.to_str().unwrap(),
            folder.to_str().unwrap(),
        ]);
        let said = String::from_utf8(run.stdout).unwrap();
        let wanted = "incomplete: 0 of 590 runs compared, 590 gaps, 0 discrepancies";
        assert!(said.contains(wanted), "{model}: {said} {:?}", run.stderr);
        let text = std::fs::read_to_string(root().join(file)).unwrap();
        for (name, _) in committed(model) {
            assert!(
                text.contains(&format!("\"name\": \"{name}\"")),
                "{model} {name}"
            );
        }
    }
}
