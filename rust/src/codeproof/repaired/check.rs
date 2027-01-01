//! The checks of ADR-0077 on one run of the repaired log, from the trace alone. The checker rebuilds the log and who has
//! the lock from the notes, with the reading of the format that the older model's checker has; it never asks the
//! model's `host` or `file`.
//!
//! An invariant is something CodeProof's documents promise at this commit. `l11` is a hypothesis: the documents say that
//! half an entry of a killed writer stops everybody.

use super::super::check::{highest, revoked_before, serial, Checked, Rebuilt};
use super::{Judged, Note, Part, RepairedLog, Why, SETTLE};
use crate::codeproof::{Command, Entry, Kind, State};
use crate::core::NodeId;
use crate::evidence::Json;
use crate::network::TraceEvent;
use crate::scenario::report::{Check, Classified, HYPOTHESIS, INVARIANT};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

struct Spec {
    id: &'static str,
    kind: &'static str,
    title: &'static str,
    observed_from: &'static [&'static str],
}

const L1: usize = 0;
const L2: usize = 1;
const L3: usize = 2;
const L5: usize = 3;
const L6: usize = 4;
const L7: usize = 5;
const L7B: usize = 6;
const L8: usize = 7;
const L9: usize = 8;
const L10: usize = 9;
const L11: usize = 10;

const SPECS: [Spec; 11] = [
    Spec { id: "l1-reported-is-logged", kind: INVARIANT, title: "An append that reported success is in the log, whole and once, whatever happens later", observed_from: &["Exited", "EntryWritten", "TakenBack"] },
    Spec { id: "l2-one-lock-holder", kind: INVARIANT, title: "Two writers never hold the lock at once, and a live writer's lock is never removed", observed_from: &["LockJudged", "LockRemoved"] },
    Spec { id: "l3-log-stays-valid", kind: INVARIANT, title: "A log that verified still verifies after an append that reported success", observed_from: &["LogRead", "EntryWritten", "Exited"] },
    Spec { id: "l5-revoked-key-stays-out", kind: INVARIANT, title: "No record that relies on a revoked key comes after the revocation", observed_from: &["EntryWritten", "Exited"] },
    Spec { id: "l6-unlogged-gate-fails", kind: INVARIANT, title: "A gate that cannot log its decision never exits 0 or 3", observed_from: &["Exited"] },
    Spec { id: "l7-serial-seen-by-gate", kind: INVARIANT, title: "No gate logs a layer serial below one the log had, for that layer and key, when the gate read it", observed_from: &["GateRead", "EntryWritten", "Exited"] },
    Spec { id: "l7b-serial-order-in-log", kind: INVARIANT, title: "No gate's decision comes after one with a higher serial for that layer and key, even when gates run at once", observed_from: &["EntryWritten"] },
    Spec { id: "l8-refused-leaves-nothing", kind: INVARIANT, title: "A command that exits 2 has nothing in the log, unless it says so", observed_from: &["Exited", "EntryWritten", "TakenBack"] },
    Spec { id: "l9-dead-lock-stops-nobody", kind: INVARIANT, title: "A killed writer's lock file refuses nobody: at once if it names the writer, after five seconds if it does not", observed_from: &["Killed", "LockJudged", "Exited"] },
    Spec { id: "l10-decision-is-logged", kind: INVARIANT, title: "A gate's decision file is there only if its decision is in the log, and always if it exits 0, 1 or 3", observed_from: &["DecisionWritten", "Exited"] },
    Spec { id: "l11-dead-entry-stops-nobody", kind: HYPOTHESIS, title: "What a killed writer left in the log keeps nobody from appending", observed_from: &["Killed", "EntryWritten", "Exited"] },
];

/// How long a refused writer may have met a dead writer's lock without a fault: a few tries, in ticks.
const SLACK: i64 = 50;

#[derive(Default)]
struct Tally {
    observations: [u64; SPECS.len()],
    violations: [Vec<Classified>; SPECS.len()],
}

impl Tally {
    fn saw(&mut self, check: usize) {
        self.observations[check] += 1;
    }

    fn fail(&mut self, check: usize, tick: i64, node: NodeId, message: String) {
        let id = SPECS[check].id;
        self.violations[check].push(Classified {
            tick: Some(tick),
            node: Some(node.to_string()),
            rule: id,
            family: id,
            message: format!("t={tick} {node}: {message}"),
        });
    }

