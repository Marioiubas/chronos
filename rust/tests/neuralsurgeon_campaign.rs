//! ADR-0073 N3: the scenarios of the NeuralSurgeon campaign, and the rule that chose them. They were committed with their
//! predictions before any of them ran on the real program, so neither may change afterwards.

use chronos::differential::Prediction;
use chronos::evidence::Json;
use chronos::exploration::{set_path, Point, Space};
use chronos::network::TraceEvent;
use chronos::neuralsurgeon::outcome::outcome;
use chronos::neuralsurgeon::program::Strike;
use chronos::neuralsurgeon::scenario::{run, Fault, RecordRun, RunScenario};
use chronos::neuralsurgeon::{Cause, Command, Content, Note, Scheduler, Step, Version};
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

fn notes(run: &RecordRun) -> impl Iterator<Item = &Note> {
    run.network.trace().iter().filter_map(|event| match event {
        TraceEvent::Observed(_, _, note) => Some(note),
        _ => None,
    })
}

/// The published model of `6f4e202` is wrong in these three places, which a review of the first predictions found. A scenario
/// that comes to one of them is not taken:
/// - a training that starts on a full disk dies of its first heartbeat, and the model has no heartbeat;
/// - after a late error the run ends the step that was cut short, and may save a snapshot of it;
/// - two programs that write into one open file leave a mixture, and the model keeps what was written last.
fn the_oldest_model_knows(s: &RunScenario, run: &RecordRun) -> bool {
    let late = |line: &Command| line.end().is_some_and(|e| e.by == Cause::LateError);
    let (mut full, mut starting) = (false, BTreeSet::new());
    let mut written: BTreeMap<&str, (u64, &Content)> = BTreeMap::new();
    for note in notes(run) {
        match note {
            Note::DiskFull { full: now } => full = *now,
            Note::Started { command, line } if trains(line) => {
                starting.insert(*command);
            }
            Note::Stepped { command, .. }
            | Note::Killed { command, .. }
            | Note::Exited { command, .. } => {
                starting.remove(command);
            }
            Note::Opened { path, .. } => {
                written.remove(path.as_str());
            }
            Note::Wrote {
                command,
                path,
                content,
                ok: true,
            } => {
                let before = written.insert(path, (*command, content));
                // Each meta.json has a time in it, so two of them may differ in length.
                let same = |c: &Content| c == content && !path.contains("/meta.json");
                if before.is_some_and(|(other, c)| other != *command && !same(c)) {
                    return false;
                }
            }
            _ => {}
        }
        if full && !starting.is_empty() {
            return false;
        }
    }
    !s.workload.iter().any(|w| late(&w.line))
}

