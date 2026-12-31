//! ADR-0075 K3: the scenarios of the Constellation campaign, and the rule that chose them. They were committed with their
//! predictions before any of them ran on the real program, so neither may change afterwards.

use chronos::constellation::outcome::outcome;
use chronos::constellation::scenario::{run, ExecRun, ExecScenario, Fault, What};
use chronos::constellation::{
    Answer, Buffer, Call, Cause, Command, Device, Ending, Note, Ticket, Trouble, Version,
};
use chronos::differential::Prediction;
use chronos::evidence::Json;
use chronos::exploration::{Point, Space};
use chronos::network::TraceEvent;
use chronos::simulation::SplitMix64;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const DATA: &str = "docs/06-experiments/data/exp-0110";
/// What the real program did (K4).
const RUNS: &str = "docs/06-experiments/data/exp-0111";
const SCENARIOS: &str = "rust/differential/constellation-exec";
/// The newest commit comes last.
const PINS: [&str; 2] = ["constellation-exec-0a79ab6", "constellation-exec-f38e3d1"];
const SPACES: [&str; 9] = [
    "chains",
    "two-devices",
    "ends",
    "files",
    "program",
    "repairs",
    "late-free",
    "too-late",
    "no-faults",
];
const ORDER_SEED: i64 = 20_261_231;
const ORDER_KEY: i64 = 75;
/// A result has to be the same for so many seeds, which draw the order in which memory is freed, and with calculations
/// that take 1 tick or up to 4.
const SEEDS: i64 = 20;
const JITTERS: [i64; 2] = [0, 3];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn text_of(file: &str) -> String {
    std::fs::read_to_string(root().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The same file under another commit's model. `None` if that commit has no such step.
fn read(text: &str, model: &str) -> Option<ExecScenario> {
    let mut json = Json::parse(text).unwrap();
    let Json::Object(fields) = &mut json else {
        panic!("not an object")
    };
    for (key, value) in fields {
        if key == "model" {
            *value = Json::str(model);
        }
    }
    ExecScenario::from_json(&json).ok()
}

fn notes(run: &ExecRun) -> impl Iterator<Item = &Note> {
    run.network.trace().iter().filter_map(|event| match event {
        TraceEvent::Observed(_, _, note) => Some(note),
        _ => None,
    })
}

fn measured(run: &ExecRun, name: &str) -> i64 {
    match run.report.extra.as_ref().unwrap().measurements.get(name) {
        Some(Json::Int(i)) => *i as i64,
        other => panic!("{name}: {other:?}"),
    }
}

fn short(id: &str) -> &str {
    id.split('-').next().unwrap()
}

fn failing(run: &ExecRun) -> Vec<&str> {
    let failing = run.report.checks.iter().filter(|c| c.status() == "fail");
    failing.map(|c| short(c.id)).collect()
}

fn all_struck(run: &ExecRun) -> bool {
    measured(run, "faults_that_struck") == measured(run, "faults_in_the_file")
        && measured(run, "commands_not_over") == 0
}

/// A call that a device refused, or a wait that found a calculation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Refusal {
    command: u64,
    /// How often the command had planned by then.
    plan: usize,
    device: Device,
    /// The call; `work` for a calculation that failed.
    what: &'static str,
    trouble: Trouble,
    about: About,
    /// The memory that a `free` did not give back.
    kept: Option<Buffer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum About {
    /// What an earlier command left.
    Old,
    /// Work that this command gave up on, or its memory.
    GivenUp,
    Present,
}

impl About {
    fn word(self) -> &'static str {
        match self {
            About::Old => " of old work",
            About::GivenUp => " of work given up on",
            About::Present => "",
        }
    }
}

/// What a trace tells, put in order.
#[derive(Default)]
struct Story {
    refusals: Vec<Refusal>,
    submitted: BTreeMap<Ticket, (u64, Device)>,
    reserved: BTreeMap<Buffer, (u64, Device)>,
    /// The ends of the runs, and how often each had planned.
    ends: BTreeMap<u64, (Ending, usize)>,
    /// What there was when each restore began: whether the device was in quarantine, whether work of it was out, whether
    /// memory of it was left; and the answer.
    restores: Vec<(bool, bool, bool, Option<Trouble>)>,
    /// What a restore of one device answered while another one went into quarantine.
    others_failed: BTreeSet<&'static str>,
    /// How many commands old work was out before it came back.
    came_back_after: BTreeSet<u64>,
}

fn story(run: &ExecRun) -> Story {
    let mut s = Story::default();
    let (mut command, mut plan) = (0, 0);
    let mut given_up: BTreeSet<Ticket> = BTreeSet::new();
    let mut left: BTreeSet<Device> = BTreeSet::new();
    let mut out: BTreeMap<Ticket, Device> = BTreeMap::new();
    let mut taken: BTreeMap<Buffer, Device> = BTreeMap::new();
    let mut quarantined: Vec<Device> = Vec::new();
    let mut before = (false, false, false);
    for note in notes(run) {
        match note {
            Note::Started { command: c, line } => {
                (command, plan) = (*c, 0);
                given_up.clear();
                left.clear();
                match line {
                    Command::Restore { device } => {
                        before = (
                            quarantined.contains(device),
                            out.values().any(|d| d == device),
                            taken.values().any(|d| d == device),
                        );
                    }
                    Command::Task { .. } => {
                        out.clear();
                        taken.clear();
                        quarantined.clear();
                    }
                    Command::Run { .. } => {}
                }
            }
            Note::Planned { .. } => plan += 1,
            Note::RunEnded {
                ending,
                quarantined: q,
                ..
            } => {
                quarantined = q.clone();
                s.ends.insert(command, (ending.clone(), plan));
            }
            Note::Restored {
                device,
                failed,
                quarantined: q,
                ..
            } => {
                if q.iter().any(|d| d != device && !quarantined.contains(d)) {
                    let answer = failed.map_or("ok", Trouble::word);
                    s.others_failed.insert(answer);
                }
                quarantined = q.clone();
                s.restores.push((before.0, before.1, before.2, *failed));
            }
            Note::Called {
                device,
                call,
                answer,
            } => {
                let older = |c: Option<&(u64, Device)>| c.is_some_and(|c| c.0 != command);
                let (what, about) = match call {
                    Call::Reserve { buffer } => {
                        if let Some(b) = buffer {
                            s.reserved.insert(*b, (command, *device));
                            taken.insert(*b, *device);
                        }
                        ("reserve", About::Present)
                    }
                    Call::CopyIn { .. } => ("copy-in", About::Present),
                    Call::CopyOut { .. } => ("copy-out", About::Present),
                    Call::Submit { ticket, .. } => {
                        if let Some(t) = ticket {
                            s.submitted.insert(*t, (command, *device));
                            out.insert(*t, *device);
                        }
                        ("submit", About::Present)
                    }
                    Call::Wait { ticket } => {
                        let old = older(s.submitted.get(ticket));
                        if !matches!(answer, Answer::Refused(_)) {
                            out.remove(ticket);
                            if old {
                                let after = command - s.submitted[ticket].0;
                                s.came_back_after.insert(after);
                            }
                        }
                        let what = match answer {
                            Answer::Failed(_) => "work",
                            _ => "wait",
                        };
                        match (old, given_up.contains(ticket)) {
                            (true, _) => (what, About::Old),
                            (_, true) => (what, About::GivenUp),
                            _ => (what, About::Present),
                        }
                    }
                    Call::Free { buffer } => {
                        if *answer == Answer::Ok {
                            taken.remove(buffer);
                        }
                        match (older(s.reserved.get(buffer)), left.contains(device)) {
                            (true, _) => ("free", About::Old),
                            (_, true) => ("free", About::GivenUp),
                            _ => ("free", About::Present),
                        }
                    }
                    Call::Abandon { ticket } => {
                        given_up.insert(*ticket);
                        left.insert(*device);
                        ("abandon", About::Present)
                    }
                };
                if let Answer::Refused(trouble) | Answer::Failed(trouble) = answer {
                    s.refusals.push(Refusal {
                        command,
                        plan,
                        device: *device,
                        what,
                        trouble: *trouble,
                        about,
                        kept: match call {
                            Call::Free { buffer } => Some(*buffer),
                            _ => None,
                        },
                    });
                }
            }
            _ => {}
        }
    }
    s
}

/// What an answer that was passed over is known as: T3 is a failed `free`, T6 a fault that comes while old work or old
/// memory is cleared up. `None` for a fault that ends a try, and for old work that is merely not back yet.
fn passed_over(r: &Refusal) -> Option<&'static str> {
    match (r.what, r.about, r.trouble) {
        ("wait" | "work", About::Old, t) if t != Trouble::Timeout => Some("T6"),
        ("wait", About::GivenUp, t) if t != Trouble::Timeout => Some("T6"),
        ("free", About::Old, t) if t != Trouble::OutOfMemory => Some("T6"),
        ("free", ..) => Some("T3"),
        _ => None,
    }
}

