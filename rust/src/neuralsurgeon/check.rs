//! The checks of ADR-0073 on one run, from the trace alone. The checker rebuilds the disk from the notes and judges it
//! with its own reading; it never asks the model's `disk` or `program`, so it does not share their mistakes.
//!
//! A check of kind `invariant` is something that NeuralSurgeon's documents promise at the commit in question. The
//! others are hypotheses: a failure there is a question for the maintainer, not a broken promise. The repairs came with
//! promises, so a check can be a hypothesis for an older commit and an invariant for a newer one.

use super::rebuilt::Rebuilt;
use super::{
    ranges, Cause, Command, Content, End, Finding, Note, Rate, Record, RunRecords, Scheduler,
    Settings, Status, Trained, Unfinished, Version, Why,
};
use crate::core::NodeId;
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::{Check, Classified, HYPOTHESIS, INVARIANT};
use std::collections::{BTreeMap, BTreeSet};

struct Spec {
    id: &'static str,
    /// Promised at `6f4e202`, at `de4f368`, at `1c74c4f`, and at `afa2700`.
    promised: [bool; 4],
    title: &'static str,
    observed_from: &'static [&'static str],
}

const N1: usize = 0;
const N2: usize = 1;
const N3: usize = 2;
const N4: usize = 3;
const N5: usize = 4;
const N6: usize = 5;
const N7: usize = 6;
const N8: usize = 7;

#[rustfmt::skip]
const SPECS: [Spec; 8] = [
    Spec { id: "n1-final-name-is-complete", promised: [true, true, true, true], title: "A file that has its final name is complete", observed_from: &["Opened", "Wrote", "Renamed"] },
    Spec { id: "n2-resumed-as-uninterrupted", promised: [true, true, true, true], title: "A training resumed from a snapshot goes on as the uninterrupted one would have", observed_from: &["Loaded", "Stepped"] },
    Spec { id: "n3-newest-complete-snapshot", promised: [true, true, true, true], title: "If the second file of a snapshot is missing, the newest complete one is used, and it is said", observed_from: &["Listed"] },
    Spec { id: "n4-missing-steps-are-counted", promised: [false, true, true, true], title: "The recorded steps that are missing from a run that has ended are counted in its meta.json", observed_from: &["Stepped", "Renamed", "Exited", "Killed"] },
    Spec { id: "n5-clean-means-all-was-seen", promised: [false, false, true, true], title: "A run is ok and without findings only if the detectors saw all of its steps", observed_from: &["Analyzed", "Renamed", "Exited", "Killed"] },
    Spec { id: "n6-one-run-per-directory", promised: [false, true, true, true], title: "A run directory belongs to one run", observed_from: &["DirReady"] },
    Spec { id: "n7-registered-is-there", promised: [true, true, true, true], title: "An adapter reported as registered is there, and no two share a name and a version", observed_from: &["Renamed", "Exited"] },
    Spec { id: "n8-adapter-has-its-files", promised: [true, true, true, true], title: "Every registered adapter has its files, and they are its own", observed_from: &["CopyFilled", "Removed", "Renamed"] },
];

/// What two checks ask since `1c74c4f`, whose documents say more. `n2`: only the learning rate may be another, by the one
/// call that was missing, and only after a warning that nothing tells, or after a `break` within the first two steps, of
/// which the README says that it is silent. At `afa2700` it says so too of Ctrl-C within `scheduler.step()`, which
/// counts a call that never changed the rate.
const N2_SETTLED: &str = "A training resumed from a snapshot goes on as the uninterrupted one would have; its learning rate may be another only if a warning or the README says so";
const N5_SETTLED: &str =
    "Next to a status ok or error, the findings are about all steps of the run";
/// `docs/FORMAT.md` at `afa2700` names the one moment that is left.
const N5_KEPT: &str = "Next to a status ok or error, the findings are about all steps of the run, unless the run had no fresh heartbeat when it was analyzed, nor right before its last one; those are removed at once, or stay after a kill";

/// How old a heartbeat may be, in ticks. The checker has its own number, as it has its own disk.
const FRESH: i64 = 15;

