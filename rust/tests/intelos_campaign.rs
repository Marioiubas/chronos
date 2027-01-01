//! ADR-0076 W3: the scenarios of the IntelligenceOS campaign, and the rule that chose them. They are committed with their
//! predictions before any of them runs on the real program, so neither may change afterwards.

use chronos::differential::Prediction;
use chronos::digest::sha256;
use chronos::evidence::Json;
use chronos::exploration::{Point, Space};
use chronos::intelos::ledger::{Detail, Record, EVALUATION, NEURALSURGEON, TRAINING};
use chronos::intelos::outcome::outcome;
use chronos::intelos::scenario::{run, ControlRun, ControlScenario, What};
use chronos::intelos::{
    Answer, Change, Choice, Claim, Command, Note, Status, Step, CLOCK_SKEW, MISSED_REFRESHES,
    REFRESH,
};
use chronos::network::TraceEvent;
use chronos::scenario::report::Classified;
use chronos::simulation::SplitMix64;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

const DATA: &str = "docs/06-experiments/data/exp-0117";
const SCENARIOS: &str = "rust/differential/intelos-control";
/// The newest commit comes last.
const PINS: [&str; 2] = ["intelos-control-209ae9f+m3", "intelos-control-f9a021b+m3"];
/// Each group is the spaces whose names begin with it.
const GROUPS: [&str; 13] = [
    "three",
    "chains",
    "fine-tunes",
    "gates",
    "gates-in-time",
    "clock",
    "ledger",
    "moments",
    "gateway",
    "api",
    "rules",
    "limits",
    "no-faults",
];
const ORDER_SEED: i64 = 20_270_101;
const ORDER_KEY: i64 = 76;
/// How many different runs `tried-before.txt` has.
const EARLIER: usize = 9687;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn text_of(file: &str) -> String {
    std::fs::read_to_string(root().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The same file under another commit's model. `None` if that commit has no such step.
fn read(text: &str, model: &str) -> Option<ControlScenario> {
    let mut json = Json::parse(text).unwrap();
    let Json::Object(fields) = &mut json else {
        panic!("not an object")
    };
    for (key, value) in fields {
        if key == "model" {
            *value = Json::str(model);
        }
    }
    ControlScenario::from_json(&json).ok()
}

fn notes(run: &ControlRun) -> impl Iterator<Item = (i64, &Note)> {
    run.network.trace().iter().filter_map(|event| match event {
        TraceEvent::Observed(time, _, note) => Some((time.ticks() as i64, note)),
        _ => None,
    })
}

fn measured(run: &ControlRun, name: &str) -> i64 {
    match run.report.extra.as_ref().unwrap().measurements.get(name) {
        Some(Json::Int(i)) => *i as i64,
        other => panic!("{name}: {other:?}"),
    }
}

fn short(id: &str) -> &str {
    id.split('-').next().unwrap()
}

fn failing(run: &ControlRun) -> Vec<&str> {
    let failing = run.report.checks.iter().filter(|c| c.status() == "fail");
    failing.map(|c| short(c.id)).collect()
}

/// The message of a violation, without its numbers and the names of models and weights.
fn words_of(message: &str) -> String {
    let text = message.split_once(": ").map_or(message, |m| m.1);
    let digits = |c: char| c.is_ascii_digit();
    let mut out: Vec<String> = Vec::new();
    for word in text.split(' ') {
        let number = word.trim_start_matches('#').starts_with(digits);
        let name = out.last().is_some_and(|w| w == "of" || w == "weights") && word != "the";
        out.push(
            if number {
                "N"
            } else if name {
                "X"
            } else {
                word
            }
            .to_string(),
        );
    }
    out.join(" ")
}

fn spaces_of(group: &str) -> Vec<String> {
    let folder = std::fs::read_dir(root().join(format!("{DATA}/spaces"))).unwrap();
    let names = folder.map(|e| e.unwrap().file_name().into_string().unwrap());
    let stem = |n: String| {
        n.strip_prefix("intelos-")?
            .strip_suffix(".json")
            .map(str::to_string)
    };
    let mine = |n: &String| {
        let longest = GROUPS
            .iter()
            .filter(|g| n == *g || n.starts_with(&format!("{g}-")));
        longest.max_by_key(|g| g.len()) == Some(&group)
    };
    let mut all: Vec<String> = names.filter_map(stem).filter(mine).collect();
    all.sort();
    all
}

/// A command, as far as the trace has told of it.
#[derive(Clone)]
struct Now {
    line: Command,
    /// The last step that it has done.
    after: &'static str,
    /// What has happened to others since its look at the evaluations.
    attempts: i64,
}

/// What something that happens beside a deployment, a gate or a request is to it.
fn beside(record: &Record, line: &Command) -> Option<String> {
    let model = match line {
        Command::Deploy { model, .. } | Command::Promote { model, .. } => {
            Some(format!("t/{model}"))
        }
        _ => None,
    };
    let status = record.status.map_or("", Status::word);
    let whose = match (&model, record.kind) {
        (Some(model), EVALUATION) if *model != record.subject => " of another model",
        _ => "",
    };
    match &record.detail {
        Detail::Evaluation { .. } => Some(format!("an evaluation{whose} with {status}")),
        Detail::Deployment(_) => Some("a deployment".into()),
        Detail::Training { .. } => Some(format!("a training with {status}")),
        Detail::Approval(_) => Some("an approval".into()),
        // It comes with the training that it is about.
        Detail::Evidence if record.source == NEURALSURGEON => None,
        Detail::Evidence => {
            let what = if record.claim == Claim::No {
                "a report"
            } else {
                "a simulation"
            };
            Some(format!("{what} with {status}"))
        }
        Detail::Request { .. } => None,
    }
}

/// How a gate is asked, and what there was for it.
fn asked(requires: &[String]) -> &'static str {
    match requires.first() {
        None => "a gate without requirements",
        Some(r) if r.starts_with("chronos") && r.contains('/') => "a gate on one simulation",
        Some(r) if r.starts_with("chronos") => "a gate on all simulations",
        Some(r) if r.contains('/') => "a gate on one subject",
        Some(_) => "a gate on a source",
    }
}

/// What happens in a run, in words that other schedules can share.
fn features(
    group: &str,
    labels: &[String],
    s: &ControlScenario,
    run: &ControlRun,
) -> BTreeSet<String> {
    let mut out = BTreeSet::from([labels
        .last()
        .unwrap()
        .split('=')
        .next_back()
        .unwrap()
        .to_string()]);
    let timed = matches!(group, "clock" | "gates-in-time" | "gateway");
    let mut active: BTreeMap<u64, Now> = BTreeMap::new();
    let mut records: Vec<Record> = Vec::new();
    let (mut readable, mut writable) = (true, true);
    let mut refreshed = 0;
    let mut in_trouble: Option<&'static str> = None;
    let mut ahead = 0;
    let faults = &s.faults;
    let lasting = group == "ledger" || group == "moments" || group == "gates-in-time";
    for (tick, note) in notes(run) {
        // Something that is not this command's own doing, between two of its steps.
        let mut happens = |active: &BTreeMap<u64, Now>,
                           by: Option<u64>,
                           what: &dyn Fn(&Now) -> Option<String>| {
            for (command, now) in active {
                let judges = matches!(
                    now.line,
                    Command::Deploy { .. }
                        | Command::Promote { .. }
                        | Command::Rollback { .. }
                        | Command::Gate { .. }
                        | Command::Ask { .. }
                );
                if judges && Some(*command) != by && now.after != "its start" {
                    if let Some(what) = what(now) {
                        let fine = group == "three" || group == "clock" && !what.contains("far");
                        let when = if fine {
                            format!("after {} of", now.after)
                        } else {
                            phase(now.after).to_string()
                        };
                        out.insert(format!("{what} {when} {}", now.line.word()));
                    }
                }
            }
        };
        match note {
            Note::Started {
                line: Command::Change(change),
                ..
            } => {
                let what = match change {
                    Change::Config(_) => "a new configuration",
                    Change::Data(_) => "other data",
                    Change::Project { .. } => "a project that moves",
                };
                happens(&active, None, &|_| Some(what.into()));
            }
            Note::Started { command, line } => {
                active.insert(
                    *command,
                    Now {
                        line: line.clone(),
                        after: "its start",
                        attempts: 1,
                    },
                );
            }
            Note::Configured { command, .. } => step(&mut active, *command, "read-config"),
            Note::Checked { command, .. } => step(&mut active, *command, "run-check"),
            Note::Read {
                command, step: at, ..
            } => {
                step(&mut active, *command, at.word());
                let judged = active.get(command).map(|now| &now.line);
                let (
                    Some(Command::Deploy { model, .. } | Command::Promote { model, .. }),
                    Step::ReadApproval,
                ) = (judged, at)
                else {
                    continue;
                };
                // How far the evaluation is from a limit, when it is looked at.
                let subject = format!("t/{model}");
                let newest = records
                    .iter()
                    .rev()
                    .find(|r| r.kind == EVALUATION && r.subject == subject);
                let Some(old) = newest.map(|r| tick + ahead - r.at) else {
                    continue;
                };
                for (limit, what) in [
                    (s.config.max_age, "as old as it may be"),
                    (Some(-CLOCK_SKEW), "as far ahead as it may be"),
                ] {
                    if let Some(by) = limit.map(|l| old - l).filter(|by| by.abs() < 2) {
                        out.insert(format!("an evaluation is {what}, and {by} ticks more"));
                    }
                }
            }
            Note::Failed { command, step: at } => {
                let why = if readable { "unwritable" } else { "unreadable" };
                in_trouble = Some(why);
                if lasting {
                    let word = active.get(command).map_or("nothing", |n| n.line.word());
                    out.insert(format!("{why} at {at} of {word}"));
                }
            }
            Note::Appended { command, record } => {
                if group != "ledger" && group != "moments" {
                    happens(&active, Some(*command), &|now| beside(record, &now.line));
                }
                records.push(record.clone());
                step(&mut active, *command, "append");
            }
            Note::Again { command, attempt } => {
                if let Some(now) = active.get_mut(command) {
                    now.attempts += 1;
                    now.after = "its start";
                }
                let _ = attempt;
            }
            Note::Refreshed { .. } => {
                if group == "limits" && (50..56).contains(&(tick - refreshed)) {
                    out.insert(format!(
                        "new evidence {} ticks after the last",
                        tick - refreshed
                    ));
                }
                refreshed = tick;
            }
            Note::Routed {
                command,
                choice,
                looked,
                refreshed,
                ..
            } => {
                step(&mut active, *command, "route");
                let old = looked - refreshed;
                let missed = old / REFRESH;
                if group == "limits"
                    && (old % REFRESH < 2 || old % REFRESH > REFRESH - 3)
                    && old > 2
                {
                    out.insert(format!("a request on evidence of {old} ticks"));
                }
                if missed > 0 {
                    let what = if matches!(choice, Choice::Nothing) {
                        "nothing may answer"
                    } else {
                        "a model may answer"
                    };
                    out.insert(format!("{what} on evidence of {missed} missed refreshes"));
                }
            }
            Note::Sent { command, .. } => step(&mut active, *command, "send"),
            Note::Said {
                command, answer, ..
            } => {
                let Some(now) = active.remove(command) else {
                    continue;
                };
                let word = now.line.word();
                let answer = match answer {
                    Answer::Recorded(_, Some(status)) => format!("recorded {status}"),
                    Answer::Served(_) => "served".into(),
                    other => other.to_string(),
                };
                if let Command::Gate { requires } = &now.line {
                    let of = |simulation: bool| {
                        let mut newest: BTreeMap<(&str, &str), &Record> = BTreeMap::new();
                        for r in records
                            .iter()
                            .filter(|r| r.status.is_some() && (r.claim != Claim::No) == simulation)
                        {
                            newest.insert((&r.source, &r.subject), r);
                        }
                        let worst = newest.values().filter_map(|r| r.status).max();
                        worst.map_or("none", Status::word)
                    };
                    if group == "gates" {
                        out.insert(format!(
                            "{} says {answer}; others: {}, simulations: {}",
                            asked(requires),
                            of(false),
                            of(true)
                        ));
                    }
                }
                if now.attempts > 1 {
                    out.insert(format!(
                        "{word} looks {} times and answers {answer}",
                        now.attempts
                    ));
                }
                let when = match (readable, writable, in_trouble) {
                    _ if group == "moments" || group == "gates-in-time" => "",
                    (false, _, _) => " while the ledger is unreadable",
                    (_, false, _) => " while the ledger is unwritable",
                    (_, _, Some(_)) => " after the ledger failed",
                    _ => "",
                };
                if group == "rules" {
                    out.insert(format!(
                        "{}: {command} answers {answer}",
                        labels.last().unwrap()
                    ));
                }
                out.insert(format!("{word} answers {answer}{when}"));
            }
            Note::Killed { commands, gateway } => {
                if commands.len() > 1 {
                    out.insert(format!("{} commands are killed at once", commands.len()));
                }
                if *gateway {
                    out.insert("the gateway is killed".into());
                }
                for c in commands {
                    active.remove(c);
                }
            }
            Note::Struck { fault } => match faults[*fault - 1].what {
                What::Kill(p) | What::Pause(p, _) => {
                    let kind = if matches!(faults[*fault - 1].what, What::Kill(_)) {
                        "killed"
                    } else {
                        "held"
                    };
                    let word = s.workload[p.command as usize - 1].line.word();
                    let others = active.keys().filter(|c| **c != p.command).count();
                    let others = match (group, others) {
                        ("three", 0) => " alone",
                        ("three", 1) => " beside one",
                        ("three", _) => " beside two",
                        _ => "",
                    };
                    let chain = matches!(group, "chains" | "fine-tunes");
                    let at = match chain && kind == "held" {
                        true => format!("held {}", phase_before(p.before)),
                        false => format!("{kind} before {} of", p.before),
                    };
                    out.insert(format!("{at} {word}{others}"));
                }
                _ => {}
            },
            Note::Ledger {
                readable: r,
                writable: w,
            } => {
                (readable, writable) = (*r, *w);
            }
            Note::Clock { ahead: now } => {
                let by = now - ahead;
                ahead = *now;
                if timed {
                    let far = if by.abs() > CLOCK_SKEW { "far " } else { "" };
                    let way = if by < 0 { "back" } else { "forward" };
                    happens(&active, None, &|_| {
                        Some(format!("the clock is set {far}{way}"))
                    });
                    out.insert(format!("the clock is set {far}{way}"));
                }
            }
            Note::Kept { .. } => {}
        }
    }
    out
}

/// Where a program is in its work, if the step itself does not matter.
fn phase(after: &str) -> &'static str {
    match after {
        "read-config" | "run-check" => "before the look of",
        "append" | "send" => "after the record or the answer of",
        _ => "during the look of",
    }
}