fn trains(line: &Command) -> bool {
    matches!(line, Command::Train { .. } | Command::Resume { .. })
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

/// `None` if a fault does not strike, if no check is asked, or if the harness cannot be trusted to give the order.
fn holds(s: &RunScenario) -> Option<Holds> {
    let checks = &run(s).unwrap().report.checks;
    if !checks
        .iter()
        .any(|c| ["pass", "fail"].contains(&c.status()))
    {
        return None;
    }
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
    let oldest = read(text, PINS[0]);
    if !the_oldest_model_knows(&oldest, &run(&oldest).unwrap()) {
        return None;
    }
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

/// A fault for every step that the newest commit has, which the oldest mostly has not. So these are for that commit alone.
struct Aimed {
    name: String,
    text: String,
    fault: String,
    commands: String,
    holds: Holds,
}

/// Steps whose number is another place in the source, and how many places each has.
const PLACES: [(Step, i64); 7] = [
    (Step::RemoveFindings, 3),
    (Step::ReadStatus, 5),
    (Step::Analyze, 3),
    (Step::ReadCache, 2),
    (Step::ReadRecord, 2),
    (Step::Lock, 2),
    (Step::Unlock, 2),
];

/// The faults to place: a kill before every step; no room from every step that needs some; and a pause before every step
/// that the oldest commit does not have, because the repairs order these against another program.
fn faults_to_place() -> Vec<(&'static str, Step)> {
    let steps = Step::of(Version::Kept);
    let old = Step::of(Version::Found);
    let needs_room = |s: &Step| {
        let others = [Step::AppendEvent, Step::Heartbeat, Step::FillCopy];
        matches!(s, Step::Write(_)) || others.contains(s)
    };
    let kills = steps.iter().map(|s| ("kill", *s));
    let full = steps.iter().filter(|s| needs_room(s)).map(|s| ("full", *s));
    let pauses = steps.iter().filter(|s| !old.contains(s));
    kills
        .chain(full)
        .chain(pauses.map(|s| ("pause", *s)))
        .collect()
}

/// What comes before, for a place to which no single fault leads: an analysis looks again only at a run that seems dead.
/// So the run is killed right before it ends, or stands still there for so many ticks.
fn first_faults() -> Vec<String> {
    let place = r#""node":"n1","before":"open-final-meta","number":8"#;
    let kill = format!(r#"{{"at":1,"kind":"kill",{place}}}"#);
    let pause = |ticks: i64| format!(r#"{{"at":1,"kind":"pause",{place},"ticks":{ticks}}}"#);
    std::iter::once(kill)
        .chain((20..=60).step_by(4).map(pause))
        .collect()
}

/// How many programs were at work when the last fault struck, or `None` if none did.
fn at_work(run: &RecordRun) -> Option<usize> {
    let (mut at_work, mut last) = (BTreeSet::new(), None);
    for note in notes(run) {
        match note {
            Note::Killed { .. } | Note::Paused { .. } | Note::DiskFull { full: true } => {
                last = Some(at_work.len())
            }
            Note::Started { command, .. } => {
                at_work.insert(*command);
            }
            Note::Exited { command, .. } => {
                at_work.remove(command);
            }
            _ => {}
        }
    }
    last
}

/// The directory or the registry's name that a note is about, and whose note it is.
fn about(note: &Note) -> Option<(u64, String)> {
    let (command, place) = match note {
        Note::NamePicked { command, dir }
        | Note::DirReady { command, dir, .. }
        | Note::Analyzed { command, dir, .. }
        | Note::StatusRead { command, dir, .. } => (command, dir.as_str()),
        Note::Opened { command, path }
        | Note::Wrote { command, path, .. }
        | Note::Removed { command, path, .. } => (command, path.strip_prefix("runs/")?),
        _ => return None,
    };
    Some((*command, place.split('/').next().unwrap().into()))
}

/// Whether another program worked on the same run while the last pause went on. In the registry: whether it registered
/// under the same name, or found the lock taken.
fn met(run: &RecordRun) -> bool {
    let events = run.network.trace().iter().filter_map(|event| match event {
        TraceEvent::Observed(time, _, note) => Some((time.ticks(), note)),
        _ => None,
    });
    let events: Vec<_> = events.collect();
    let mut pauses = events.iter().filter_map(|(time, note)| match note {
        Note::Paused {
            command,
            before,
            ticks,
            ..
        } => Some((*command, *before, *time, time + *ticks as u64)),
        _ => None,
    });
    let Some((mine, step, from, to)) = pauses.next_back() else {
        return false;
    };
    let places = events.iter().filter_map(|(_, note)| about(note));
    let mut places: BTreeSet<String> = places.filter(|p| p.0 == mine).map(|p| p.1).collect();
    // Two runs of one name compete for it, and one of them gets another.
    let claimed = notes(run).find_map(|note| match note {
        Note::Started {
            command,
            line: Command::Train { run, .. } | Command::Resume { run, .. },
        } if *command == mine => Some(run.clone()),
        _ => None,
    });
    places.extend(claimed.filter(|_| step == Step::ClaimDir));
    let name = |command: u64| {
        notes(run).find_map(|note| match note {
            Note::Started {
                command: c,
                line: Command::Register { name, .. },
            } if *c == command => Some(name.clone()),
            _ => None,
        })
    };
    let during = events
        .iter()
        .filter(|(time, _)| (from + 1..=to).contains(time));
    during.into_iter().any(|(_, note)| match note {
        Note::LockTried { command, taken } if *command != mine => {
            !taken || name(*command) == name(mine)
        }
        _ => about(note).is_some_and(|(c, place)| c != mine && places.contains(&place)),
    })
}

/// The rule: for each fault and step the first, in a drawn order of commands, terminals, numbers and times, in which it
/// strikes. A pause during which another program works on the same run comes before all others. Then one while two programs
/// are at work comes before one that is alone, and then one whose result holds whatever happens. A step that has places gets one for each of them, and those that no fault alone leads to get one after another
/// fault.
fn aimed() -> Vec<Aimed> {
    let mut commands: Vec<(String, String)> = Vec::new();
    for (name, _) in GIVES {
        let text = std::fs::read_to_string(root().join(format!("{SPACES}/{name}.json"))).unwrap();
        let space = Space::parse(&text).unwrap();
        for point in space.points() {
            // A sample of the schedules may not have the one without faults, so the faults are taken away.
            let labels = format!("{name} {}", space.labels(&point).join(" "));
            if !commands.iter().any(|(there, _)| *there == labels) {
                let mut json = Json::parse(&space.scenario(&point).unwrap()).unwrap();
                set_path(&mut json, &["faults".to_string()], Json::Array(vec![])).unwrap();
                commands.push((labels, json.compact()));
            }
        }
    }
    let earlier = first_faults();
    let one = |(i, (kind, step)): (usize, &(&'static str, Step))| {
        let has = PLACES.iter().find(|(s, _)| s == step).map(|p| p.1);
        let mut places = Vec::new();
        for (labels, text) in &commands {
            for node in ["n1", "n2", "n3"] {
                for number in 0..=8 {
                    for at in [1, 101, 201] {
                        places.push((labels, text, node, number, at));
                    }
                }
            }
        }
        let mut random = SplitMix64::stream(ORDER_SEED, &[ORDER_KEY, 1 + i as i64]);
        for i in (1..places.len()).rev() {
            places.swap(i, random.next_bounded(i as i64 + 1).unwrap() as usize);
        }
        type Placed<'a> = (&'a String, &'a String, &'a str, i64, i64);
        type Best = ((bool, bool, Holds), Aimed);
        let mut best: BTreeMap<i64, Best> = BTreeMap::new();
        let place = |best: &mut BTreeMap<i64, Best>, place: &Placed, earlier: Option<&String>| {
            let (labels, text, node, number, at) = *place;
            let key = has.map_or(0, |_| number);
            let there = best.get(&key).map(|b| b.0);
            if there == Some((false, false, Holds::Whatever)) {
                return;
            }
            let word = step.word();
            let ticks = match *kind {
                "pause" => r#","ticks":20"#,
                _ => "",
            };
            let mut faults = earlier.map(|f| format!("{f},")).unwrap_or_default();
            faults += &format!(
                r#"{{"at":{at},"kind":"{kind}","node":"{node}","before":"{word}","number":{number}{ticks}}}"#
            );
            let mut json = Json::parse(text).unwrap();
            let faults = Json::parse(&format!("[{faults}]")).unwrap();
            set_path(&mut json, &["faults".to_string()], faults).unwrap();
            let text = json.compact();
            let scenario = read(&text, PINS[1]);
            let first = run(&scenario).unwrap();
            if measured(&first, "faults_not_struck") != 0 {
                return;
            }
            let alone = at_work(&first).unwrap() < 2;
            let apart = *kind == "pause" && !met(&first);
            if there.is_some_and(|b| (b.0, b.1) < (apart, alone)) {
                return;
            }
            let Some(holds) = holds(&scenario) else {
                return;
            };
            if there.is_some_and(|b| b <= (apart, alone, holds)) {
                return;
            }
            let numbered = match key {
                0 => String::new(),
                n => format!("-{n}"),
            };
            let then = earlier.map_or(String::new(), |_| {
                let first = match &scenario.faults[0].strike {
                    Strike::Pause { ticks, .. } => format!("stands still for {ticks} ticks"),
                    _ => "is killed".into(),
                };
                format!("n1 {first} before open-final-meta 8, ")
            });
            let aimed = Aimed {
                name: format!("every-step-{kind}-{word}{numbered}"),
                fault: format!("{then}{kind} before {word} {number} on {node} from tick {at}"),
                commands: labels.clone(),
                text,
                holds,
            };
            best.insert(key, ((apart, alone, holds), aimed));
        };
        for p in &places {
            place(&mut best, p, None);
        }
        if has.is_some() {
            let alone: BTreeSet<i64> = best.keys().copied().collect();
            for p in places.iter().filter(|p| !alone.contains(&p.3)) {
                for first in &earlier {
                    place(&mut best, p, Some(first));
                }
            }
        }
        let struck: Vec<i64> = best.keys().copied().collect();
        let wanted: Vec<i64> = has.map_or(vec![0], |n| (1..=n).collect());
        assert_eq!(struck, wanted, "{kind} {step:?}");
        assert!(best.values().all(|b| !b.0 .0), "nobody meets {step:?}");
        best.into_values()
            .map(|(_, aimed)| aimed)
            .collect::<Vec<_>>()
    };
    let all = faults_to_place();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::Mutex::new(BTreeMap::new());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some(fault) = all.get(i) else { break };
                let found = one((i, fault));
                done.lock().unwrap().insert(i, found);
            });
        }
    });
    done.into_inner().unwrap().into_values().flatten().collect()
}