/// Why `k4` fails: for each use of a device after its fault in the same run, what let the executor go on with it.
fn uses_after_a_fault(run: &ExecRun, version: Version, told: &Story) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    let (mut command, mut in_a_run) = (0, false);
    let mut faults: BTreeMap<Device, Vec<Refusal>> = BTreeMap::new();
    let mut unfinished: BTreeMap<Ticket, (Device, u64)> = BTreeMap::new();
    let mut refusals = told.refusals.iter();
    for note in notes(run) {
        match note {
            Note::Started { command: c, line } => {
                (command, in_a_run) = (*c, !matches!(line, Command::Restore { .. }));
                faults.clear();
                if matches!(line, Command::Task { .. }) {
                    unfinished.clear();
                }
            }
            Note::Called {
                device,
                call,
                answer,
            } => {
                let before = faults.get(device).map_or(&[][..], Vec::as_slice);
                let busy = |old: bool| {
                    let on_it = |(d, c): &(Device, u64)| d == device && (!old || *c != command);
                    unfinished.values().any(on_it)
                };
                let freed = matches!(call, Call::Free { .. });
                let is_use = match call {
                    Call::Free { .. } => !version.repaired() || busy(false),
                    Call::Reserve { .. } | Call::CopyIn { .. } | Call::Submit { .. } => true,
                    _ => false,
                };
                if in_a_run && is_use && !before.is_empty() {
                    let names: BTreeSet<_> = before.iter().map(passed_over).collect();
                    if version.repaired() {
                        // T1, T3 and T6 are repaired, so nothing else is known here.
                        out.insert(if freed && busy(true) { "T7" } else { "new" });
                    } else if freed && names.contains(&None) {
                        out.insert(if busy(true) { "T7" } else { "T1" });
                    } else if names.iter().all(Option::is_none) {
                        out.insert("new");
                    } else {
                        out.extend(names.into_iter().flatten());
                    }
                }
                match call {
                    Call::Submit {
                        ticket: Some(t), ..
                    } => {
                        unfinished.insert(*t, (*device, command));
                    }
                    Call::Wait { ticket } if !matches!(answer, Answer::Refused(_)) => {
                        unfinished.remove(ticket);
                    }
                    _ => {}
                }
                if matches!(answer, Answer::Refused(_) | Answer::Failed(_)) {
                    let r = refusals.next().unwrap();
                    // Work that was given up on says nothing new when it comes back, or when it is still not back.
                    let late = r.about == About::GivenUp || r.about == About::Old;
                    let nothing_new = late
                        && (r.what == "work" || r.what == "wait")
                        && r.trouble == Trouble::Timeout
                        || r.about == About::GivenUp && r.what == "work";
                    let lasting =
                        r.trouble != Trouble::OutOfMemory || r.what == "wait" && version.repaired();
                    if lasting && !nothing_new {
                        faults.entry(*device).or_default().push(r.clone());
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// The earlier trial that showed the same on the real program, for each violation of a check: T1 to T7 are those of
/// ADR-0075 and EXP-0106 to EXP-0108, the others are named after what they are. `new` if there is none.
fn known(run: &ExecRun, version: Version, check: &str) -> BTreeSet<&'static str> {
    let told = story(run);
    if check == "k4" {
        return uses_after_a_fault(run, version, &told);
    }
    if version.repaired() {
        return BTreeSet::from(["new"]);
    }
    let checks = &run.report.checks;
    let violations = &checks
        .iter()
        .find(|c| short(c.id) == check)
        .unwrap()
        .violations;
    // The command that was at work at a tick.
    let mut starts: Vec<(i64, u64)> = Vec::new();
    for event in run.network.trace() {
        if let TraceEvent::Observed(time, _, Note::Started { command, .. }) = event {
            starts.push((time.ticks() as i64, *command));
        }
    }
    let of = |v: &chronos::scenario::report::Classified| -> BTreeSet<&'static str> {
        let tick = v.tick.unwrap();
        let command = starts.iter().rfind(|s| s.0 <= tick).unwrap().1;
        let words: Vec<&str> = v.message.split([' ', ',', ':']).collect();
        let device = (0..3)
            .map(Device)
            .find(|d| words.contains(&d.to_string().as_str()));
        let mine = told.refusals.iter().filter(|r| Some(r.device) == device);
        let says = |text: &str| v.message.contains(text);
        // What was passed over in this command, of the kind that the check speaks of.
        let of_kind = |lasting: Option<bool>| -> BTreeSet<&'static str> {
            let names = mine
                .clone()
                .filter(|r| r.command == command)
                .filter(|r| lasting.is_none_or(|l| l == (r.trouble != Trouble::OutOfMemory)))
                .filter_map(passed_over)
                .collect::<BTreeSet<_>>();
            match names.is_empty() {
                true => BTreeSet::from(["new"]),
                false => names,
            }
        };
        let one = match check {
            "k2" if mine
                .clone()
                .any(|r| r.what == "wait" && r.trouble == Trouble::OutOfMemory) =>
            {
                "wait-without-memory"
            }
            "k5" if says("it had no device fault") => "T2",
            "k5" => return of_kind(Some(true)),
            "k9" if says("was out of memory") => return of_kind(Some(false)),
            "k9" => return of_kind(Some(true)),
            "k7" => return of_kind(None),
            // The memory whose `free` failed, in this command or an earlier one.
            "k6" => {
                let kept = |r: &&Refusal| {
                    let b = r.kept.map(|b| b.to_string());
                    b.is_some_and(|b| words.contains(&b.as_str())) && r.command <= command
                };
                let names: BTreeSet<_> = told
                    .refusals
                    .iter()
                    .filter(kept)
                    .filter_map(passed_over)
                    .collect();
                assert!(!names.is_empty(), "{}", v.message);
                return names;
            }
            "k8" if says("null") => "T4",
            "k8" if says("and result.json says ok") && says("exit status 1") => "task-full-report",
            "k8" => "T5",
            _ => "new",
        };
        BTreeSet::from([one])
    };
    violations.iter().flat_map(of).collect()
}

fn cause(cause: &Cause) -> &'static str {
    match cause {
        Cause::TooManyRecoveries(_) => "too many recoveries",
        Cause::NoDevice(None) => "no device to begin with",
        Cause::NoDevice(Some(_)) => "no device left",
    }
}

/// Paths of the repaired executor that no schedule of the other spaces came to. The review of the first predictions
/// named them (EXP-0110).
fn paths_of_the_repairs(s: &ExecScenario, told: &Story) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let lasting = |r: &Refusal| r.trouble != Trouble::OutOfMemory;
    let all = &told.refusals;
    for (i, r) in all.iter().enumerate() {
        let again = |e: &&Refusal| e.kept.is_some() && e.kept == r.kept && e.command == r.command;
        // A run that fails has no report, so nobody would see what the event says.
        let ok = matches!(told.ends.get(&r.command), Some((Ending::Ran { .. }, _)));
        let first = all[..i].iter().find(again);
        if let Some(first) = first.filter(|e| ok && !lasting(e)) {
            let ran_out = all[..i].iter().any(|e| {
                (e.command, e.device) == (r.command, r.device)
                    && e.about == About::Present
                    && e.what != "free"
                    && !lasting(e)
            });
            let and = if ran_out {
                ", after the device ran out of memory at something else"
            } else {
                ""
            };
            let (a, b) = (first.trouble.word(), r.trouble.word());
            out.insert(format!(
                "one free answers {a} and later {b} in the same run{and}"
            ));
        }
        if r.trouble == Trouble::Timeout && ["reserve", "copy-in"].contains(&r.what) {
            out.insert(format!("timeout at {}", r.what));
        }
    }
    for (command, (ending, plans)) in &told.ends {
        let mine: Vec<&Refusal> = all.iter().filter(|r| r.command == *command).collect();
        let before = |r: &&&Refusal| r.about == About::Old && r.trouble != Trouble::Timeout;
        if !matches!(ending, Ending::Ran { .. }) {
            continue;
        }
        let tries: BTreeSet<usize> = mine
            .iter()
            .filter(|r| r.about == About::Present && r.what != "free")
            .map(|r| r.plan)
            .collect();
        // The first plan, one without the device that failed early, and one for each recovery.
        let as_many = tries.len() as i64 == s.recoveries && *plans == tries.len() + 2;
        if as_many && mine.iter().any(|r| before(&r)) {
            out.insert(format!(
                "a device fails before the run begins, then {} more as recoveries are allowed, and the run is ok",
                tries.len()
            ));
        }
        for r in &mine {
            if r.about == About::Present && r.what != "free" && r.plan == *plans {
                let (trouble, what) = (r.trouble.word(), r.what);
                out.insert(format!("{trouble} at {what}, and nothing is left to do"));
            }
        }
    }
    for (i, w) in s.workload.iter().enumerate() {
        if let Command::Restore { device: Device(2) } = w.line {
            let earlier = |r: &&Refusal| r.device == Device(2) && (r.command as usize) <= i;
            if all.iter().any(|r| earlier(&r) && lasting(r)) {
                out.insert("the third device fails and is restored".into());
            }
        }
    }
    out
}