fn phase_before(step: Step) -> &'static str {
    match step {
        Step::Enter | Step::ReadConfig | Step::RunCheck | Step::Open => "before the look of",
        Step::Append => "between the look and the record of",
        Step::Say => "after the record of",
        _ => "during the look of",
    }
}

fn step(active: &mut BTreeMap<u64, Now>, command: u64, step: &'static str) {
    if let Some(now) = active.get_mut(&command) {
        now.after = step;
    }
}

/// Whether the harness can carry this run out. Its README says what it cannot: two requests in the gateway at once, a
/// fault in a request that no gateway has taken, a fault before a write of a request while the evidence is due to be
/// read again or cannot be read, and two models that are each called better than the other.
fn the_harness_can(s: &ControlScenario, run: &ControlRun) -> bool {
    let better: BTreeSet<&str> = s
        .workload
        .iter()
        .filter_map(|w| match &w.line {
            Command::Promote {
                model,
                better: true,
                ..
            } => Some(model.as_str()),
            _ => None,
        })
        .collect();
    if better.len() > 1 {
        return false;
    }
    let named: BTreeSet<u64> = s
        .faults
        .iter()
        .filter_map(|f| match f.what {
            What::Kill(p) | What::Pause(p, _) => Some(p.command),
            _ => None,
        })
        .collect();
    let (mut asking, mut starting, mut up) = (None, None, false);
    let (mut readable, mut refreshed) = (true, 0);
    for (tick, note) in notes(run) {
        match note {
            Note::Started {
                command,
                line: Command::Ask { .. },
            } => {
                if asking.is_some() || starting.is_some() {
                    return false;
                }
                asking = Some(*command);
            }
            Note::Started {
                command,
                line: Command::Serve,
            } => {
                if up || starting.is_some() || asking.is_some() {
                    return false;
                }
                starting = Some(*command);
            }
            Note::Said {
                command, answer, ..
            } => {
                if *answer == Answer::Unreachable && named.contains(command) {
                    return false;
                }
                if starting == Some(*command) {
                    starting = None;
                    up = *answer == Answer::Serving;
                }
                if asking == Some(*command) {
                    asking = None;
                }
            }
            Note::Killed { commands, gateway } => {
                let gone = |c: Option<u64>| c.filter(|c| !commands.contains(c));
                (asking, starting) = (gone(asking), gone(starting));
                up &= !gateway;
            }
            Note::Refreshed { .. } => refreshed = tick,
            Note::Ledger { readable: now, .. } => readable = *now,
            Note::Struck { fault } => {
                if let What::Kill(p) | What::Pause(p, _) = s.faults[*fault - 1].what {
                    let writes = matches!(p.before, Step::WriteDecision | Step::WriteOutcome);
                    if writes && (!readable || tick + 5 >= refreshed + REFRESH) {
                        return false;
                    }
                }
            }
            _ => {}
        }
    }
    true
}