/// The checks and the measurements of one run.
pub struct Checked {
    pub checks: Vec<Check>,
    pub measurements: Json,
}

#[derive(Default)]
struct Tally {
    observations: [u64; SPECS.len()],
    violations: [Vec<Classified>; SPECS.len()],
    /// What has been reported and is not reported again.
    said: BTreeSet<(usize, String)>,
}

impl Tally {
    fn saw(&mut self, check: usize) {
        self.observations[check] += 1;
    }

    /// Reports a violation, once for each `about`.
    fn fail(&mut self, check: usize, about: impl ToString, place: (i64, NodeId), message: String) {
        if !self.said.insert((check, about.to_string())) {
            return;
        }
        let (tick, node) = place;
        let id = SPECS[check].id;
        self.violations[check].push(Classified {
            tick: Some(tick),
            node: Some(node.to_string()),
            rule: id,
            family: id,
            message: format!("t={tick} {node}: {message}"),
        });
    }
}

/// What an uninterrupted training does at a step. The program works it out call by call; this is the sum of it.
pub(super) fn uninterrupted(scheduler: Scheduler, step: i64) -> Trained {
    let rate = match scheduler {
        Scheduler::None => Rate::Changed(Vec::new()),
        Scheduler::Cosine => Rate::Changed((1..=step).collect()),
        Scheduler::Step { every } => Rate::Changed((1..=step / every).map(|i| i * every).collect()),
        Scheduler::Lambda => Rate::At(step),
    };
    Trained {
        data: step,
        rate,
        random: step,
    }
}

/// `1 step` or `3 steps`.
fn steps(count: usize) -> String {
    format!("{count} step{}", if count == 1 { "" } else { "s" })
}

/// Who analyzed what.
#[derive(Default)]
struct Analyses {
    /// The steps of each run that were on the disk when a command's detectors read its directory.
    seen: BTreeMap<u64, BTreeMap<u64, BTreeSet<i64>>>,
    /// The command that wrote each `findings.json`.
    found_by: BTreeMap<String, u64>,
}

/// In what the learning rate of a training may differ from an uninterrupted one, because a warning or the README says so.
/// What goes on from its snapshots may differ in the same way.
#[derive(Debug, Clone, Default)]
struct Allowed {
    /// By how many of the scheduler's calls it may be behind.
    behind: i64,
    /// Calls that were counted and may have changed nothing.
    lost: BTreeSet<i64>,
}

/// The rate after this many calls, if those in `lost` changed nothing. A rate computed from the number of calls is
/// right again after the next one.
fn without(rate: Rate, lost: &BTreeSet<i64>) -> Rate {
    match rate {
        Rate::Changed(by) => Rate::Changed(by.into_iter().filter(|n| !lost.contains(n)).collect()),
        Rate::At(calls) if lost.contains(&calls) => Rate::At(calls - 1),
        Rate::At(calls) => Rate::At(calls),
    }
}

/// Whether a training did at a step what an uninterrupted one does, but for what is allowed.
fn alike(with: &Trained, scheduler: Scheduler, step: i64, allowed: &Allowed) -> bool {
    let right = uninterrupted(scheduler, step);
    let late = |calls| uninterrupted(scheduler, step - calls).rate;
    (with.data, with.random) == (right.data, right.random)
        && (0..=allowed.behind.min(step)).any(|calls| {
            with.rate == late(calls) || with.rate == without(late(calls), &allowed.lost)
        })
}

/// The moment that `docs/FORMAT.md` leaves at `afa2700`: a run comes to its last heartbeat without having had one for
/// longer than an analysis waits. An analysis that found it like that may save findings about a part of it.
#[derive(Default)]
struct Moment {
    /// When each run last said that it goes on. One that takes its heartbeat away too early (T17) is not excused by it.
    beats: BTreeMap<String, i64>,
    /// Analyses that rightly found a run without a fresh heartbeat, and which.
    looked: BTreeMap<u64, String>,
    /// The commands whose writing thread is done and that have not come to their last heartbeat.
    ending: BTreeSet<u64>,
    /// Those that came to it without a fresh one, and wrote it or had no room for it. One that leaves it out is excused
    /// nothing, and neither is one that came to it in time and stood still only then.
    said: BTreeSet<u64>,
    /// Analyses that saved their findings after the run had ended, or saw that it had.
    late: BTreeSet<u64>,
    killed: BTreeSet<u64>,
    /// Who has looked for findings to remove after the run had ended.
    swept: BTreeSet<u64>,
}