    /// `l1` for every append that has reported success; each is reported lost once.
    fn still_logged(&mut self, reported: &mut BTreeSet<u64>, log: &Rebuilt, at: i64, node: NodeId) {
        reported.retain(|command| {
            let times = log.count(*command);
            if times != 1 {
                self.fail(
                    L1,
                    at,
                    node,
                    format!("command {command} reported success and is {times} entries of the log"),
                );
            }
            times == 1
        });
    }
}

/// The lock file at the path: who wrote or made it last, and whether that name is whole.
#[derive(Clone, Copy)]
struct Left {
    by: u64,
    named: bool,
}

/// Checks one run's trace. `faults` is how many kills, pauses and disk errors the scenario asks for.
pub fn check(trace: &[TraceEvent<RepairedLog>], faults: usize) -> Checked {
    let mut tally = Tally::default();
    let mut log = Rebuilt::default();
    let mut log_before = Rebuilt::default();
    let mut lines: BTreeMap<u64, (i64, Command)> = BTreeMap::new();
    let mut lock: Option<Left> = None;
    let mut holding: BTreeSet<u64> = BTreeSet::new();
    let mut killed: BTreeMap<u64, i64> = BTreeMap::new();
    let mut paused: BTreeMap<u64, i64> = BTreeMap::new();
    // The log's state when an append read it, and just after its own write.
    let mut read_as: BTreeMap<u64, State> = BTreeMap::new();
    let mut left_as: BTreeMap<u64, State> = BTreeMap::new();
    // Whose write made a log that verified one that does not.
    let mut broken_by: Option<u64> = None;
    let mut wrote: BTreeSet<u64> = BTreeSet::new();
    let mut seen_by_gate: BTreeMap<u64, Rc<Entry>> = BTreeMap::new();
    let mut reported: BTreeSet<u64> = BTreeSet::new();
    let mut decided: BTreeSet<u64> = BTreeSet::new();
    let (mut struck, mut succeeded, mut refused, mut takeovers) = (0usize, 0u64, 0u64, 0u64);

    for event in trace {
        let TraceEvent::Observed(time, node, note) = event else {
            continue;
        };
        let (at, node) = (time.ticks() as i64, *node);
        match note {
            Note::Started { command, line } => {
                lines.insert(*command, (at, line.clone()));
            }
            Note::GateRead { command, .. } => {
                let record = lines.get(command).and_then(|(_, line)| line.record());
                if let Some(entry) = record.and_then(|r| highest(log.entries(), r)) {
                    seen_by_gate.insert(*command, Rc::clone(entry));
                }
            }
            Note::LockTried {
                command,
                created: true,
            } => {
                lock = Some(Left {
                    by: *command,
                    named: false,
                });
            }
            Note::LockNamed {
                command,
                over,
                whole,
            } => {
                // A name put into a file that is no longer at the path changes nothing there.
                if let Some(left) = lock.as_mut().filter(|l| *over || l.by == *command) {
                    (left.by, left.named) = (*command, *whole);
                }
            }
            Note::LockJudged { command, judged } => {
                let dead = match judged {
                    Judged::Own => false,
                    Judged::Dead(_) | Judged::Settled => {
                        lock.is_some_and(|left| killed.contains_key(&left.by))
                    }
                    Judged::Elsewhere | Judged::Unsettled => continue,
                };
                if dead {
                    takeovers += 1;
                    tally.saw(L9);
                }
                tally.saw(L2);
                if let Some(other) = holding.first() {
                    tally.fail(
                        L2,
                        at,
                        node,
                        format!("command {command} takes the lock while command {other} holds it"),
                    );
                }
                holding.insert(*command);
            }
            Note::LockRemoved {
                command,
                removed: true,
            } => {
                holding.remove(command);
                if let Some(other) = holding.first() {
                    tally.fail(
                        L2,
                        at,
                        node,
                        format!("command {command} removes the lock file while command {other} holds the lock"),
                    );
                }
                lock = None;
            }
            Note::LockRemoved { command, .. }
            | Note::LockReread {
                command,
                own: false,
            } => {
                holding.remove(command);
            }
            Note::LogRead { command, .. } => {
                read_as.insert(*command, log.state());
            }
            Note::LogOpened { .. } => log.exists = true,
            Note::EntryWritten { entry, fresh, part } => {
                if *part != Part::Half {
                    judge_entry(&mut tally, &log, &lines, &seen_by_gate, entry, at, node);
                }
                let verified = matches!(log.state(), State::None | State::Valid);
                log_before = log.clone();
                if *fresh {
                    log.newline();
                }
                log.write(entry, *part != Part::Half);
                if *part == Part::All {
                    log.newline();
                }
                left_as.insert(entry.command, log.state());
                wrote.insert(entry.command);
                match log.state() {
                    State::Valid => broken_by = None,
                    _ if verified => broken_by = Some(entry.command),
                    _ => {}
                }
                tally.still_logged(&mut reported, &log, at, node);
            }
            Note::TakenBack { .. } => {
                log = std::mem::take(&mut log_before);
                broken_by = None;
                tally.still_logged(&mut reported, &log, at, node);
            }
            Note::DecisionWritten { command } => {
                decided.insert(*command);
                tally.saw(L10);
                if log.count(*command) != 1 {
                    tally.fail(
                        L10,
                        at,
                        node,
                        format!(
                            "command {command} hands out a decision that is no entry of the log"
                        ),
                    );
                }
            }
            Note::Paused { command, ticks, .. } => {
                struck += 1;
                *paused.entry(*command).or_default() += ticks;
            }
            Note::Failed { .. } => struck += 1,
            Note::Killed { command, .. } => {
                struck += 1;
                killed.insert(*command, at);
                holding.remove(command);
            }
            Note::Exited { command, code, why } => {
                holding.remove(command);
                let Some((started, line)) = lines.get(command) else {
                    continue;
                };
                let Some(record) = line.record() else {
                    continue;
                };
                let gate = matches!(line, Command::Gate(..));
                if gate {
                    tally.saw(L6);
                    if matches!(code, 0 | 3) && log.count(*command) == 0 {
                        tally.fail(
                            L6,
                            at,
                            node,
                            format!("command {command}, a gate, exits {code} and its decision is no entry of the log"),
                        );
                    }
                }
                if wrote.iter().any(|c| killed.contains_key(c)) {
                    tally.saw(L11);
                }
                match why {
                    Why::Revoked => tally.saw(L5),
                    Why::RolledBack if record.layer.is_some() => {
                        tally.saw(L7);
                        tally.saw(L7B);
                    }
                    _ => {}
                }
                if *code != 2 {
                    succeeded += 1;
                    tally.saw(L1);
                    reported.insert(*command);
                    tally.still_logged(&mut reported, &log, at, node);
                    if matches!(read_as.get(command), Some(State::None | State::Valid)) {
                        tally.saw(L3);
                        let state = left_as.get(command).copied().unwrap_or(State::None);
                        if state != State::Valid {
                            tally.fail(
                                L3,
                                at,
                                node,
                                format!("command {command} reports success on a log that verified and was then {}", state.word()),
                            );
                        }
                    }
                    if gate && !decided.contains(command) {
                        tally.fail(
                            L10,
                            at,
                            node,
                            format!(
                                "command {command}, a gate, exits {code} without its decision file"
                            ),
                        );
                    }
                    continue;
                }
                refused += 1;
                if *why != Why::LeftInLog {
                    tally.saw(L8);
                    let pieces = log.lines.iter().flatten();
                    if pieces.filter(|(e, _)| e.command == *command).count() > 0 {
                        tally.fail(
                            L8,
                            at,
                            node,
                            format!("command {command} exits 2 and has something in the log that it does not name"),
                        );
                    }
                }
                let dead = lock.and_then(|left| killed.get(&left.by).map(|death| (left, *death)));
                match (why, dead) {
                    (Why::Locked, Some((left, death))) if holding.is_empty() => {
                        let met = at - death.max(*started);
                        let waited = met - paused.get(command).copied().unwrap_or(0);
                        let enough = if left.named { SLACK } else { SETTLE + SLACK };
                        if waited > enough {
                            tally.saw(L9);
                            tally.fail(
                                L9,
                                at,
                                node,
                                format!("command {command} waited {waited} ticks for the lock that command {} left when it was killed", left.by),
                            );
                        }
                    }
                    (Why::Log(State::Invalid | State::Unreadable), _) => {
                        if let Some(owner) = broken_by.filter(|c| killed.contains_key(c)) {
                            tally.fail(
                                L11,
                                at,
                                node,
                                format!("command {command} refuses the log after what command {owner} left when it was killed"),
                            );
                        }
                    }
                    _ => {}
                }
            }
            Note::LockTried { .. }
            | Note::LockTaken { .. }
            | Note::LockReread { .. }
            | Note::ClockBehind { .. }
            | Note::DecisionPrepared { .. }
            | Note::Synced { .. }
            | Note::Verified { .. } => {}
        }
    }

    let measurements = Json::object([
        ("commands_started", Json::int(lines.len() as u64)),
        ("appends_reported", Json::int(succeeded)),
        ("appends_refused", Json::int(refused)),
        ("writers_killed", Json::int(killed.len() as u64)),
        ("dead_locks_taken_over", Json::int(takeovers)),
        ("log_lines", Json::int(log.lines.len() as u64)),
        (
            "faults_not_struck",
            Json::int(faults.saturating_sub(struck) as u64),
        ),
    ]);
    let checks = SPECS
        .iter()
        .zip(tally.observations.into_iter().zip(tally.violations))
        .map(|(spec, (observations, violations))| Check {
            id: spec.id,
            kind: spec.kind,
            title: spec.title,
            observed_from: spec.observed_from.to_vec(),
            observations,
            violations,
        })
        .collect();
    Checked {
        checks,
        measurements,
    }
}