/// The form of a violation: its words without numbers and models.
fn form(check: &str, message: &str) -> String {
    format!("{check} {}", words_of(message))
}

/// The number behind this word in a message.
fn number_after(message: &str, word: &str) -> u64 {
    let rest = message
        .split_once(word)
        .unwrap_or_else(|| panic!("{message}"))
        .1;
    let digits = rest.split(|c: char| !c.is_ascii_digit()).next().unwrap();
    digits.parse().unwrap()
}

/// Whether the model of this deployment was trained again after its command had looked. Then the check that T1 misses
/// would have seen nothing, and what is missing is a new decision (T5).
fn trained_meanwhile(run: &ControlRun, message: &str) -> bool {
    let seq = number_after(message, "deployment #");
    let all: Vec<&Note> = notes(run).map(|(_, note)| note).collect();
    let recorded = |n: &&Note| matches!(n, Note::Appended { record, .. } if record.seq == seq);
    let place = all.iter().position(recorded).unwrap();
    let Note::Appended { command, record } = all[place] else {
        unreachable!("it was just found")
    };
    let Detail::Deployment(d) = &record.detail else {
        panic!("{message}")
    };
    let subject = format!("t/{}", d.model);
    all[..place]
        .iter()
        .rev()
        .take_while(|n| !matches!(n, Note::Read { command: c, .. } if c == command))
        .any(|n| matches!(n, Note::Appended { record, .. } if record.kind == TRAINING && record.subject == subject))
}

/// Whether the evaluation of this deployment was from the future already when its command looked. If not, the clock was
/// set back after that, and no repair of what it looks for helps: it is the gap.
fn from_the_future_at_the_look(run: &ControlRun, message: &str) -> bool {
    let seq = number_after(message, "deployment #");
    let all: Vec<&Note> = notes(run).map(|(_, note)| note).collect();
    let (place, command, model) = all
        .iter()
        .enumerate()
        .find_map(|(i, n)| match n {
            Note::Appended { command, record } if record.seq == seq => match &record.detail {
                Detail::Deployment(d) => Some((i, command, format!("t/{}", d.model))),
                _ => None,
            },
            _ => None,
        })
        .unwrap();
    // The clock is read right before the evidence is, and last when the approval is read.
    let looked = all[..place]
        .iter()
        .rposition(|n| {
            matches!(n, Note::Read { command: c, step: Step::ReadApproval, .. } if c == command)
        })
        .unwrap();
    let (mut clock, mut at) = (0, None);
    let (mut looked_at, mut ticks) = (0, notes(run).map(|(tick, _)| tick));
    for note in &all[..=looked] {
        looked_at = ticks.next().unwrap();
        match note {
            Note::Clock { ahead } => clock = *ahead,
            Note::Appended { record, .. }
                if record.kind == EVALUATION && record.subject == model =>
            {
                at = Some(record.at);
            }
            _ => {}
        }
    }
    at.is_some_and(|at| at - (looked_at + clock) > CLOCK_SKEW)
}

/// Whether this request went out on evidence that the repaired commit no longer uses.
fn on_old_evidence(run: &ControlRun, message: &str) -> bool {
    let request = number_after(message, "request ");
    notes(run).any(|(_, note)| {
        matches!(note, Note::Routed { command, looked, refreshed, .. }
            if *command == request && looked - refreshed >= REFRESH * MISSED_REFRESHES)
    })
}

/// The earlier trial that showed the same, for each violation of a check. T1 to T10 are ADR-0076's. `gap` is the one that
/// EXP-0114 found: evidence that changes, without a record, between a deployment's look and its record. `documented` is
/// what IntelligenceOS's documents leave open.
fn known(s: &ControlScenario, run: &ControlRun, check: &str) -> BTreeSet<&'static str> {
    let violations = &run
        .report
        .checks
        .iter()
        .find(|c| short(c.id) == check)
        .unwrap()
        .violations;
    let repaired = s.version.repaired();
    let one = |v: &Classified| {
        let says = |text: &str| v.message.contains(text);
        match check {
            "w1" if says("does not pass") && !repaired => "T5",
            // Another record that came between the look and the record, as one that fails does.
            "w1" if says("claims to be a simulation") && !repaired => "T5",
            // It was so when the deployment looked already, or the clock was set back after that.
            "w1" if says("from the future")
                && !repaired
                && from_the_future_at_the_look(run, &v.message) =>
            {
                "T7"
            }
            "w1" if says("nobody can read") && !repaired => "T10",
            // The same approval of another policy that makes `w3` fail.
            "w1" if says("not of the pinned weights") && !repaired => "T5",
            "w1" if says("from the future") || says("is too old") || says("was made with data") => {
                "gap"
            }
            "w2" if !repaired => match trained_meanwhile(run, &v.message) {
                true => "T5",
                false => "T1",
            },
            "w3" if !repaired => "T5",
            // It was sent although nothing could be written. If its evidence was too old as well, either repair stops it.
            "w5" | "w14" if !repaired => match on_old_evidence(run, &v.message) {
                true => "T2 or T3",
                false => "T3",
            },
            "w6" if says("from the future") && !repaired => "T7",
            "w6" if (says("a commit that cannot be checked") || says("nobody can read"))
                && !repaired =>
            {
                "T10"
            }
            "w7" if !repaired => "T4",
            "w8" | "w17" if !repaired => "T6",
            "w12" if !repaired => "T2",
            "w15" if !repaired => "T8",
            "w16" if !repaired => "T9",
            "w13" | "w18" => "documented",
            _ => "new",
        }
    };
    violations.iter().map(one).collect()
}