/// Everything about a run that some scenario has to show. The rule takes scenarios until each is shown.
fn features(space: &str, labels: &[String], s: &ExecScenario, run: &ExecRun) -> BTreeSet<String> {
    let told = story(run);
    let mut out = BTreeSet::new();
    if space == "no-faults" {
        out.extend(labels.iter().cloned());
        return out;
    }
    if space == "too-late" {
        // With one recovery more, the run would find that nothing is left to do.
        let mut more = s.clone();
        more.recoveries += 1;
        let more = self::run(&more).unwrap();
        for path in paths_of_the_repairs(s, &story(&more)) {
            if path.ends_with("nothing is left to do") {
                out.insert(format!("{path}, but no recovery is allowed"));
            }
        }
        return out;
    }
    if ["repairs", "late-free"].contains(&space) {
        return paths_of_the_repairs(s, &told);
    }
    let in_words = |r: &Refusal| format!("{} at {}{}", r.trouble.word(), r.what, r.about.word());
    for r in &told.refusals {
        let line = match s.workload[r.command as usize - 1].line {
            Command::Restore { .. } => " in a restore",
            _ => "",
        };
        out.insert(format!("{}{line}", in_words(r)));
    }
    match space {
        "chains" => {
            for (quarantined, work, memory, failed) in &told.restores {
                let device = match quarantined {
                    true => "a device in quarantine",
                    false => "a healthy device",
                };
                let left = match (work, memory) {
                    (true, _) => "work out",
                    (_, true) => "memory left",
                    _ => "nothing left",
                };
                let answer = failed.map_or("ok", Trouble::word);
                out.insert(format!("restore of {device} with {left} answers {answer}"));
            }
            for answer in &told.others_failed {
                out.insert(format!(
                    "a restore answers {answer}, and another device goes into quarantine"
                ));
            }
            for after in &told.came_back_after {
                out.insert(format!("old work comes back {after} commands later"));
            }
            out.insert(labels.last().unwrap().clone());
        }
        "two-devices" => {
            // What came first in a recovery, and then on another device.
            for (i, second) in told.refusals.iter().enumerate() {
                let same = |r: &&Refusal| (r.command, r.plan) == (second.command, second.plan);
                let earlier = &told.refusals[..i];
                let first = earlier.iter().find(same);
                let seen = earlier
                    .iter()
                    .any(|r| same(&r) && r.device == second.device);
                if let Some(first) = first.filter(|f| f.device != second.device && !seen) {
                    let words = |r: &Refusal| format!("{}{}", r.what, r.about.word());
                    out.insert(format!("{}, then {}", words(first), words(second)));
                }
            }
        }
        "ends" => {
            for (command, (ending, plans)) in &told.ends {
                let of = |r: &&Refusal| r.command == *command && r.about != About::Old;
                let mine: Vec<&Refusal> = told.refusals.iter().filter(of).collect();
                let tries: BTreeSet<usize> = mine
                    .iter()
                    .filter(|r| r.about == About::Present && r.what != "free")
                    .map(|r| r.plan)
                    .collect();
                match ending {
                    Ending::Failed(why) => {
                        out.insert(format!("a run ends with {}", cause(why)));
                        for r in mine.iter().filter(|r| r.plan == *plans).skip(1) {
                            out.insert(format!(
                                "{}, while it ends with {}",
                                in_words(r),
                                cause(why)
                            ));
                        }
                    }
                    Ending::Ran { .. }
                        if !tries.is_empty() && tries.len() as i64 == s.recoveries =>
                    {
                        out.insert(format!(
                            "as many failures as recoveries, {}, and the run is ok",
                            tries.len()
                        ));
                    }
                    _ => {}
                }
            }
        }
        "files" | "program" => {
            let mut there = "no file";
            let mut faults = false;
            for note in notes(run) {
                let after = |there: &str, faults: bool| {
                    let device = if faults {
                        ", after a device failed"
                    } else {
                        ""
                    };
                    format!(" where {there} was{device}")
                };
                match note {
                    Note::Started { .. } => faults = false,
                    Note::Called { answer, .. } => faults |= *answer != Answer::Ok,
                    Note::Killed { before, .. } => {
                        out.insert(format!(
                            "killed before {}{}",
                            before.word(),
                            after(there, faults)
                        ));
                    }
                    Note::Wrote { file, whole: false } => {
                        out.insert(format!(
                            "no room for {}{}",
                            file.name(),
                            after(there, faults)
                        ));
                    }
                    Note::Prepared { ready: false } => {
                        out.insert(format!("not ready{}", after(there, faults)));
                    }
                    Note::Renamed {
                        content: Some(content),
                        ..
                    } => there = if content.ok { "a result" } else { "a failure" },
                    Note::Exited { code, .. } => {
                        out.insert(format!("exit status {code}{}", after(there, faults)));
                    }
                    _ => {}
                }
            }
        }
        _ => panic!("{space}"),
    }
    out
}

/// What a scenario does, whatever its tensors, its ticks and its title are called.
fn does(s: &ExecScenario) -> String {
    let command = |at: i64| s.workload.iter().position(|w| w.at >= at).unwrap();
    let graph = &s.graph;
    let operations = graph.operations.iter().map(|o| {
        let on: Vec<String> = o.on.iter().map(Device::to_string).collect();
        format!(
            "{}<{:?}@{}{}",
            o.makes,
            o.from,
            on.join(">"),
            if o.infinite { "!" } else { "" }
        )
    });
    let work = s.workload.iter().map(|w| w.line.to_string());
    let fault = |f: &Fault| {
        let times = f.times.map_or("on".into(), |t| t.to_string());
        format!("{}: {:?} {}+{times}", command(f.at), f.what, f.number)
    };
    let mut faults: Vec<String> = s.faults.iter().map(fault).collect();
    faults.sort();
    format!(
        "{} {} {} {:?} | {} | {}",
        s.devices,
        s.recoveries,
        operations.collect::<Vec<_>>().join(" "),
        graph.returns,
        work.collect::<Vec<_>>().join(", "),
        faults.join(", ")
    )
}