/// The trials in which a check failed on the real program at the pin before this campaign and that have one of this
/// scenario's conditions, or `new`. It does not look for the cause: that is for whoever reads a run. T1 to T19 are those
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
        "n1" => vec![
            ("T4", one_name),
            ("T4 in another file", !one_name && analyzed),
        ],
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
fn description(text: &str, made: &str, holds: Holds, pins: &[&str]) -> String {
    let fails: Vec<String> = pins
        .iter()
        .map(|model| {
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
        })
        .collect();
    let order = match holds {
        Holds::Whatever => "",
        Holds::InThisOrder => " The result depends on the exact order of the steps.",
    };
    format!(
        "Not tried. {made} Checks predicted to fail, with the earlier trials in which such a check failed under one of these conditions: {}.{order}",
        fails.join("; ")
    )
}

/// The file of a scenario, one command or fault in each line.
fn file(text: &str, name: &str, made: &str, holds: Holds) -> String {
    let pins = pins_of(name);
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
        Json::str(description(text, made, holds, pins)).compact(),
    )
}

/// The commits at which a scenario is to run.
fn pins_of(name: &str) -> &'static [&'static str] {
    &PINS[usize::from(name.starts_with("every-step-"))..]
}

/// Every scenario of the campaigns, by name.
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
    for a in aimed() {
        let made = format!("A fault for this step: {}, events {}.", a.commands, a.fault);
        let text = file(&a.text, &a.name, &made, a.holds);
        assert!(
            all.insert(a.name.clone(), text).is_none(),
            "{} twice",
            a.name
        );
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

/// What a scenario does, without its name and what it says of itself.
fn does(text: &str) -> String {
    let json = Json::parse(text).unwrap();
    let s = RunScenario::from_json(&json).unwrap().resolved();
    let part = |key: &str| s.get(key).map(Json::compact).unwrap_or_default();
    ["cluster", "workload", "faults"].map(part).join(" ")
}

/// The harness has run the known ones, so none of these may be one of them under another name, or be there twice.
#[test]
fn none_is_a_known_scenario() {
    let all = |folder: &str| -> Vec<(String, String)> {
        let files = std::fs::read_dir(root().join(folder)).unwrap();
        let read = |e: std::io::Result<std::fs::DirEntry>| {
            let path = e.unwrap().path();
            let name = path.file_stem().unwrap().to_string_lossy().to_string();
            (does(&std::fs::read_to_string(path).unwrap()), name)
        };
        files.map(read).collect()
    };
    let mut seen: BTreeMap<String, String> =
        all("rust/scenarios/neuralsurgeon").into_iter().collect();
    assert!(seen.len() >= 47);
    for (does, name) in all(SCENARIOS) {
        if let Some(other) = seen.insert(does, name.clone()) {
            panic!("{name} is {other}");
        }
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
fn the_222_committed_predictions() {
    std::thread::scope(|scope| {
        for model in PINS {
            scope.spawn(move || {
                let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(model);
                std::fs::create_dir_all(&out).unwrap();
                let all = committed(model);
                let wanted = if model == PINS[0] { 59 } else { 163 };
                assert_eq!(all.len(), wanted, "{model}");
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
    let mut findings = Vec::new();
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
                    assert_ne!(trial, "new", "{model} {name} {id}");
                    if trial == "T4 in another file" {
                        findings.push(format!("{name} {pin} {id}"));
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
    // Written by hand from the traces, so that `known` does not only agree with itself: two analyses write one
    // `findings.json` at once. The trials of T4 damaged other files in that way.
    let by_hand = [
        "readers-analyzed-then-resumed 6f4e202 n1",
        "readers-analyzed-then-resumed-2 6f4e202 n1",
    ];
    assert_eq!(findings, by_hand);
}

/// Each campaign file is read, with every scenario and prediction it names, and has no run yet to compare.
#[test]
fn the_two_campaigns_are_whole() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("neuralsurgeon-campaigns");
    let nothing = out.join("nothing");
    std::fs::create_dir_all(nothing.join("linux/observations")).unwrap();
    for (model, runs) in PINS.into_iter().zip([590, 1630]) {
        let file = format!("rust/campaigns/{model}.json");
        let folder = out.join(model);
        let run = chronos(&[
            "campaign",
            &file,
            nothing.to_str().unwrap(),
            folder.to_str().unwrap(),
        ]);
        let said = String::from_utf8(run.stdout).unwrap();
        let wanted = format!("incomplete: 0 of {runs} runs compared, {runs} gaps, 0 discrepancies");
        assert!(said.contains(&wanted), "{model}: {said} {:?}", run.stderr);
        let text = std::fs::read_to_string(root().join(file)).unwrap();
        for (name, _) in committed(model) {
            assert!(
                text.contains(&format!("\"name\": \"{name}\"")),
                "{model} {name}"
            );
        }
    }
}

/// The runs of 2026-12-29 on the real program (EXP-0104), compared again with the predictions that were made before them. This
/// holds only as long as nobody changes a prediction, a scenario, a campaign file or a run.
#[test]
fn the_runs_are_as_recorded() {
    let data = "docs/06-experiments/data/exp-0104";
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("neuralsurgeon-runs");
    for (model, all) in PINS.into_iter().zip([
        "incomplete: 590 of 590 runs compared, 10 gaps, 70 discrepancies",
        "incomplete: 1630 of 1630 runs compared, 10 gaps, 10 discrepancies",
    ]) {
        let pin = pin(model);
        let file = format!("rust/campaigns/{model}.json");
        let observations = format!("{data}/observations/{pin}");
        let folder = out.join(pin);
        let done = chronos(&["campaign", &file, &observations, folder.to_str().unwrap()]);
        let said = String::from_utf8(done.stdout).unwrap();
        assert_eq!(done.status.code(), Some(1), "{model}: {said}");
        assert_eq!(said.lines().last(), Some(all));
        let made = std::fs::read_to_string(folder.join(format!("{model}-campaign.json"))).unwrap();
        let kept = root().join(format!("{data}/results/{pin}.json"));
        assert_eq!(made, std::fs::read_to_string(kept).unwrap(), "{model}");
        // Every difference is in one of these scenarios, and no check fails after the repairs.
        let differing: BTreeSet<&str> = said
            .lines()
            .filter(|line| line.contains(" discrepancy in "))
            .map(|line| line.split([' ', ':']).nth(2).unwrap())
            .collect();
        let wanted: &[&str] = match model == PINS[0] {
            true => &[
                "full-disk-resumed",
                "full-disk-resumed-cosine",
                "resumed-again-ends-interrupt",
            ],
            false => &["resumed-again-ends-interrupt"],
        };
        assert_eq!(differing, wanted.iter().copied().collect(), "{model}");
        let table = std::fs::read_to_string(folder.join(format!("{model}-verdicts.csv"))).unwrap();
        let failed = table.lines().filter(|line| line.contains(",fail,")).count();
        assert_eq!(failed, if model == PINS[0] { 420 } else { 0 }, "{model}");
    }
}

/// The eight small failures that `chronos minimize` found in the campaign's scenarios (EXP-0105): the committed predictions
/// are still what the models say, something fails at the first commit and nothing at the last, and ten runs of each on the
/// real program, compared again, agree.
#[test]
fn the_small_failures_are_as_recorded() {
    let small = "rust/differential/neuralsurgeon-run-small";
    let data = "docs/06-experiments/data/exp-0105";
    let mut names: Vec<String> = std::fs::read_dir(root().join(small))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .map(|name| name.strip_suffix(".json").unwrap().to_string())
        .collect();
    names.sort();
    assert_eq!(names.len(), 8);
    let kept = |file: String| std::fs::read_to_string(root().join(file)).unwrap();
    for model in PINS {
        let pin = pin(model);
        let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("neuralsurgeon-small-{pin}"));
        std::fs::create_dir_all(&out).unwrap();
        let folder = out.to_str().unwrap();
        for name in &names {
            let scenario = format!("{small}/{name}.json");
            let s = read(&kept(scenario.clone()), model);
            assert_eq!(
                failing(&run(&s).unwrap()).is_empty(),
                model != PINS[0],
                "{name}"
            );
            let prediction = format!("{data}/predictions/{pin}/{name}-prediction.json");
            let of = format!("model={model}");
            let done = chronos(&["predict", &scenario, folder, "runs=10", &of]);
            assert!(done.status.success(), "{name}: {done:?}");
            let made =
                std::fs::read_to_string(out.join(format!("{name}-prediction.json"))).unwrap();
            assert_eq!(made, kept(prediction.clone()), "{name} at {pin}");
            // In the order in which they were compared.
            let mut runs: Vec<String> = (1..=10)
                .map(|i| format!("{data}/observations/{pin}/{name}/run-{i}.json"))
                .collect();
            runs.sort();
            let mut args = vec!["compare", &prediction];
            args.extend(runs.iter().map(String::as_str));
            args.push(folder);
            let done = chronos(&args);
            assert!(done.status.success(), "{name} at {pin}: {done:?}");
            let file = format!("{name}-differential.json");
            let made = std::fs::read_to_string(out.join(&file)).unwrap();
            assert_eq!(
                made,
                kept(format!("{data}/differentials/{pin}/{file}")),
                "{name} at {pin}"
            );
        }
    }
}