/// `w1 (T5)`, and `w1 (T5, but not in this form)` if no trial had these words.
fn failures(s: &ControlScenario, run: &ControlRun, seen: &BTreeSet<String>) -> Vec<String> {
    let commit = pin(s.version.model());
    let one = |check: &&str| {
        let causes: Vec<&str> = known(s, run, check).into_iter().collect();
        let violations = &run
            .report
            .checks
            .iter()
            .find(|c| short(c.id) == *check)
            .unwrap()
            .violations;
        let there = violations
            .iter()
            .all(|v| seen.contains(&format!("{commit} {}", form(check, &v.message))));
        let more = if there { "" } else { ", but not in this form" };
        format!("{check} ({}{more})", causes.join(", "))
    };
    failing(run).iter().map(one).collect()
}

fn pin(model: &str) -> &str {
    model.rsplit('-').next().unwrap().trim_end_matches("+m3")
}

/// The commits that have every step that the scenario names.
fn pins_of(text: &str) -> Vec<&'static str> {
    PINS.into_iter()
        .filter(|m| read(text, m).is_some())
        .collect()
}

/// What a description of a run says of the clock: nothing; when it is set; or how old each result is when it is read.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Plain,
    Clock,
    Ages,
}

/// What a scenario does: who takes which step in which order, and what it comes to. Ticks, names of files and faults that
/// change nothing of that are left out, so that an equal run counts once. What it says of the clock depends on `way`.
fn does(text: &str, way: Way) -> String {
    let of = |model| {
        let run = run(&read(text, model).unwrap()).unwrap();
        let (mut clock, mut results) = (vec![(0, 0)], Vec::new());
        let mut word = |tick: i64, note: &Note| match note {
            Note::Started { command, line } => Some(format!("{command}:{line}")),
            Note::Configured { command, .. } => Some(format!("{command} configuration")),
            Note::Checked { command, .. } => Some(format!("{command} check")),
            Note::Read { command, step, .. } => {
                let mut ages = Vec::new();
                if way == Way::Ages && *step == Step::ReadEvaluations {
                    // A program looks at the clock one step before it reads.
                    let ahead = clock.iter().rfind(|c: &&(i64, i64)| c.0 < tick).unwrap().1;
                    ages = results.iter().map(|at| tick - 1 + ahead - at).collect();
                }
                Some(format!("{command} {step} {ages:?}"))
            }
            Note::Failed { command, step } => Some(format!("{command} no {step}")),
            Note::Appended { command, record } => {
                if record.status.is_some() {
                    results.push(record.at);
                }
                Some(format!(
                    "{command} {} {} {}",
                    record.kind,
                    record.subject,
                    record.status.map_or("", Status::word)
                ))
            }
            Note::Again { command, .. } => Some(format!("{command} again")),
            Note::Refreshed { command } => Some(format!("{command} new evidence")),
            Note::Routed {
                command, choice, ..
            } => Some(match choice {
                Choice::Model { model, .. } => format!("{command} to {model}"),
                Choice::Nothing => format!("{command} to nobody"),
                Choice::BadRequest => format!("{command} bad"),
            }),
            Note::Sent { command, .. } => Some(format!("{command} sent")),
            Note::Said {
                command, answer, ..
            } => Some(format!("{command} says {answer}")),
            Note::Killed { commands, .. } => Some(format!("killed {commands:?}")),
            Note::Clock { ahead } => {
                clock.push((tick, *ahead));
                let word = if *ahead < 0 { "behind" } else { "ahead" };
                (way == Way::Clock).then(|| format!("clock {word}"))
            }
            Note::Struck { .. } | Note::Ledger { .. } | Note::Kept { .. } => None,
        };
        let notes: Vec<String> = notes(&run)
            .filter_map(|(tick, note)| word(tick, note))
            .collect();
        notes.join("; ")
    };
    pins_of(text)
        .into_iter()
        .map(of)
        .collect::<Vec<_>>()
        .join(" | ")
}

/// The first 16 digits of its SHA-256, as `tried-before.txt` has them.
fn mark(text: &str, way: Way) -> String {
    sha256::hex_digest(does(text, way).as_bytes())[..16].to_string()
}

/// The marks of a run that was tried, in each way.
fn marks(text: &str) -> [String; 3] {
    [Way::Plain, Way::Clock, Way::Ages].map(|way| mark(text, way))
}

/// The marks by which a scenario is another one. For the schedules that are about a limit, where the clock is set is a
/// part of what they do, and so are the ages that the programs find. Both have to be new.
fn own_marks(text: &str, group: &str) -> Vec<String> {
    match group {
        "limits" => vec![mark(text, Way::Clock), mark(text, Way::Ages)],
        _ => vec![mark(text, Way::Plain)],
    }
}

fn list_of(name: &str) -> BTreeSet<String> {
    let text = text_of(&format!("{DATA}/{name}"));
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

struct Candidate {
    space: String,
    text: String,
    labels: Vec<String>,
    schedule: String,
    features: BTreeSet<String>,
}

/// Every schedule of a space that the harness can carry out and in which each fault strikes at each commit.
fn of_a_space(group: &str, name: &str) -> Vec<Candidate> {
    let space = Space::parse(&text_of(&format!("{DATA}/spaces/intelos-{name}.json"))).unwrap();
    let one = |point: &Point| {
        let text = space.scenario(point).ok()?;
        if read(&text, PINS[1])?.faults.is_empty() != (group == "no-faults") {
            return None;
        }
        let labels = space.labels(point);
        let (mut features, mut classes) = (BTreeSet::new(), Vec::new());
        let mut answers: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for model in pins_of(&text) {
            let s = read(&text, model).unwrap();
            let run = run(&s).unwrap();
            let struck =
                measured(&run, "faults_that_struck") == measured(&run, "faults_in_the_file");
            if !struck || measured(&run, "commands_not_over") != 0 || !the_harness_can(&s, &run) {
                return None;
            }
            classes.push(failing(&run).join("+"));
            for check in &run.report.checks {
                answers
                    .entry(short(check.id))
                    .or_default()
                    .push(check.status());
            }
            if model == PINS[1] {
                features = self::features(group, &labels, &s, &run);
            }
        }
        features.insert(format!("fails {}", classes.join(" / ")));
        // A check that the repairs mend, and one that is put to work at the newest commit alone.
        for (check, answers) in answers
            .iter()
            .filter(|a| a.1.len() == 2 && a.1[0] != a.1[1])
        {
            features.insert(format!("changes {check} {}", answers.join(" / ")));
        }
        Some(Candidate {
            space: name.to_string(),
            schedule: space.schedule(point).unwrap_or("none".into()),
            labels,
            features,
            text,
        })
    };
    space.points().iter().filter_map(one).collect()
}

/// The candidates of every group, in a drawn order.
fn candidates() -> Vec<Vec<Candidate>> {
    let spaces: Vec<(usize, String)> = GROUPS
        .iter()
        .enumerate()
        .flat_map(|(i, g)| spaces_of(g).into_iter().map(move |n| (i, n)))
        .collect();
    let next = AtomicUsize::new(0);
    let mut parts: Vec<(usize, Vec<Candidate>)> = std::thread::scope(|scope| {
        let work = || {
            let mut out = Vec::new();
            while let Some((group, name)) = spaces.get(next.fetch_add(1, Ordering::Relaxed)) {
                let place = spaces.iter().position(|s| s.1 == *name).unwrap();
                out.push((place, of_a_space(GROUPS[*group], name)));
            }
            out
        };
        let threads: Vec<_> = (0..4).map(|_| scope.spawn(work)).collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().unwrap())
            .collect()
    });
    parts.sort_by_key(|p| p.0);
    let mut all: Vec<Vec<Candidate>> = GROUPS.iter().map(|_| Vec::new()).collect();
    for (place, part) in parts {
        all[spaces[place].0].extend(part);
    }
    for list in &mut all {
        let mut random = SplitMix64::stream(ORDER_SEED, &[ORDER_KEY]);
        for i in (1..list.len()).rev() {
            list.swap(i, random.next_bounded(i as i64 + 1).unwrap() as usize);
        }
    }
    all
}