/// `l5`, `l7` and `l7b` for an entry that comes after those of `log`.
fn judge_entry(
    tally: &mut Tally,
    log: &Rebuilt,
    lines: &BTreeMap<u64, (i64, Command)>,
    seen_by_gate: &BTreeMap<u64, Rc<Entry>>,
    entry: &Rc<Entry>,
    at: i64,
    node: NodeId,
) {
    let earlier: Vec<&Rc<Entry>> = log.entries().collect();
    if entry.record.key.is_some() && earlier.iter().any(|e| e.record.kind == Kind::Revocation) {
        tally.saw(L5);
    }
    if let Some(revocation) = revoked_before(&earlier, entry) {
        tally.fail(
            L5,
            at,
            node,
            format!(
                "command {} logs a record that relies on key {}, which command {} revoked before",
                entry.command,
                entry.record.key.as_deref().unwrap_or_default(),
                revocation.command
            ),
        );
    }
    if !matches!(lines.get(&entry.command), Some((_, Command::Gate(..)))) {
        return;
    }
    let own = serial(&entry.record);
    if let Some(seen) = seen_by_gate.get(&entry.command) {
        tally.saw(L7);
        if serial(&seen.record) > own {
            tally.fail(
                L7,
                at,
                node,
                format!(
                    "command {} logs {}, though it had read {} by command {}",
                    entry.command, entry.record, seen.record, seen.command
                ),
            );
        }
    }
    if let Some(before) = highest(earlier.iter().copied(), &entry.record) {
        tally.saw(L7B);
        if serial(&before.record) > own {
            tally.fail(
                L7B,
                at,
                node,
                format!(
                    "command {} logs {} after {} by command {}",
                    entry.command, entry.record, before.record, before.command
                ),
            );
        }
    }
}

/// Each state of the log a reader noted, with what the checker's own reading of the same file gives.
#[cfg(test)]
pub(super) fn readings(trace: &[TraceEvent<RepairedLog>]) -> Vec<(State, State)> {
    let (mut log, mut before) = (Rebuilt::default(), Rebuilt::default());
    let mut out = Vec::new();
    for event in trace {
        let TraceEvent::Observed(_, _, note) = event else {
            continue;
        };
        match note {
            Note::LogOpened { .. } => log.exists = true,
            Note::EntryWritten { entry, fresh, part } => {
                before = log.clone();
                if *fresh {
                    log.newline();
                }
                log.write(entry, *part != Part::Half);
                if *part == Part::All {
                    log.newline();
                }
            }
            Note::TakenBack { .. } => log = before.clone(),
            Note::Verified { state, .. } => out.push((*state, log.state())),
            _ => {}
        }
    }
    out
}