impl Moment {
    fn follow(&mut self, note: &Note, now: i64, disk: &Rebuilt) {
        let ended = |dir: &str| disk.meta(dir).is_some_and(|m| m.status != Status::Running);
        let of_findings = |path: &str| {
            let dir = path.strip_prefix("runs/")?;
            Some(dir.strip_suffix("/findings.json")?.to_string())
        };
        let still = |last: Option<&i64>| last.is_none_or(|last| now - last > FRESH);
        match note {
            Note::Beat { command, ok, taken } => {
                let Some(dir) = disk.dir_of(*command) else {
                    return;
                };
                // One that had a heartbeat shortly before its last one was only busy when it was found still.
                if self.ending.remove(command) {
                    if still(self.beats.get(dir)) {
                        self.said.insert(*command);
                    } else {
                        self.looked.retain(|_, of| of != dir);
                    }
                }
                if *ok {
                    self.beats.insert(dir.into(), taken.unwrap_or(now));
                }
            }
            Note::Joined { command } => {
                self.ending.insert(*command);
            }
            Note::StatusRead {
                command, status, ..
            } if *status != Status::Running => {
                self.late.insert(*command);
            }
            Note::StatusRead {
                command,
                dir,
                live: Some(false),
                ..
            } => match still(self.beats.get(dir)) {
                true => {
                    self.looked.insert(*command, dir.clone());
                }
                false => {
                    self.looked.remove(command);
                }
            },
            Note::Killed { command, .. } => {
                self.killed.insert(*command);
            }
            Note::Renamed {
                command,
                to,
                ok: true,
                ..
            } => match of_findings(to) {
                Some(dir) if ended(&dir) => {
                    self.late.insert(*command);
                }
                Some(_) => {
                    self.late.remove(command);
                }
                None => {}
            },
            Note::Removed { command, path, .. }
                if of_findings(path).is_some_and(|dir| ended(&dir)) =>
            {
                self.swept.insert(*command);
            }
            _ => {}
        }
    }

    /// Whether findings about a part of a run that this analysis saved may be there. They may stay only if the one who
    /// had to remove them was killed before that: the run what was saved before its end, the analysis
    /// what it saved later or left there when it saw the end.
    fn excuses(&self, analysis: u64, run: u64, stays: bool) -> bool {
        let cut = |by| self.killed.contains(&by) && !self.swept.contains(&by);
        let removes = match self.late.contains(&analysis) {
            true => analysis,
            false => run,
        };
        self.looked.contains_key(&analysis) && self.said.contains(&run) && (!stays || cut(removes))
    }
}