/// What each feature of a group came to: how many schedules have it, and the scenario that was taken for it.
struct Shown {
    group: &'static str,
    feature: String,
    schedules: usize,
    by: String,
}

struct Chosen {
    name: String,
    candidate: Candidate,
    feature: String,
}

/// The rule: one feature after the other, a rarer one first. If no scenario shows it yet, the first schedule in the drawn
/// order that has it is taken, unless an equal run is known or taken already.
fn choose(
    group: &'static str,
    list: Vec<Candidate>,
    taken: &mut BTreeSet<String>,
) -> (Vec<Chosen>, Vec<Shown>) {
    let mut sizes: BTreeMap<String, usize> = BTreeMap::new();
    for f in list.iter().flat_map(|c| &c.features) {
        *sizes.entry(f.clone()).or_default() += 1;
    }
    let mut all: Vec<Option<Candidate>> = list.into_iter().map(Some).collect();
    let mut order: Vec<(usize, String)> = sizes.into_iter().map(|(f, n)| (n, f)).collect();
    order.sort();
    let mut chosen: Vec<Chosen> = Vec::new();
    let mut shown = Vec::new();
    for (schedules, feature) in order {
        let there = chosen
            .iter()
            .find(|c| c.candidate.features.contains(&feature));
        let mut by = there.map(|c| c.name.clone());
        if by.is_none() {
            let fits = |c: &Candidate| {
                c.features.contains(&feature)
                    && own_marks(&c.text, group).iter().all(|m| !taken.contains(m))
            };
            let place = all.iter().position(|c| c.as_ref().is_some_and(fits));
            if let Some(candidate) = place.and_then(|i| all[i].take()) {
                taken.extend(marks(&candidate.text));
                let stem = match group {
                    "no-faults" => format!(
                        "{group}-{}",
                        candidate
                            .labels
                            .last()
                            .unwrap()
                            .split('=')
                            .next_back()
                            .unwrap()
                    ),
                    _ => candidate.space.clone(),
                };
                let free = |n: &usize| !chosen.iter().any(|c| c.name == format!("{stem}-{n}"));
                let name = format!("{stem}-{}", (1..).find(free).unwrap());
                by = Some(name.clone());
                chosen.push(Chosen {
                    name,
                    candidate,
                    feature: feature.clone(),
                });
            }
        }
        shown.push(Shown {
            group,
            feature,
            schedules,
            by: by.unwrap_or("none".into()),
        });
    }
    (chosen, shown)
}

/// A feature in words. All but the checks that fail are what happens at the newest commit.
fn in_full(feature: &str) -> String {
    let of = |checks: &str, model| match checks {
        "" => format!("no check at {}", pin(model)),
        some => format!("{} at {}", some.replace('+', " "), pin(model)),
    };
    if let Some(change) = feature.strip_prefix("changes ") {
        let (check, answers) = change.split_once(' ').unwrap();
        let (a, b) = answers.split_once(" / ").unwrap();
        return format!(
            "{check} is {a} at {} and {b} at {}",
            pin(PINS[0]),
            pin(PINS[1])
        );
    }
    match feature.strip_prefix("fails ") {
        None => format!("{feature}, at {}", pin(PINS[1])),
        Some(checks) => match checks.split_once(" / ") {
            None => format!("it fails {}", of(checks, PINS[1])),
            Some((a, b)) => format!("it fails {} and {}", of(a, PINS[0]), of(b, PINS[1])),
        },
    }
}

/// What a scenario says of itself: that it is not among the earlier ones, and which of its failures were seen before.
fn description(text: &str, made: &str, seen: &BTreeSet<String>) -> String {
    let fails = pins_of(text).into_iter().map(|model| {
        let s = read(text, model).unwrap();
        let fails = failures(&s, &run(&s).unwrap(), seen);
        let fails = if fails.is_empty() {
            "none".into()
        } else {
            fails.join(", ")
        };
        format!("{fails} at {}", pin(model))
    });
    format!(
        "Not among the {EARLIER} different earlier runs that were kept. {made} Checks predicted to fail, each with the earlier trial that showed the same fault on the real program: {}. Known is only that, and not that the other checks hold here.",
        fails.collect::<Vec<_>>().join("; ")
    )
}

/// The file of a scenario, one command or fault in each line.
fn file(text: &str, name: &str, made: &str, seen: &BTreeSet<String>) -> String {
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
        Json::str(description(text, made, seen)).compact(),
    )
}

/// Every scenario of the campaign, by name, and what each feature came to.
fn scenarios() -> (BTreeMap<String, String>, Vec<Shown>) {
    let mut taken = list_of("tried-before.txt");
    let seen = list_of("seen-before.txt");
    let (mut all, mut shown) = (BTreeMap::new(), Vec::new());
    for (group, list) in GROUPS.into_iter().zip(candidates()) {
        let (chosen, features) = choose(group, list, &mut taken);
        for c in chosen {
            let made = format!(
                "Generated from the space intelos-{}: {}, events {}. Taken for this: {}.",
                c.candidate.space,
                c.candidate.labels.join(" "),
                c.candidate.schedule,
                in_full(&c.feature)
            );
            let text = file(&c.candidate.text, &c.name, &made, &seen);
            assert!(
                all.insert(c.name.clone(), text).is_none(),
                "{} is there twice",
                c.name
            );
        }
        shown.extend(features);
    }
    (all, shown)
}

fn table(shown: &[Shown]) -> String {
    let mut lines = vec!["group,feature,schedules,scenario".to_string()];
    for s in shown {
        let feature = in_full(&s.feature).replace(',', ";");
        lines.push(format!("{},{feature},{},{}", s.group, s.schedules, s.by));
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

/// Drew schedules that no list has and that were not taken, `EACH` from every space, for runs before the predictions are
/// fixed: what they show of the model and the harness can still be corrected. From then on they are tried.
#[test]
#[ignore = "writes other schedules of the same spaces"]
fn draw_neighbours() {
    let to = PathBuf::from(std::env::var("TO").unwrap());
    let each: usize = std::env::var("EACH").unwrap().parse().unwrap();
    let mut taken = list_of("tried-before.txt");
    taken.extend(committed_scenarios().values().flat_map(|t| marks(t)));
    for list in candidates() {
        let mut drawn: BTreeMap<String, usize> = BTreeMap::new();
        for c in list.iter().rev() {
            let n = drawn.entry(c.space.clone()).or_default();
            if *n == each || marks(&c.text).iter().any(|m| taken.contains(m)) {
                continue;
            }
            taken.extend(marks(&c.text));
            *n += 1;
            let name = format!("nb-{}-{n}", c.space);
            let text = file(&c.text, &name, "A neighbour.", &BTreeSet::new());
            std::fs::write(to.join(format!("{name}.json")), text).unwrap();
        }
    }
}

/// The forms of all violations in these runs, each with its commit.
fn forms<'a>(texts: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for text in texts {
        for model in pins_of(text) {
            let run = run(&read(text, model).unwrap()).unwrap();
            for check in &run.report.checks {
                let of = |v: &Classified| {
                    format!("{} {}", pin(model), form(short(check.id), &v.message))
                };
                out.extend(check.violations.iter().map(of));
            }
        }
    }
    out
}