/// The first 16 digits of its SHA-256, as `tried-before.txt` has them.
fn mark(s: &ExecScenario) -> String {
    chronos::digest::sha256::hex_digest(does(s).as_bytes())[..16].to_string()
}

/// What the real program has run already, as far as it was kept or can be drawn again.
fn tried_before() -> BTreeSet<String> {
    let text = text_of(&format!("{DATA}/tried-before.txt"));
    let marks = text.lines().filter(|l| !l.starts_with('#'));
    marks.map(str::to_string).collect()
}

struct Candidate {
    text: String,
    labels: Vec<String>,
    schedule: String,
    features: BTreeSet<String>,
}

/// The commits whose tasks have every step that the scenario names.
fn pins_of(text: &str) -> Vec<&'static str> {
    PINS.into_iter()
        .filter(|m| read(text, m).is_some())
        .collect()
}

/// What a comparison looks at, for one run.
fn result(s: &ExecScenario) -> String {
    let run = run(s).unwrap();
    let checks = run.report.checks.iter().map(|c| c.status().to_string());
    let counts = [
        "runs_that_succeeded",
        "runs_that_failed",
        "plans_after_a_fault",
        "device_calls",
        "buffers_taken_at_the_end",
        "faults_that_struck",
    ];
    let counts = counts.iter().map(|m| measured(&run, m).to_string());
    let all: Vec<String> = checks.chain(counts).collect();
    format!(
        "{} {}",
        outcome(run.network.trace(), s.workload.len()),
        all.join(" ")
    )
}

fn one_result(text: &str) -> bool {
    pins_of(text).into_iter().all(|model| {
        let mut s = read(text, model).unwrap();
        let first = result(&s);
        let mut others = JITTERS
            .into_iter()
            .flat_map(|j| (1..=SEEDS).map(move |n| (j, n)));
        others.all(|(jitter, seed)| {
            (s.jitter, s.seed) = (jitter, seed);
            result(&s) == first
        })
    })
}

/// Every schedule of a space in which each fault strikes at each commit, in a drawn order.
fn candidates(name: &str) -> Vec<Candidate> {
    let space = Space::parse(&text_of(&format!(
        "{DATA}/spaces/constellation-{name}.json"
    )))
    .unwrap();
    let mut points = space.points();
    let mut random = SplitMix64::stream(ORDER_SEED, &[ORDER_KEY]);
    for i in (1..points.len()).rev() {
        points.swap(i, random.next_bounded(i as i64 + 1).unwrap() as usize);
    }
    let one = |point: &Point| {
        let text = space.scenario(point).ok()?;
        let newest = read(&text, PINS[1])?;
        if newest.faults.is_empty() != (name == "no-faults") {
            return None;
        }
        let labels = space.labels(point);
        let mut features = BTreeSet::new();
        let mut classes = Vec::new();
        for model in pins_of(&text) {
            let s = read(&text, model).unwrap();
            let run = run(&s).unwrap();
            if !all_struck(&run) {
                return None;
            }
            classes.push(failing(&run).join("+"));
            if model == PINS[1] {
                features = self::features(name, &labels, &s, &run);
            }
        }
        features.insert(format!("fails {}", classes.join(" / ")));
        Some(Candidate {
            schedule: space.schedule(point).unwrap_or("none".into()),
            labels,
            features,
            text,
        })
    };
    points.iter().filter_map(one).collect()
}

/// What each feature of a space came to: how many schedules have it, and the scenario that was taken for it.
struct Shown {
    space: &'static str,
    feature: String,
    schedules: usize,
    by: String,
}

/// The rule: one feature after the other, a rarer one first. If no scenario shows it yet, the first schedule in the drawn
/// order that has it is taken, unless the real program ran it before or its result depends on a seed.
fn choose(
    name: &'static str,
    tried: &BTreeSet<String>,
) -> (Vec<(String, Candidate, String)>, Vec<Shown>) {
    let mut all: Vec<Option<Candidate>> = candidates(name).into_iter().map(Some).collect();
    let mut sizes: BTreeMap<String, usize> = BTreeMap::new();
    for c in all.iter().flatten() {
        for f in &c.features {
            *sizes.entry(f.clone()).or_default() += 1;
        }
    }
    let mut order: Vec<(usize, String)> = sizes.into_iter().map(|(f, n)| (n, f)).collect();
    order.sort();
    let mut chosen: Vec<(String, Candidate, String)> = Vec::new();
    let mut shown = Vec::new();
    for (schedules, feature) in order {
        let there = chosen
            .iter()
            .find(|(_, c, _)| c.features.contains(&feature));
        let mut by = there.map(|c| c.0.clone());
        if by.is_none() {
            let fits = |c: &Candidate| {
                c.features.contains(&feature)
                    && !tried.contains(&mark(&read(&c.text, PINS[1]).unwrap()))
                    && one_result(&c.text)
            };
            let place = all.iter().position(|c| c.as_ref().is_some_and(fits));
            if let Some(c) = place.and_then(|i| all[i].take()) {
                let label = c.labels.last().unwrap().split('=').next_back().unwrap();
                let stem = format!("{name}-{label}");
                let free = |n: &usize| {
                    let name = format!("{stem}-{n}");
                    !chosen.iter().any(|(other, _, _)| *other == name)
                };
                let new = format!("{stem}-{}", (1..).find(free).unwrap());
                chosen.push((new.clone(), c, feature.clone()));
                by = Some(new);
            }
        }
        shown.push(Shown {
            space: name,
            feature,
            schedules,
            by: by.unwrap_or("none".into()),
        });
    }
    (chosen, shown)
}
/// What a scenario says of itself: that it is not among the earlier ones, and which of its failures were seen before in another one.
fn description(text: &str, made: &str) -> String {
    let fails: Vec<String> = pins_of(text)
        .into_iter()
        .map(|model| {
            let s = read(text, model).unwrap();
            let run = run(&s).unwrap();
            let one = |check: &&str| {
                let trials: Vec<&str> = known(&run, s.version, check).into_iter().collect();
                format!("{check} ({})", trials.join(" and "))
            };
            let checks: Vec<String> = failing(&run).iter().map(one).collect();
            let checks = match checks.is_empty() {
                true => "none".into(),
                false => checks.join(", "),
            };
            format!("{checks} at {}", pin(model))
        })
        .collect();
    format!(
        "Not among the 2,677 earlier schedules that were kept. {made} Checks predicted to fail, each with the earlier trial that showed the same on the real program: {}.",
        fails.join("; ")
    )
}

fn pin(model: &str) -> &str {
    model.rsplit('-').next().unwrap()
}

/// The file of a scenario, one operation, command or fault in each line.
fn file(text: &str, name: &str, made: &str) -> String {
    let json = Json::parse(text).unwrap();
    let list = |items: Option<&Json>, by: &str| {
        let items = items.and_then(Json::as_array).unwrap_or_default();
        let lines: Vec<String> = items
            .iter()
            .map(|i| format!("{by}  {}", i.compact()))
            .collect();
        match lines.is_empty() {
            true => "[]".to_string(),
            false => format!("[\n{}\n{by}]", lines.join(",\n")),
        }
    };
    let cluster = json.get("cluster").unwrap();
    let recoveries = match cluster.get("recoveries") {
        None => String::new(),
        Some(n) => format!("\n    \"recoveries\": {},", n.compact()),
    };
    format!(
        "{{\n  \"schema\": \"chronos-scenario/1\",\n  \"name\": \"{name}\",\n  \"model\": \"{}\",\n  \"scenario\": \"{name}\",\n  \"seed\": 1,\n  \"conditions\": {{\"jitter\": 0, \"loss\": 0}},\n  \"cluster\": {{\n    \"devices\": {},{recoveries}\n    \"operations\": {},\n    \"outputs\": {}\n  }},\n  \"horizon\": {},\n  \"workload\": {},\n  \"faults\": {},\n  \"description\": {}\n}}\n",
        PINS[1],
        cluster.get("devices").unwrap().compact(),
        list(cluster.get("operations"), "    "),
        cluster.get("outputs").unwrap().compact(),
        json.get("horizon").unwrap().compact(),
        list(json.get("workload"), "  "),
        list(json.get("faults"), "  "),
        Json::str(description(text, made)).compact(),
    )
}