/// Checks one run's trace. `faults` is how many notes the scenario's faults leave if each of them strikes.
pub fn check(trace: &[TraceEvent<RunRecords>], settings: &Settings, faults: usize) -> Checked {
    let mut tally = Tally::default();
    let mut disk = Rebuilt::default();
    let mut lines: BTreeMap<u64, Command> = BTreeMap::new();
    // The steps each command did, and the snapshot it goes on from.
    let mut trained: BTreeMap<u64, BTreeSet<i64>> = BTreeMap::new();
    let mut from: BTreeMap<u64, i64> = BTreeMap::new();
    let mut owner: BTreeMap<String, u64> = BTreeMap::new();
    let mut analyses = Analyses::default();
    let mut reported: BTreeMap<u64, Record> = BTreeMap::new();
    let mut allowed: BTreeMap<u64, Allowed> = BTreeMap::new();
    let mut moment = Moment::default();
    // Who has to be told that a loop was cut short, and who was.
    let mut untold: BTreeSet<u64> = BTreeSet::new();
    let mut told: BTreeSet<u64> = BTreeSet::new();
    // The command whose snapshot each goes on from.
    let mut made_by: BTreeMap<u64, u64> = BTreeMap::new();
    // The directory that each process at work writes in.
    let mut at_work: BTreeMap<u64, String> = BTreeMap::new();
    let (settled, kept) = (settings.version.settled(), settings.version.kept());
    let (mut struck, mut killed, mut unlike, mut excuses) = (0usize, 0u64, 0u64, 0u64);

    for event in trace {
        let TraceEvent::Observed(time, node, note) = event else {
            continue;
        };
        let place = (time.ticks() as i64, *node);
        disk.follow(note);
        if kept {
            moment.follow(note, place.0, &disk);
        }
        match note {
            Note::Started { command, line } => {
                lines.insert(*command, line.clone());
                if let Command::Analyze { run } = line {
                    at_work.insert(*command, run.clone());
                }
            }
            Note::DirReady { command, dir, .. } => {
                tally.saw(N6);
                at_work.insert(*command, dir.clone());
                let first = *owner.entry(dir.clone()).or_insert(*command);
                if first != *command {
                    let message = format!("commands {first} and {command} both record in {dir}");
                    tally.fail(N6, command, place, message);
                }
            }
            Note::Listed {
                command,
                run,
                asked,
                chosen,
                warned,
            } if settings.scheduler != Scheduler::None => {
                let snapshots = disk.snapshots(run);
                let early = |(step, _): &(&i64, &bool)| asked.is_none_or(|asked| **step <= asked);
                let mut may: Vec<_> = snapshots.iter().filter(early).collect();
                if may.is_empty() {
                    may.extend(snapshots.iter().next());
                }
                let Some((&newest, _)) = may.last() else {
                    continue; // there is nothing to choose from
                };
                let complete = may.iter().rev().find(|(_, whole)| **whole);
                let right = complete.map_or(newest, |(step, _)| **step);
                let wrong = *chosen != Some(right) || *warned != (right != newest);
                if wrong || right != newest {
                    tally.saw(N3);
                }
                if wrong {
                    let used = chosen.map_or("none".into(), |s| s.to_string());
                    let said = if *warned { "said so" } else { "said nothing" };
                    let message = format!("command {command} used snapshot {used} of {run} and {said}; the newest is {newest}, the newest complete one {right}");
                    tally.fail(N3, command, place, message);
                }
            }
            Note::Loaded {
                command,
                path,
                ok: true,
            } if path.contains("/step-") => {
                if let Some(Content::Snapshot {
                    command: by,
                    step,
                    saved,
                }) = disk.whole(path)
                {
                    from.insert(*command, *step);
                    made_by.insert(*command, *by);
                    let before = allowed.get(by).cloned().unwrap_or_default();
                    let end = lines.get(by).and_then(Command::end);
                    let left = |cause| end.is_some_and(|e| e.by == cause && e.after == *step);
                    let few = trained.get(by).is_some_and(|steps| steps.len() <= 2);
                    let mine = allowed.entry(*command).or_default();
                    mine.behind += before.behind + i64::from(settled && left(Cause::Break) && few);
                    mine.lost.extend(&before.lost);
                    tally.saw(N2);
                    let weights = saved.weights.iter().enumerate();
                    let mut all =
                        weights.map(|(k, with)| alike(with, settings.scheduler, k as i64, &before));
                    if saved.weights.len() as i64 != *step + 1 || !all.all(|alike| alike) {
                        let message = format!("command {command} loads {path}, which is not what the first {} of an uninterrupted training give", steps(*step as usize + 1));
                        tally.fail(N2, command, place, message);
                    }
                }
            }
            // The second file may have come only after the first was loaded.
            Note::Loaded {
                command,
                path,
                ok: true,
            } if path.contains("/state-") => {
                if let Some(Content::State {
                    command: by,
                    step,
                    unfinished,
                    calls,
                    ..
                }) = disk.whole(path)
                {
                    if unfinished.is_some() {
                        untold.insert(*command);
                    }
                    let end = lines.get(by).and_then(Command::end);
                    let left = end.is_some_and(|e| e.by == Cause::Interrupt && e.after == *step);
                    if kept && left {
                        allowed.entry(*command).or_default().lost.insert(*calls);
                    }
                }
            }
            Note::EndedEarly { command, left, .. } => {
                told.insert(*command);
                if *left == Unfinished::Missing {
                    continue;
                }
                allowed.entry(*command).or_default().behind += 1;
                // The README promises the missing step after an error, `stop` and `max_steps`, if the scheduler was
                // called after every step before. One or two steps do not tell that; it says so of `break` alone, and
                // the check takes it to hold for all. At `afa2700` it says so of one or two steps, and of an error after
                // another forward pass however many there were.
                let by = made_by.get(command);
                let end = by.and_then(|by| lines.get(by)).and_then(Command::end);
                let done = by.and_then(|by| trained.get(by)).map_or(0, BTreeSet::len);
                let tells =
                    |end: End| end.by != Cause::Break && !(kept && end.by == Cause::LateError);
                if end.is_some_and(tells) && done > 2 {
                    let message = format!("command {command} is told that nothing tells whether a scheduler step is missing, after {}", steps(done));
                    tally.fail(N2, command, place, message);
                }
            }
            Note::Stepped {
                command,
                step,
                with,
            } => {
                let mine = trained.entry(*command).or_default();
                let before = mine.last().copied().or(from.get(command).copied());
                mine.insert(*step);
                let Some(snapshot) = from.get(command) else {
                    continue; // this training was never interrupted
                };
                let right = uninterrupted(settings.scheduler, *step);
                let skipped = before.is_some_and(|before| before + 1 != *step);
                unlike += u64::from(skipped || *with != right);
                let may = allowed.get(command).cloned().unwrap_or_default();
                let wrong = skipped || !alike(with, settings.scheduler, *step, &may);
                tally.saw(N2);
                if untold.remove(command) && !told.contains(command) {
                    let message = format!("command {command} goes on from snapshot {snapshot}, whose second file says that the loop was cut short, and is not told");
                    tally.fail(N2, command, place, message);
                }
                if wrong {
                    let message = format!("command {command} goes on from snapshot {snapshot} and does step {step} with data {}, rate {}, random {}; an uninterrupted training has {}, {}, {}", with.data, with.rate, with.random, right.data, right.rate, right.random);
                    tally.fail(N2, command, place, message);
                }
            }
            Note::Analyzed { command, dir, .. } => {
                let all = trained.keys().map(|by| (*by, disk.rows(dir, *by)));
                analyses.seen.insert(*command, all.collect());
            }
            Note::Renamed {
                command,
                to,
                ok: true,
                ..
            } => {
                tally.saw(N1);
                match disk.whole(to) {
                    None => {
                        let message = format!("{to} is not complete");
                        tally.fail(N1, to, place, message);
                    }
                    Some(Content::Record(record)) => {
                        tally.saw(N7);
                        one_version(&mut tally, &disk, record, place);
                        still_there(&mut tally, &disk, &reported, place);
                    }
                    Some(Content::Findings(_)) => {
                        analyses.found_by.insert(to.clone(), *command);
                    }
                    Some(_) => {}
                }
                have_files(&mut tally, &disk, to, place);
            }
            Note::Removed { path, .. } => have_files(&mut tally, &disk, path, place),
            // Since `1c74c4f` the promise is about what anyone finds there, and not only about what stays.
            Note::ReadBack { path, .. } if settled => {
                let run = path.strip_prefix("runs/");
                if let Some(dir) = run.and_then(|r| r.strip_suffix("/findings.json")) {
                    let excused = |by, run| moment.excuses(by, run, false);
                    excuses += all_seen(
                        &mut tally, &disk, dir, &analyses, &trained, settled, excused, place,
                    );
                }
            }
            Note::Killed { command, .. } | Note::Exited { command, .. } => {
                at_work.remove(command);
                if let (Some(steps), Some(dir)) = (trained.get(command), disk.dir_of(*command)) {
                    counted(&mut tally, &disk, *command, dir, steps, place);
                }
                let dir = match lines.get(command) {
                    Some(Command::Analyze { run }) => Some(run.as_str()),
                    _ => disk.dir_of(*command),
                };
                // An analysis that is still at work may be about to remove what it wrote.
                let waits = |dir: &str| settled && at_work.values().any(|d| d == dir);
                if let Some(dir) = dir.filter(|dir| !waits(dir)) {
                    let excused = |by, run| moment.excuses(by, run, true);
                    excuses += all_seen(
                        &mut tally, &disk, dir, &analyses, &trained, settled, excused, place,
                    );
                }
                match note {
                    Note::Exited {
                        why: Why::Registered(record),
                        ..
                    } => {
                        tally.saw(N7);
                        reported.insert(*command, record.clone());
                        still_there(&mut tally, &disk, &reported, place);
                    }
                    Note::Killed { .. } => {
                        struck += 1;
                        killed += 1;
                    }
                    _ => {}
                }
            }
            Note::Paused { .. } | Note::DiskFull { .. } => struck += 1,
            _ => {}
        }
    }

    // How often `n5` met what `docs/FORMAT.md` says is left. Older versions do not have the word.
    let left = kept.then(|| ("partial_findings_excused", Json::int(excuses)));
    let homeless = disk.records().filter(|r| !disk.has_files(&r.adapter));
    let measurements = [
        ("commands_started", Json::int(lines.len() as u64)),
        ("processes_killed", Json::int(killed)),
        ("run_directories", Json::int(disk.dirs().len() as u64)),
        (
            "steps_trained",
            Json::int(trained.values().map(|s| s.len() as u64).sum::<u64>()),
        ),
        ("resumed_steps_unlike", Json::int(unlike)),
        (
            "adapters_registered",
            Json::int(disk.records().count() as u64),
        ),
        (
            "adapters_without_files_at_the_end",
            Json::int(homeless.count() as u64),
        ),
        (
            "faults_not_struck",
            Json::int(faults.saturating_sub(struck) as u64),
        ),
    ];
    let named = |(key, value): (&str, Json)| (key.to_string(), value);
    let measurements = Json::Object(measurements.into_iter().chain(left).map(named).collect());
    let checks = SPECS
        .iter()
        .zip(tally.observations.into_iter().zip(tally.violations))
        .map(|(spec, (observations, violations))| Check {
            id: spec.id,
            kind: match spec.promised[settings.version as usize] {
                true => INVARIANT,
                false => HYPOTHESIS,
            },
            title: match spec.id {
                id if settled && id == SPECS[N2].id => N2_SETTLED,
                id if kept && id == SPECS[N5].id => N5_KEPT,
                id if settled && id == SPECS[N5].id => N5_SETTLED,
                _ => spec.title,
            },
            observed_from: observed_from(spec, settings.version),
            observations,
            violations,
        })
        .collect();
    Checked {
        checks,
        measurements,
    }
}