/// Wrote `tried-before.txt` and `seen-before.txt` from two files named by the environment, with a scenario in each line:
/// what ran on a real program, and what ran on both.
#[test]
#[ignore = "writes the lists of what was tried and seen before"]
fn write_what_was_tried_before() {
    let of = |name: &str| std::fs::read_to_string(std::env::var(name).unwrap()).unwrap();
    let tried = of("TRIED");
    let marks: BTreeSet<String> = tried.lines().flat_map(marks).collect();
    let runs: BTreeSet<String> = tried.lines().map(|t| mark(t, Way::Clock)).collect();
    let head = format!("# {} different runs, from {} files, that the real program made before this campaign and that were kept.\n# Each line is the start of the SHA-256 of what one does, without the clock, with where it is set, and with the ages that are read; see `does` in rust/tests/intelos_campaign.rs.\n", runs.len(), tried.lines().count());
    let write = |name: &str, head: &str, lines: BTreeSet<String>| {
        let lines: Vec<String> = lines.into_iter().collect();
        std::fs::write(
            root().join(format!("{DATA}/{name}")),
            head.to_string() + &lines.join("\n") + "\n",
        )
        .unwrap();
    };
    write("tried-before.txt", &head, marks);
    let both = of("BOTH");
    write(
        "seen-before.txt",
        "# In which words each check failed before, at which commit, in a scenario where the real program gave what the model says.\n# N is a number, X a model or its weights.\n",
        forms(both.lines()),
    );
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

/// The scenarios in this repository that the real programs ran before (EXP-0114, EXP-0116, EXP-0117).
fn kept_here() -> Vec<String> {
    let mut all = Vec::new();
    for entry in std::fs::read_dir(root().join("rust/scenarios/intelos")).unwrap() {
        all.push(std::fs::read_to_string(entry.unwrap().path()).unwrap());
    }
    for file in [
        "exp-0114/real-answers-cases",
        "exp-0114/real-answers-with-codes",
        "exp-0116/real-answers-ages",
        "exp-0117/real-answers-neighbours",
    ] {
        let scenario = |line: &str| {
            Json::parse(line)
                .unwrap()
                .get("scenario")
                .unwrap()
                .compact()
        };
        all.extend(
            text_of(&format!("docs/06-experiments/data/{file}.jsonl"))
                .lines()
                .map(scenario),
        );
    }
    all
}

#[test]
fn none_was_tried_before() {
    let tried = list_of("tried-before.txt");
    assert!(tried.len() >= EARLIER);
    let head = format!("# {EARLIER} different runs, ");
    assert!(text_of(&format!("{DATA}/tried-before.txt")).starts_with(&head));
    let here = kept_here();
    assert_eq!(here.len(), 29 + 186 + 300 + 155 + 516);
    for text in &here {
        let there = marks(text).iter().all(|m| tried.contains(m));
        assert!(there, "not in the list: {text}");
    }
    let (seen, here) = (
        list_of("seen-before.txt"),
        forms(here.iter().map(String::as_str)),
    );
    assert!(here.is_subset(&seen), "{:?}", here.difference(&seen));
    let mut marks = BTreeSet::new();
    for (name, text) in committed_scenarios() {
        let group = ["limits", ""][usize::from(!name.starts_with("limits-"))];
        for mark in own_marks(&text, group) {
            assert!(!tried.contains(&mark), "{name} was tried before");
            assert!(marks.insert(mark), "{name} does the same as another one");
        }
    }
}

/// Schedules of the same spaces that were drawn when the models had been corrected, and that no correction was made from.
/// They ran on the real programs before the predictions were fixed.
#[test]
fn the_corrected_models_were_right_about_all_neighbours() {
    let mut compared = 0;
    for line in text_of(&format!("{DATA}/real-answers-neighbours.jsonl")).lines() {
        let line = Json::parse(line).unwrap();
        let scenario = line.get("scenario").unwrap().compact();
        for model in PINS {
            let real = |more: &str| line.get(&format!("{}{more}", pin(model)));
            let Some(ended) = real("") else {
                assert!(read(&scenario, model).is_none(), "{scenario}");
                continue;
            };
            let run = run(&read(&scenario, model).unwrap()).unwrap();
            let commands = Json::parse(&scenario)
                .unwrap()
                .get("workload")
                .unwrap()
                .as_array()
                .unwrap()
                .len();
            let got = (
                outcome(run.network.trace(), commands),
                failing(&run).join(" "),
            );
            let fails = real(" failed").and_then(Json::as_str).unwrap();
            assert_eq!(got.0, ended.as_str().unwrap(), "{model}: {scenario}");
            assert_eq!(got.1, fails, "{model}: {scenario}");
            let records = real(" records").and_then(Json::as_int);
            assert_eq!(Some(i128::from(measured(&run, "records"))), records);
            compared += 1;
        }
    }
    assert_eq!(compared, 998);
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
}

/// The predictions of a commit, by name. Each scenario that the commit can follow has one, and nothing else is there.
fn committed_predictions(model: &str) -> Vec<(String, String)> {
    let folder = format!("{DATA}/predictions/{}", pin(model));
    let fits = |text: &String| read(text, model).is_some();
    let all: Vec<String> = committed_scenarios()
        .into_iter()
        .filter(|(_, t)| fits(t))
        .map(|(n, _)| n)
        .collect();
    let files = std::fs::read_dir(root().join(&folder)).unwrap();
    assert_eq!(files.count(), all.len(), "{folder}");
    let of = |name: String| {
        let text = text_of(&format!("{folder}/{name}-prediction.json"));
        (name, text)
    };
    all.into_iter().map(of).collect()
}

fn chronos(args: &[&str]) -> std::process::Output {
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_chronos"));
    command.current_dir(root()).args(args).output().unwrap()
}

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
                    let now = std::fs::read_to_string(out.join(format!("{name}-prediction.json")));
                    assert!(
                        committed == now.unwrap(),
                        "{model} {name} is not what was committed"
                    );
                }
            });
        }
    });
}

/// One result each, and every fault strikes. The description says which checks fail, where, and what showed it before.
#[test]
fn a_prediction_has_one_result_and_its_scenario_says_what_was_known() {
    let all = committed_scenarios();
    let seen = list_of("seen-before.txt");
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
            assert_eq!(of("commands_not_over"), Some((0, 0)), "{model} {name}");
            assert_eq!(low == 0, name.starts_with("no-faults-"), "{name}");
            assert!(
                p.properties.iter().all(|q| q.predicted() != "varies"),
                "{model} {name}"
            );
            let s = read(&all[&name], model).unwrap();
            let run = run(&s).unwrap();
            let fails = p.properties.iter().filter(|q| q.predicted() == "fails");
            let fails: Vec<&str> = fails.map(|q| short(&q.id)).collect();
            assert_eq!(fails, failing(&run), "{model} {name}");
            let said = failures(&s, &run, &seen);
            let said = if said.is_empty() {
                "none".into()
            } else {
                said.join(", ")
            };
            assert!(!said.contains("new"), "{model} {name}: {said}");
            let said = format!("{said} at {}", pin(model));
            assert!(all[&name].contains(&said), "{name} does not say {said}");
            let first = format!("\"description\": \"Not among the {EARLIER} different earlier runs that were kept. ");
            assert!(all[&name].contains(&first), "{name}");
        }
    }
}