/// Every scenario of the campaigns, by name, and what each feature came to.
fn scenarios() -> (BTreeMap<String, String>, Vec<Shown>) {
    let tried = tried_before();
    let tried = &tried;
    let chosen = std::thread::scope(|scope| {
        let threads = SPACES.map(|name| scope.spawn(move || choose(name, tried)));
        threads.map(|t| t.join().unwrap())
    });
    let (mut all, mut shown) = (BTreeMap::new(), Vec::new());
    for ((chosen, features), space) in chosen.into_iter().zip(SPACES) {
        for (name, c, feature) in chosen {
            let made = format!(
                "Generated from the space constellation-{space}: {}, events {}. Taken for this: {}.",
                c.labels.join(" "),
                c.schedule,
                in_full(&feature)
            );
            all.insert(name.clone(), file(&c.text, &name, &made));
        }
        shown.extend(features);
    }
    (all, shown)
}

/// A feature in words. All but the checks that fail are what happens at the newest commit.
fn in_full(feature: &str) -> String {
    let of = |checks: &str, model| match checks {
        "" => format!("no check at {}", pin(model)),
        some => format!("{} at {}", some.replace('+', " "), pin(model)),
    };
    match feature.strip_prefix("fails ") {
        None => format!("{feature}, at {}", pin(PINS[1])),
        Some(checks) => match checks.split_once(" / ") {
            None => format!("it fails {}", of(checks, PINS[1])),
            Some((a, b)) => format!("it fails {} and {}", of(a, PINS[0]), of(b, PINS[1])),
        },
    }
}

fn table(shown: &[Shown]) -> String {
    let mut lines = vec!["space,feature,schedules,scenario".to_string()];
    for s in shown {
        let feature = in_full(&s.feature).replace(',', ";");
        lines.push(format!("{},{feature},{},{}", s.space, s.schedules, s.by));
    }
    lines.join("\n") + "\n"
}

/// Wrote the committed files, once. It never replaces one.
#[test]
#[ignore = "writes the scenario files"]
fn write_the_scenarios() {
    std::fs::create_dir_all(root().join(SCENARIOS)).unwrap();
    let (all, shown) = scenarios();
    for (name, text) in all {
        let path = root().join(format!("{SCENARIOS}/{name}.json"));
        assert!(!path.exists(), "{name} is there already");
        std::fs::write(path, text).unwrap();
    }
    std::fs::write(root().join(format!("{DATA}/features.csv")), table(&shown)).unwrap();
}

/// Wrote `tried-before.txt` from the scenarios of a file named by the environment, one in each line.
#[test]
#[ignore = "writes the list of what was tried before"]
fn write_what_was_tried_before() {
    let file = std::env::var("TRIED").unwrap();
    let mut marks = BTreeSet::new();
    let mut lines = 0;
    for line in std::fs::read_to_string(file).unwrap().lines() {
        let models = PINS.into_iter().rev();
        if let Some(s) = models.filter_map(|m| read(line, m)).next() {
            marks.insert(mark(&s));
        }
        lines += 1;
    }
    let different = marks.len();
    let head = format!("# {lines} schedules, {different} of them different, that Constellation's executor or program ran before this campaign: those that were kept or can be drawn again.\n# Random ones that were not kept are missing: those of ADR-0075, EXP-0106, EXP-0107 and EXP-0108.\n# Each line is the start of the SHA-256 of what one does; see `does` in rust/tests/constellation_campaign.rs.\n");
    let marks: Vec<String> = marks.into_iter().collect();
    std::fs::write(
        root().join(format!("{DATA}/tried-before.txt")),
        head + &marks.join("\n") + "\n",
    )
    .unwrap();
}

fn committed_scenarios() -> BTreeMap<String, String> {
    let files = std::fs::read_dir(root().join(SCENARIOS)).unwrap();
    let names = files.map(|e| e.unwrap().file_name().into_string().unwrap());
    let read = |name: String| {
        let text = text_of(&format!("{SCENARIOS}/{name}"));
        (name.strip_suffix(".json").unwrap().to_string(), text)
    };
    names.map(read).collect()
}

/// The schedules in this repository that the real executor or program ran and gave what the models say (EXP-0108, EXP-0109).
fn seen_on_the_real_program() -> Vec<String> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(root().join("rust/scenarios/constellation")).unwrap() {
        all.push(std::fs::read_to_string(entry.unwrap().path()).unwrap());
    }
    let data = "docs/06-experiments/data";
    let review = text_of(&format!("{data}/exp-0109/schedules-of-the-review.jsonl"));
    all.extend(review.lines().map(str::to_string));
    for model in PINS {
        let calls = text_of(&format!("{data}/exp-0108/real-calls-{}.jsonl", pin(model)));
        let scenario = |line: &str| {
            Json::parse(line)
                .unwrap()
                .get("scenario")
                .unwrap()
                .compact()
        };
        all.extend(calls.lines().map(scenario));
    }
    all
}

#[test]
fn none_was_tried_before() {
    let tried = tried_before();
    assert_eq!(tried.len(), 2064);
    // What of it is in the repository is in the list.
    let seen = seen_on_the_real_program();
    assert_eq!(seen.len(), 19 + 300 + 178);
    for text in seen {
        if let Some(s) = PINS.into_iter().rev().find_map(|m| read(&text, m)) {
            assert!(tried.contains(&mark(&s)), "{} is not in the list", s.name);
        }
    }
    let mut marks = BTreeSet::new();
    for (name, text) in committed_scenarios() {
        let mark = mark(&read(&text, PINS[1]).unwrap());
        assert!(!tried.contains(&mark), "{name} was tried before");
        assert!(marks.insert(mark), "{name} is there twice");
    }
}

#[test]
fn the_scenarios_are_what_the_rule_gives() {
    let (given, shown) = scenarios();
    let committed = committed_scenarios();
    let names = |all: &BTreeMap<String, String>| all.keys().cloned().collect::<Vec<_>>();
    assert_eq!(names(&committed), names(&given));
    for (name, text) in &given {
        assert!(
            &committed[name] == text,
            "{name} is not what the rule gives"
        );
    }
    assert_eq!(text_of(&format!("{DATA}/features.csv")), table(&shown));
    // What ADR-0075 and the review of the harness asked for.
    for (space, wanted) in [
        (
            "ends",
            "as many failures as recoveries, 1, and the run is ok",
        ),
        (
            "ends",
            "as many failures as recoveries, 2, and the run is ok",
        ),
        ("two-devices", "work, then work"),
        ("two-devices", "wait, then free"),
        (
            "chains",
            "restore of a device in quarantine with work out answers ok",
        ),
        (
            "chains",
            "a restore answers ok, and another device goes into quarantine",
        ),
        ("files", "killed before exit where a result was"),
        // The review of the first predictions asked for these.
        (
            "late-free",
            "one free answers out-of-memory and later device-error in the same run",
        ),
        (
            "late-free",
            "one free answers out-of-memory and later device-error in the same run, after the device ran out of memory at something else",
        ),
        (
            "late-free",
            "a device fails before the run begins, then 1 more as recoveries are allowed, and the run is ok",
        ),
        (
            "repairs",
            "device-error at copy-out, and nothing is left to do",
        ),
        ("repairs", "the third device fails and is restored"),
        (
            "too-late",
            "device-error at work, and nothing is left to do, but no recovery is allowed",
        ),
    ] {
        let there = |s: &Shown| s.space == space && s.feature == wanted && s.by != "none";
        assert!(shown.iter().any(there), "no scenario shows: {wanted}");
    }
}