/// The notes that a check reads. The later versions have more of them.
fn observed_from(spec: &Spec, version: Version) -> Vec<&'static str> {
    let settled = version.settled();
    let more: &[_] = match spec.id {
        id if settled && id == SPECS[N2].id => &["EndedEarly", "Renamed", "Started"],
        id if version.kept() && id == SPECS[N5].id => {
            &["ReadBack", "StatusRead", "Beat", "Stepped", "Removed"]
        }
        id if settled && id == SPECS[N5].id => &["ReadBack"],
        _ => &[],
    };
    spec.observed_from.iter().chain(more).copied().collect()
}

/// `n4`, when a process that trained is gone. A run without its last `meta.json` says itself that it is not over.
fn counted(
    tally: &mut Tally,
    disk: &Rebuilt,
    command: u64,
    dir: &str,
    done: &BTreeSet<i64>,
    place: (i64, NodeId),
) {
    let Some(meta) = disk.meta(dir) else {
        return;
    };
    if meta.command != command || meta.status == Status::Running {
        return;
    }
    tally.saw(N4);
    let missing: Vec<i64> = done.difference(&disk.rows(dir, command)).copied().collect();
    if missing.len() as i64 > meta.dropped.steps {
        let message = format!(
            "the numbers of {} ({}) are missing from {dir}, and its meta.json counts {}",
            steps(missing.len()),
            ranges(&missing),
            meta.dropped.steps
        );
        tally.fail(N4, dir, place, message);
    }
}