/// The harness writes one file with all runs of a scenario. A campaign reads one file for each run, which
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
            r#"{{"measurements":{{"records":{}}},"outcome":"1:{n}","properties":{{"w1-good-evaluation-when-recorded":"pass"}},"run":{n}}}"#,
            n * 10
        )
    };
    let text = format!(
        r#"{{"schema":"chronos-observation/1","evidence_class":"implementation test (IntelligenceOS, local host)",
        "name":"s","system":{{"name":"intelligenceos","revision":"{}"}},"harness":{{"name":"fault-schedule","revision":"{}"}},
        "scenario":{{"file":"s.json","sha256":"{}"}},"time_mapping":"none","injected":[],"runs":[{},{}],
        "volatile":{{"host":"linux x86_64"}}}}"#,
        "a".repeat(64),
        "b".repeat(64),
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
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("intelos-split");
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
            Some(format!("s-{n}").as_str())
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

/// A fault that strikes need not matter. This leaves out one after the other, and all at once, and looks whether an
/// outcome or a check is different at a commit.
#[test]
fn how_many_faults_matter() {
    let ends = |s: &ControlScenario| {
        let run = run(s).unwrap();
        let checks = run.report.checks.iter().map(|c| c.status());
        let checks: Vec<&str> = checks.collect();
        (
            outcome(run.network.trace(), s.workload.len()),
            checks.join(" "),
        )
    };
    let (mut faults, mut matter, mut with, mut idle) = (0, 0, 0, 0);
    for text in committed_scenarios().values() {
        let all: Vec<ControlScenario> = PINS.iter().filter_map(|m| read(text, m)).collect();
        let whole: Vec<_> = all.iter().map(ends).collect();
        let differs = |keep: &dyn Fn(usize) -> bool| {
            all.iter().zip(&whole).any(|(s, whole)| {
                let mut other = s.clone();
                let mut i = 0..;
                other.faults.retain(|_| keep(i.next().unwrap()));
                ends(&other) != *whole
            })
        };
        let n = all[0].faults.len();
        faults += n;
        matter += (0..n).filter(|i| differs(&|k| k != *i)).count();
        with += usize::from(n > 0);
        idle += usize::from(n > 0 && !differs(&|_| false));
    }
    assert_eq!((faults, matter, with, idle), (1255, 763, 597, 82));
}

/// `OBSERVED` is what `harness.py run --out` made, `PROGRAM` the program that ran, `ARCHIVE` the archive of its source,
/// and `TO` the folder for the campaign.
#[test]
#[ignore = "splits the harness's files for `chronos campaign`"]
fn split_the_observations() {
    let path = |name: &str| PathBuf::from(std::env::var(name).unwrap());
    let digest = |name: &str| sha256::hex_digest(&std::fs::read(path(name)).unwrap());
    let (program, archive) = (digest("PROGRAM"), digest("ARCHIVE"));
    for entry in std::fs::read_dir(path("OBSERVED").join("observations")).unwrap() {
        let file = entry.unwrap().path();
        let name = file.file_stem().unwrap().to_str().unwrap().to_string();
        let text = std::fs::read_to_string(&file).unwrap();
        let whole = Json::parse(&text).unwrap();
        let runs = whole.get("runs").and_then(Json::as_array).unwrap();
        // A run that says nothing has that as its outcome, with the reason.
        let reasons = |number: i128| -> Vec<String> {
            let of = |r: &&Json| r.get("run").and_then(Json::as_int) == Some(number);
            let run = runs.iter().find(of).unwrap();
            let outcome = run.get("outcome").and_then(Json::as_str).unwrap();
            let said = outcome.strip_prefix("inconclusive").map(str::to_string);
            said.into_iter().collect()
        };
        let folder = path("TO").join("program").join(&name);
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
fn the_two_campaigns_are_whole() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("intelos-campaigns");
    let nothing = out.join("nothing");
    std::fs::create_dir_all(nothing.join("program")).unwrap();
    let all = committed_scenarios();
    for model in PINS {
        let file = model.trim_end_matches("+m3");
        let path = format!("rust/campaigns/{file}.json");
        let fits = all.iter().filter(|(_, text)| read(text, model).is_some());
        let names: Vec<&str> = fits.map(|(name, _)| name.as_str()).collect();
        let folder = out.join(file);
        let (nothing, folder) = (nothing.to_str().unwrap(), folder.to_str().unwrap());
        let run = chronos(&["campaign", &path, nothing, folder]);
        let said = String::from_utf8(run.stdout).unwrap();
        let runs = names.len() * 10;
        let wanted = format!("incomplete: 0 of {runs} runs compared, {runs} gaps, 0 discrepancies");
        assert!(said.contains(&wanted), "{file}: {said} {:?}", run.stderr);
        let campaign = Json::parse(&text_of(&path)).unwrap();
        assert_eq!(
            campaign.get("accepts").and_then(Json::as_str),
            Some("nothing")
        );
        assert_eq!(
            campaign.get("pins").and_then(Json::as_str),
            Some("research")
        );
        let named = campaign.get("scenarios").and_then(Json::as_array).unwrap();
        let named = named
            .iter()
            .map(|s| s.get("name").and_then(Json::as_str).unwrap());
        assert!(named.eq(names), "{file}");
    }
}

/// Where W4's data is (EXP-0118).
const RUNS: &str = "docs/06-experiments/data/exp-0118";

/// Runs `chronos campaign` on what was recorded in W4. The harness's files are split again; the digests of the programs
/// that ran are taken from the campaign file, because the programs are not here. No run was inconclusive. One scenario
/// does not come out as predicted, at both commits, and stays counted.
#[test]
fn the_runs_are_as_recorded() {
    let out = Path::new(env!("CARGO_TARGET_TMPDIR")).join("intelos-runs");
    let _ = std::fs::remove_dir_all(&out);
    for (model, runs, failed) in [(PINS[0], 5870, 3630), (PINS[1], 6170, 450)] {
        let model = model.trim_end_matches("+m3");
        let commit = pin(model);
        let path = format!("rust/campaigns/{model}.json");
        let campaign = Json::parse(&text_of(&path)).unwrap();
        let platforms = campaign.get("platforms").and_then(Json::as_array).unwrap();
        let digest = |key| platforms[0].get(key).and_then(Json::as_str).unwrap();
        let digests = [digest("binary_sha256"), digest("archive_sha256")];
        let observed = out.join(commit).join("observed");
        for entry in
            std::fs::read_dir(root().join(format!("{RUNS}/observations/{commit}"))).unwrap()
        {
            let file = entry.unwrap().path();
            let folder = observed.join("program").join(file.file_stem().unwrap());
            std::fs::create_dir_all(&folder).unwrap();
            let text = std::fs::read_to_string(&file).unwrap();
            assert!(!text.contains("inconclusive:"), "{}", file.display());
            for (number, text) in one_run_each(&text, &|_| Vec::new(), digests) {
                std::fs::write(folder.join(format!("run-{number}.json")), text).unwrap();
            }
        }
        let folder = out.join(commit).join("result");
        let [from, to] = [&observed, &folder].map(|p| p.to_str().unwrap());
        let done = chronos(&["campaign", &path, from, to]);
        let said = String::from_utf8(done.stdout).unwrap();
        assert_eq!(done.status.code(), Some(1), "{model}: {said}");
        let all = format!("differs: {runs} of {runs} runs compared, 0 gaps, 40 discrepancies");
        assert_eq!(said.lines().last(), Some(all.as_str()), "{model}");
        let made = std::fs::read_to_string(folder.join(format!("{model}-campaign.json"))).unwrap();
        let recorded = text_of(&format!("{RUNS}/results/{commit}.json"));
        assert!(
            made == recorded,
            "{model}: another result than the recorded one"
        );
        let table = std::fs::read_to_string(folder.join(format!("{model}-verdicts.csv"))).unwrap();
        let fails = table.lines().filter(|l| l.contains(",fail,")).count();
        assert_eq!(fails, failed, "{model}");
        let differ: BTreeSet<&str> = said
            .lines()
            .filter(|l| l.contains(" discrepancy in "))
            .map(|l| l.split([' ', ':']).nth(2).unwrap())
            .collect();
        assert_eq!(differ, BTreeSet::from(["chains-from-the-api-11"]));
    }
}

/// What the model does, in the words of `steps-*.txt`: each read, record, answer, fault and kill with its tick.
/// A try to write that wrote nothing is not in there; the answer that follows is.
fn steps_of(run: &ControlRun, nobody: &BTreeSet<(i64, u64)>) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for (tick, note) in notes(run) {
        let (command, what) = match note {
            Note::Read { command, step, .. } => (*command, step.to_string()),
            Note::Failed { command, step }
                if !matches!(
                    step,
                    Step::Open | Step::Append | Step::WriteDecision | Step::WriteOutcome
                ) =>
            {
                (*command, step.to_string())
            }
            Note::Appended { command, record } => (*command, format!("#{}", record.seq)),
            // Starting a service answers nobody, and the harness has no code for it.
            Note::Said { command, .. } if nobody.contains(&(tick, *command)) => {
                (*command, "=".to_string())
            }
            Note::Said { command, code, .. } => (*command, format!("={code}")),
            Note::Struck { fault } => (0, format!("!{fault}")),
            Note::Killed { commands, .. } => {
                let all: Vec<String> = commands.iter().map(u64::to_string).collect();
                (0, format!("x{}", all.join("+")))
            }
            _ => continue,
        };
        found.insert(format!("{tick}/{command}/{what}"));
    }
    found
}