fn committed_predictions(model: &str) -> Vec<(String, String)> {
    let folder = format!("{DATA}/predictions/{}", pin(model));
    let all = committed_scenarios();
    let fits = all.iter().filter(|(_, text)| read(text, model).is_some());
    let read = |name: &String| {
        let file = format!("{folder}/{name}-prediction.json");
        (name.clone(), text_of(&file))
    };
    let predictions: Vec<_> = fits.map(|(name, _)| read(name)).collect();
    let files = std::fs::read_dir(root().join(folder)).unwrap().count();
    assert_eq!(files, predictions.len(), "{model}");
    predictions
}

fn chronos(args: &[&str]) -> std::process::Output {
    let mut program = std::process::Command::new(env!("CARGO_BIN_EXE_chronos"));
    program.args(args).current_dir(root()).output().unwrap()
}

/// They are committed before any run of these scenarios on the real program, so a change here would move a prediction
/// after the fact: a new model name is needed instead.
#[test]
fn the_committed_predictions() {
    std::thread::scope(|scope| {
        for model in PINS {
            scope.spawn(move || {
                let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("campaign-{model}"));
                std::fs::create_dir_all(&out).unwrap();
                let (folder, of) = (out.to_str().unwrap(), format!("model={model}"));
                for (name, committed) in committed_predictions(model) {
                    let scenario = format!("{SCENARIOS}/{name}.json");
                    let run = chronos(&["predict", &scenario, folder, "runs=10", &of]);
                    assert!(run.status.success(), "{name}: {run:?}");
                    let now = out.join(format!("{name}-prediction.json"));
                    let now = std::fs::read_to_string(now).unwrap();
                    assert!(committed == now, "{model} {name} is not what was committed");
                }
            });
        }
    });
}

/// One result each, and every fault strikes. The description says which checks fail, where, and that the same was seen
/// before.
#[test]
fn a_prediction_has_one_result_and_its_scenario_says_what_was_known() {
    let all = committed_scenarios();
    for model in PINS {
        for (name, text) in committed_predictions(model) {
            let p = Prediction::parse(&text).unwrap();
            assert_eq!(p.outcomes.len(), 1, "{model} {name}");
            let of = |id: &str| {
                p.measurements
                    .iter()
                    .find(|m| m.0 == id)
                    .map(|m| (m.1, m.2))
            };
            let (low, high) = of("faults_that_struck").unwrap();
            assert_eq!(low, high, "{model} {name}");
            assert_eq!(
                of("faults_in_the_file"),
                Some((low, high)),
                "{model} {name}"
            );
            assert_eq!(low == 0, name.starts_with("no-faults-"), "{name}");
            let mut fails = Vec::new();
            let run = run(&read(&all[&name], model).unwrap()).unwrap();
            let version = read(&all[&name], model).unwrap().version;
            for property in &p.properties {
                assert_ne!(property.predicted(), "varies", "{model} {name}");
                if property.predicted() == "fails" {
                    let id = short(&property.id);
                    let trials: Vec<&str> = known(&run, version, id).into_iter().collect();
                    assert!(!trials.contains(&"new"), "{model} {name} {id}");
                    fails.push(format!("{id} ({})", trials.join(" and ")));
                }
            }
            if fails.is_empty() {
                fails.push("none".into());
            }
            let said = format!("{} at {}", fails.join(", "), pin(model));
            assert!(all[&name].contains(&said), "{name} does not say {said}");
            assert!(all[&name].contains(
                "\"description\": \"Not among the 2,677 earlier schedules that were kept. "
            ));
        }
    }
}

/// A scenario that says "k4 (T1)" leans on a schedule that ran on the real program, where the same check failed for the
/// same reason at the same commit.
#[test]
fn every_failure_that_is_named_was_seen_on_the_real_program() {
    let pairs = |texts: Vec<String>, model: &str| {
        let mut out: BTreeSet<(String, &'static str)> = BTreeSet::new();
        for text in texts {
            if let Some(s) = read(&text, model) {
                let run = run(&s).unwrap();
                for check in failing(&run) {
                    let trials = known(&run, s.version, check);
                    out.extend(trials.into_iter().map(|t| (check.to_string(), t)));
                }
            }
        }
        out
    };
    for model in PINS {
        let named = pairs(committed_scenarios().into_values().collect(), model);
        let seen = pairs(seen_on_the_real_program(), model);
        let missing: Vec<_> = named.difference(&seen).collect();
        assert!(missing.is_empty(), "{model}: {missing:?}");
    }
}

/// The harness writes one file with all runs of a scenario and an engine. A campaign reads one file for each run, which
/// names the program that ran. This changes no result: it copies each run, says which one it is, and adds the digests and
/// what `found.txt` says of a run that is inconclusive.
fn one_run_each(
    text: &str,
    reasons: &dyn Fn(i128) -> Vec<String>,
    digests: [&str; 2],
) -> Vec<(i128, String)> {
    let whole = Json::parse(text).unwrap();
    let Json::Object(fields) = &whole else {
        panic!("not an observation")
    };
    let runs = whole.get("runs").and_then(Json::as_array).unwrap();
    let one = |run: &Json| {
        let number = run.get("run").and_then(Json::as_int).unwrap();
        let mut fields = fields.clone();
        for (key, value) in &mut fields {
            match (key.as_str(), &mut *value) {
                ("name", Json::Str(name)) => *name = format!("{name}-{number}"),
                ("runs", _) => *value = Json::Array(vec![run.clone()]),
                ("volatile", Json::Object(v)) => {
                    let reasons = reasons(number);
                    let ended = if reasons.is_empty() {
                        "success"
                    } else {
                        "inconclusive"
                    };
                    v.push(("harness_run".into(), Json::int(number as i64)));
                    v.push(("run_status".into(), Json::str(ended)));
                    let reasons = reasons.into_iter().map(Json::str).collect();
                    v.push(("inconclusive_because".into(), Json::Array(reasons)));
                    let digests = ["binary_sha256", "archive_sha256"].into_iter().zip(digests);
                    let digests = digests.map(|(k, d)| (k.to_string(), Json::str(d)));
                    v.push(("binary".into(), Json::Object(digests.collect())));
                }
                _ => {}
            }
        }
        (number, Json::Object(fields).pretty() + "\n")
    };
    runs.iter().map(one).collect()
}

/// One file with a good and an inconclusive run becomes two that `observation-check` reads, and nothing in them changes.
#[test]
fn an_observation_is_split_without_a_change() {
    let run = |n: i64| {
        format!(
            r#"{{"measurements":{{"device_calls":{}}},"outcome":"1:{n}","properties":{{"k1-same-result":"pass"}},"run":{n}}}"#,
            n * 10
        )
    };
    let text = format!(
        r#"{{"schema":"chronos-observation/1","evidence_class":"implementation test (Constellation, local host)",
        "name":"s-late","system":{{"name":"constellation","revision":"{}"}},"harness":{{"name":"fault-schedule","revision":"{}"}},
        "scenario":{{"file":"s.json","sha256":"{}"}},"time_mapping":"none","injected":[],"runs":[{},{}],
        "volatile":{{"engine":"late"}}}}"#,
        "a".repeat(40),
        "b".repeat(40),
        "c".repeat(64),
        run(1),
        run(2)
    );
    let reasons = |n: i128| match n {
        2 => vec!["a line is missing".to_string()],
        _ => Vec::new(),
    };
    let (program, archive) = ("d".repeat(64), "e".repeat(64));
    let parts = one_run_each(&text, &reasons, [&program, &archive]);
    assert_eq!(parts.len(), 2);
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("split");
    std::fs::create_dir_all(&folder).unwrap();
    for ((number, part), n) in parts.iter().zip([1, 2]) {
        assert_eq!(*number, i128::from(n));
        let file = folder.join(format!("run-{n}.json"));
        std::fs::write(&file, part).unwrap();
        let checked = chronos(&["observation-check", file.to_str().unwrap()]);
        assert!(checked.status.success(), "{checked:?}");
        let part = Json::parse(part).unwrap();
        assert_eq!(
            part.get("name").and_then(Json::as_str),
            Some(format!("s-late-{n}").as_str())
        );
        let runs = part.get("runs").and_then(Json::as_array).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].compact(), Json::parse(&run(n)).unwrap().compact());
        let volatile = part.get("volatile").unwrap();
        let ended = if n == 1 { "success" } else { "inconclusive" };
        assert_eq!(
            volatile.get("run_status").and_then(Json::as_str),
            Some(ended)
        );
        let binary = volatile.get("binary").unwrap();
        assert_eq!(
            binary.get("binary_sha256").and_then(Json::as_str),
            Some(program.as_str())
        );
        for key in [
            "scenario",
            "system",
            "harness",
            "injected",
            "evidence_class",
        ] {
            assert_eq!(part.get(key), Json::parse(&text).unwrap().get(key), "{key}");
        }
    }
}