/// `n5`, when a process that wrote in a run's directory is gone: do `meta.json` and `findings.json`, which are two
/// files and may be of different times, together say that nothing is wrong? Since `1c74c4f`, findings of any kind
/// next to `ok` or `error` have to be about the whole run, unless they are `excused`, by who saved them and whose run
/// it is. Gives how often they were.
#[allow(clippy::too_many_arguments)]
fn all_seen(
    tally: &mut Tally,
    disk: &Rebuilt,
    dir: &str,
    analyses: &Analyses,
    trained: &BTreeMap<u64, BTreeSet<i64>>,
    settled: bool,
    excused: impl Fn(u64, u64) -> bool,
    place: (i64, NodeId),
) -> u64 {
    let (Some(meta), Some(findings)) = (disk.meta(dir), disk.findings(dir)) else {
        return 0;
    };
    let found = analyses.found_by.get(&format!("runs/{dir}/findings.json"));
    let asked = match settled {
        true => meta.status != Status::Running,
        false => meta.status == Status::Ok && findings.is_empty(),
    };
    let (true, Some(by)) = (asked, found) else {
        return 0;
    };
    tally.saw(N5);
    let nothing = BTreeSet::new();
    let read = analyses.seen.get(by).and_then(|s| s.get(&meta.command));
    let done = trained.get(&meta.command).unwrap_or(&nothing);
    let mut unseen: Vec<i64> = done.difference(read.unwrap_or(&nothing)).copied().collect();
    if findings.contains(&Finding::LostRecords) {
        // What was never recorded is a finding of its own. What is there had to be seen.
        let there = disk.rows(dir, meta.command);
        unseen.retain(|step| there.contains(step));
    }
    if !unseen.is_empty() && excused(*by, meta.command) {
        return 1;
    }
    if !unseen.is_empty() {
        let has = match findings.is_empty() {
            true => "has no findings",
            false => "has findings",
        };
        let message = format!(
            "{dir} is {} and {has}, and its detectors never saw {} ({})",
            meta.status.word(),
            steps(unseen.len()),
            ranges(&unseen)
        );
        tally.fail(N5, dir, place, message);
    }
    0
}