/// The scenarios in a file of steps whose first run is not, step by step, what this model does.
fn steps_that_differ(file: &str, scenarios: &BTreeMap<String, String>, model: &str) -> Vec<String> {
    let mut differ = Vec::new();
    for line in text_of(file).lines() {
        let mut words = line.split(' ');
        let name = words.next().unwrap();
        let real: BTreeSet<String> = words.map(str::to_string).collect();
        let nobody = real.iter().filter(|w| w.ends_with("/=")).map(|w| {
            let mut parts = w.split('/');
            let tick = parts.next().unwrap().parse().unwrap();
            (tick, parts.next().unwrap().parse().unwrap())
        });
        let nobody = nobody.collect();
        let run = run(&read(&scenarios[name], model).unwrap()).unwrap();
        if steps_of(&run, &nobody) != real {
            differ.push(name.to_string());
        }
    }
    differ
}

/// More than the campaign asks: each read of the ledger, record, answer, fault and kill is the model's, at the same tick,
/// in the first of the ten runs. Three scenarios differ, all for one reason: the control API takes the next request while
/// the answer of the one before is still on its way, and the model lets it wait.
#[test]
fn the_real_program_takes_the_steps_of_the_model() {
    let all = committed_scenarios();
    let of = |model| steps_that_differ(&format!("{RUNS}/steps-{}.txt", pin(model)), &all, model);
    let [api, eleven] = ["api-two-at-once-2", "chains-from-the-api-11"];
    assert_eq!(of(PINS[0]), [api, eleven, "chains-from-the-api-5"]);
    assert_eq!(of(PINS[1]), [api, eleven]);
}

/// Where W5's data is (EXP-0119).
const AFTER: &str = "docs/06-experiments/data/exp-0119";

/// Predicts each scenario of a folder again, compares it with the kept runs again, and finds what was recorded.
fn as_recorded(scenarios: &str, data: &str, revision: &str) -> BTreeMap<String, String> {
    let mut texts = BTreeMap::new();
    for entry in std::fs::read_dir(root().join(scenarios)).unwrap() {
        let file = entry.unwrap().file_name().into_string().unwrap();
        let text = text_of(&format!("{scenarios}/{file}"));
        texts.insert(file.strip_suffix(".json").unwrap().to_string(), text);
    }
    for commit in PINS.map(pin) {
        let out =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("intelos{revision}-{commit}"));
        std::fs::create_dir_all(&out).unwrap();
        let folder = out.to_str().unwrap();
        let model = format!("model=intelos-control-{commit}{revision}");
        for name in texts.keys() {
            let scenario = format!("{scenarios}/{name}.json");
            let prediction = format!("{data}/predictions/{commit}/{name}-prediction.json");
            let done = chronos(&["predict", &scenario, folder, "runs=10", &model]);
            assert!(done.status.success(), "{name}: {done:?}");
            let made = std::fs::read_to_string(out.join(format!("{name}-prediction.json")));
            assert_eq!(made.unwrap(), text_of(&prediction), "{name} at {commit}");
            let runs = format!("{data}/observations/{commit}/{name}.json");
            let done = chronos(&["compare", &prediction, &runs, folder]);
            assert!(done.status.success(), "{name} at {commit}: {done:?}");
            let file = format!("{name}-differential.json");
            let made = std::fs::read_to_string(out.join(&file)).unwrap();
            let kept = format!("{data}/differentials/{commit}/{file}");
            assert_eq!(made, text_of(&kept), "{name} at {commit}");
        }
    }
    texts
}

/// W5: what was known, as small as it can be. The predictions were pushed before the runs.
#[test]
fn the_small_failures_are_as_recorded() {
    let texts = as_recorded("rust/differential/intelos-control-small", AFTER, "+m3");
    assert_eq!(texts.len(), 14);
    for model in PINS {
        for (name, text) in &texts {
            let ran = run(&read(text, model).unwrap()).unwrap();
            let still = name == "small-data-changes-during-a-deploy";
            assert_eq!(
                failing(&ran).is_empty(),
                model == PINS[1] && !still,
                "{name}"
            );
        }
        let steps = format!("{AFTER}/steps-{}.txt", pin(model));
        assert!(steps_that_differ(&steps, &texts, model).is_empty());
    }
}

/// W5: the model that answers its next request before the last answer is out. It was made for the three scenarios of the
/// campaign in which the one before was wrong, and is right about all others too. The 36 new ones have several requests at
/// once and answers held up; their predictions were pushed before they ran.
#[test]
fn the_fourth_revision_takes_the_steps_of_the_real_program() {
    let data = format!("{AFTER}/answers");
    let texts = as_recorded("rust/differential/intelos-control-answers", &data, "+m4");
    assert_eq!(texts.len(), 36);
    let all = committed_scenarios();
    for (commit, older) in PINS.map(|model| (pin(model), model)) {
        let model = format!("intelos-control-{commit}+m4");
        let campaign = format!("{RUNS}/steps-{commit}.txt");
        let new = format!("{data}/steps-{commit}.txt");
        assert!(steps_that_differ(&campaign, &all, &model).is_empty());
        assert!(steps_that_differ(&new, &texts, &model).is_empty());
        // Half of them were chosen because the older model ends otherwise there.
        assert!(steps_that_differ(&new, &texts, older).len() >= 18);
    }
}