/// `OBSERVED` is what `fault-schedule run --out` made, `PROGRAM` the program that ran, `ARCHIVE` the archive of its source,
/// and `TO` the folder for the campaign. Each engine gets a folder there.
#[test]
#[ignore = "splits the harness's files for `chronos campaign`"]
fn split_the_observations() {
    let path = |name: &str| PathBuf::from(std::env::var(name).unwrap());
    let digest = |name: &str| {
        let bytes = std::fs::read(path(name)).unwrap();
        chronos::digest::sha256::hex_digest(&bytes)
    };
    let (program, archive) = (digest("PROGRAM"), digest("ARCHIVE"));
    let observed = path("OBSERVED");
    for entry in std::fs::read_dir(observed.join("observations")).unwrap() {
        let file = entry.unwrap().path();
        let title = file.file_stem().unwrap().to_str().unwrap().to_string();
        let (name, engine) = title.rsplit_once('-').unwrap();
        let reasons = |number: i128| -> Vec<String> {
            let found = observed.join(format!("runs/{title}/{number}/found.txt"));
            let found = std::fs::read_to_string(found).unwrap();
            let lines = found.lines();
            lines
                .filter_map(|l| l.strip_prefix("inconclusive: "))
                .map(str::to_string)
                .collect()
        };
        let text = std::fs::read_to_string(&file).unwrap();
        let folder = path("TO").join(engine).join(name);
        std::fs::create_dir_all(&folder).unwrap();
        for (number, text) in one_run_each(&text, &reasons, [&program, &archive]) {
            let file = folder.join(format!("run-{number}.json"));
            assert!(!file.exists(), "{} is there already", file.display());
            std::fs::write(file, text).unwrap();
        }
    }
}

/// Each campaign file is read, with every scenario and prediction it names, and has no run yet to compare.
#[test]
fn the_four_campaigns_are_whole() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("constellation-campaigns");
    let nothing = out.join("nothing");
    for engine in ["late", "cpu", "program"] {
        std::fs::create_dir_all(nothing.join(engine)).unwrap();
    }
    let outside = |text: &str| {
        let s = read(text, PINS[1]).unwrap();
        matches!(s.workload[0].line, Command::Task { .. })
            && s.faults
                .iter()
                .all(|f| !matches!(f.what, What::Device { .. } | What::Hang { .. }))
    };
    let all = committed_scenarios();
    for (model, runs, of_the_program) in PINS
        .into_iter()
        .zip([(4560, 170), (4920, 240)])
        .map(|(m, (a, b))| (m, a, b))
    {
        for (file, runs) in [
            (model.to_string(), runs),
            (format!("{model}-program"), of_the_program),
        ] {
            let path = format!("rust/campaigns/{file}.json");
            let folder = out.join(&file);
            let run = chronos(&[
                "campaign",
                &path,
                nothing.to_str().unwrap(),
                folder.to_str().unwrap(),
            ]);
            let said = String::from_utf8(run.stdout).unwrap();
            let wanted =
                format!("incomplete: 0 of {runs} runs compared, {runs} gaps, 0 discrepancies");
            assert!(said.contains(&wanted), "{file}: {said} {:?}", run.stderr);
            let campaign = Json::parse(&text_of(&path)).unwrap();
            let named = campaign.get("scenarios").and_then(Json::as_array).unwrap();
            let named = named
                .iter()
                .map(|s| s.get("name").and_then(Json::as_str).unwrap());
            let fits = all.iter().filter(|(_, text)| {
                read(text, model).is_some() && (!file.ends_with("-program") || outside(text))
            });
            assert!(named.eq(fits.map(|(name, _)| name.as_str())), "{file}");
        }
    }
}

/// Runs `chronos campaign` on what was recorded in K4. The harness's files are split again; the digests of the programs
/// that ran are taken from the campaign file, because the programs are not here. No run was inconclusive.
#[test]
fn the_runs_are_as_recorded() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("constellation-runs");
    let _ = std::fs::remove_dir_all(&out);
    let mut failures = Vec::new();
    for (model, engines, runs, failed) in [
        (PINS[0].to_string(), &["late", "cpu"][..], 4560, 8560),
        (format!("{}-program", PINS[0]), &["program"], 170, 100),
        (PINS[1].to_string(), &["late", "cpu"], 4920, 140),
        (format!("{}-program", PINS[1]), &["program"], 240, 0),
    ] {
        let path = format!("rust/campaigns/{model}.json");
        let campaign = Json::parse(&text_of(&path)).unwrap();
        let platforms = campaign
            .get("platforms")
            .and_then(Json::as_array)
            .unwrap()
            .to_vec();
        let kept = model.strip_prefix("constellation-exec-").unwrap();
        let commit = kept.trim_end_matches("-program");
        let observed = out.join(kept).join("observed");
        for (engine, platform) in engines.iter().zip(&platforms) {
            let digest = |key| platform.get(key).and_then(Json::as_str).unwrap();
            let digests = [digest("binary_sha256"), digest("archive_sha256")];
            for entry in
                std::fs::read_dir(root().join(format!("{RUNS}/observations/{commit}-{engine}")))
                    .unwrap()
            {
                let file = entry.unwrap().path();
                let title = file.file_stem().unwrap().to_str().unwrap().to_string();
                let name = title.strip_suffix(&format!("-{engine}")).unwrap();
                let folder = observed.join(engine).join(name);
                std::fs::create_dir_all(&folder).unwrap();
                let text = std::fs::read_to_string(&file).unwrap();
                for (number, text) in one_run_each(&text, &|_| Vec::new(), digests) {
                    std::fs::write(folder.join(format!("run-{number}.json")), text).unwrap();
                }
            }
        }
        let folder = out.join(kept).join("result");
        let done = chronos(&[
            "campaign",
            &path,
            observed.to_str().unwrap(),
            folder.to_str().unwrap(),
        ]);
        let said = String::from_utf8(done.stdout).unwrap();
        assert_eq!(done.status.code(), Some(0), "{model}: {said}");
        let all = format!("agrees: {runs} of {runs} runs compared, 0 gaps, 0 discrepancies");
        assert_eq!(said.lines().last(), Some(all.as_str()), "{model}");
        let made = std::fs::read_to_string(folder.join(format!("{model}-campaign.json"))).unwrap();
        let recorded = text_of(&format!("{RUNS}/results/{kept}.json"));
        assert!(
            made == recorded,
            "{model}: another result than the recorded one"
        );
        let table = std::fs::read_to_string(folder.join(format!("{model}-verdicts.csv"))).unwrap();
        failures.push(table.lines().filter(|l| l.contains(",fail,")).count() == failed);
    }
    assert_eq!(failures, [true; 4]);
}