/// `n7`: this record's version is its own.
fn one_version(tally: &mut Tally, disk: &Rebuilt, new: &Record, place: (i64, NodeId)) {
    let same = |r: &&Record| (&r.name, r.version) == (&new.name, new.version);
    let mut others = disk
        .records()
        .filter(|r| r.adapter != new.adapter)
        .filter(same);
    if let (Some(_), Some(other)) = (new.version, others.next()) {
        let message = format!("{new} and {other} have the same name and version");
        tally.fail(N7, format!("{new}"), place, message);
    }
}

/// `n7`: what was reported is what the registry has.
fn still_there(
    tally: &mut Tally,
    disk: &Rebuilt,
    reported: &BTreeMap<u64, Record>,
    place: (i64, NodeId),
) {
    for (command, record) in reported {
        if !disk.records().any(|r| r == record) {
            let message =
                format!("command {command} reported {record}, and the registry does not have it");
            tally.fail(N7, command, place, message);
        }
    }
}

/// `n8`, when something in the registry has changed.
fn have_files(tally: &mut Tally, disk: &Rebuilt, changed: &str, place: (i64, NodeId)) {
    if !changed.starts_with("registry/adapters/") && !changed.starts_with("registry/files/") {
        return;
    }
    for record in disk.records() {
        tally.saw(N8);
        if !disk.has_files(&record.adapter) {
            let message = format!("{record} is registered, and its files are not there");
            tally.fail(N8, &record.adapter, place, message);
        }
    }
}