/// What a device was asked and what it answered. Buffers and tickets are numbered by their first use, because the model
/// numbers them for all devices together and the harness for each. Frees that follow each other are one entry, sorted
/// and without the buffer: their order is that of a hash map (ADR-0075).
#[derive(Default)]
struct Calls {
    all: Vec<String>,
    frees: Vec<String>,
    names: BTreeMap<String, usize>,
    counted: BTreeMap<String, usize>,
}

impl Calls {
    fn other(&mut self, what: String) {
        if !self.frees.is_empty() {
            self.frees.sort();
            let frees = std::mem::take(&mut self.frees).join(" ");
            self.all.push(format!("free {frees}"));
        }
        self.all.push(what);
    }

    fn command(&mut self, number: &str, is_a_task: bool) {
        self.other(format!("command {number}"));
        // A task is a program of its own, and the harness begins to count again.
        if is_a_task {
            self.names.clear();
        }
    }

    fn new_name(&mut self, device: &str, name: &str) -> usize {
        let kind = format!("{device} {}", &name[..1]);
        let number = self.counted.entry(kind).or_default();
        *number += 1;
        self.names.insert(format!("{device} {name}"), *number);
        *number
    }

    /// `ids`: for `submit` the ticket, what it makes, its inputs and its output, else the buffer or the ticket.
    fn call(&mut self, device: &str, call: &str, ids: &[&str], answer: &str) {
        if call == "free" {
            return self.frees.push(format!("{device}:{answer}"));
        }
        let known = |all: &Self, name: &str| {
            let number = all.names.get(&format!("{device} {name}"));
            let number = number.unwrap_or_else(|| panic!("{device} {call} {ids:?}: {name}?"));
            number.to_string()
        };
        let words = match (call, ids) {
            ("reserve", [buffer]) if answer == "ok" => {
                vec![self.new_name(device, buffer).to_string()]
            }
            ("reserve", _) => Vec::new(),
            ("submit", [ticket, makes, inputs, output]) => {
                let mut words = vec![makes.to_string()];
                words.extend(inputs.split('+').map(|b| known(self, b)));
                words.push(known(self, output));
                if answer == "ok" {
                    words.push(self.new_name(device, ticket).to_string());
                }
                words
            }
            (_, [name]) => vec![known(self, name)],
            other => panic!("{other:?}"),
        };
        self.other(format!("{device} {call} {} {answer}", words.join(" ")));
    }

    fn done(mut self) -> Vec<String> {
        self.other("end".into());
        self.all
    }
}

fn calls_of_the_model(run: &ExecRun) -> Vec<String> {
    let mut calls = Calls::default();
    for note in notes(run) {
        let text = note.to_string();
        let (kind, body) = text.split_once('[').unwrap();
        let body = body.strip_suffix(']').unwrap();
        let value = |key: &str| {
            body.split(", ")
                .find_map(|part| part.strip_prefix(key)?.strip_prefix('='))
                .unwrap_or("none")
        };
        match kind {
            "Started" => calls.command(value("command"), value("line").starts_with("task")),
            "Planned" => calls.other("plan".into()),
            // Giving up a calculation asks the device nothing; both sides only write it down.
            "Called" if value("call") != "abandon" => {
                let (ticket, buffer) = (value("ticket"), value("buffer"));
                let answer = value("answer").trim_start_matches("refused:");
                let ids = match value("call") {
                    "submit" => vec![ticket, value("makes"), value("inputs"), value("output")],
                    "wait" => vec![ticket],
                    _ => vec![buffer],
                };
                calls.call(value("device"), value("call"), &ids, answer);
            }
            _ => {}
        }
    }
    calls.done()
}

fn calls_of_the_program(log: &str) -> Vec<String> {
    let mut calls = Calls::default();
    for line in log.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let word = |at: usize| words[at].split(':').next().unwrap().to_string();
        let place = |what: &str| words.iter().position(|w| *w == what);
        match words[0] {
            "command" => calls.command(words[1], words[2] == "task"),
            "plan" => calls.other("plan".into()),
            "call" if words[2] != "abandon" => {
                let answer = match (place("refused"), place("failed")) {
                    (Some(at), _) => word(at + 1),
                    (_, Some(at)) => format!("failed:{}", word(at + 1)),
                    _ => "ok".into(),
                };
                let ids = if words[2] == "submit" {
                    &words[3..7]
                } else {
                    &words[3..4]
                };
                calls.call(words[1], words[2], ids, &answer);
            }
            _ => {}
        }
    }
    calls.done()
}

/// More than the campaign asks: every call to every device is the model's, in the first of the ten runs.
#[test]
fn the_real_executor_makes_the_calls_of_the_model() {
    let (mut compared, mut others) = (0, 0);
    for (name, text) in committed_scenarios() {
        let mut both = Vec::new();
        for model in PINS {
            let Some(s) = read(&text, model) else {
                continue;
            };
            let wanted = calls_of_the_model(&run(&s).unwrap());
            for engine in ["late", "cpu"] {
                let file = format!("{RUNS}/calls/{}-{engine}/{name}.txt", pin(model));
                let seen = calls_of_the_program(&text_of(&file));
                assert_eq!(seen, wanted, "{file}");
                compared += 1;
            }
            both.push(wanted);
        }
        others += usize::from(both.len() == 2 && both[0] != both[1]);
    }
    // The control: the two commits do not make the same calls, so the comparison can fail.
    assert_eq!((compared, others), (948, 147));
}

/// K5: the failures of the campaign, as small as they can be. Their predictions were committed before they ran.
#[test]
fn the_small_failures_are_as_recorded() {
    let small = "rust/differential/constellation-exec-small";
    let data = "docs/06-experiments/data/exp-0112";
    let mut names: Vec<String> = std::fs::read_dir(root().join(small))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .map(|name| name.strip_suffix(".json").unwrap().to_string())
        .collect();
    names.sort();
    assert_eq!(names.len(), 9);
    for model in PINS {
        let commit = pin(model);
        let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("constellation-{commit}"));
        std::fs::create_dir_all(&out).unwrap();
        let folder = out.to_str().unwrap();
        for name in &names {
            let scenario = format!("{small}/{name}.json");
            let ran = run(&read(&text_of(&scenario), model).unwrap()).unwrap();
            let still = name == "small-freed-while-older-work-is-out";
            assert_eq!(
                failing(&ran).is_empty(),
                model == PINS[1] && !still,
                "{name}"
            );
            let prediction = format!("{data}/predictions/{commit}/{name}-prediction.json");
            let of = format!("model={model}");
            let done = chronos(&["predict", &scenario, folder, "runs=10", &of]);
            assert!(done.status.success(), "{name}: {done:?}");
            let made = std::fs::read_to_string(out.join(format!("{name}-prediction.json")));
            assert_eq!(made.unwrap(), text_of(&prediction), "{name} at {commit}");
            for engine in ["late", "cpu"] {
                let runs = format!("{data}/observations/{commit}-{engine}/{name}-{engine}.json");
                let done = chronos(&["compare", &prediction, &runs, folder]);
                assert!(done.status.success(), "{name} at {commit}: {done:?}");
                let file = format!("{name}-differential.json");
                let made = std::fs::read_to_string(out.join(&file)).unwrap();
                let kept = format!("{data}/differentials/{commit}-{engine}/{file}");
                assert_eq!(made, text_of(&kept), "{name} at {commit}");
                let log = format!("{data}/calls/{commit}-{engine}/{name}.txt");
                assert_eq!(
                    calls_of_the_program(&text_of(&log)),
                    calls_of_the_model(&ran),
                    "{log}"
                );
            }
        }
    }
}
