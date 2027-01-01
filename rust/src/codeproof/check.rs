//! The checks of ADR-0069 on one run of the log, from the trace alone. The checker rebuilds the log file and the lock
//! from the notes and judges them with its own reading of the format; it never asks the model's `file`, so it does not
//! share its mistakes.
//!
//! A check of kind `invariant` is something CodeProof's documents promise or, for `l1`, imply. The others are
//! hypotheses: a failure there is a question for the maintainer, not a broken promise.

use super::{CodeProofLog, Command, Entry, Kind, Note, State, Why};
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
const L4: usize = 3;
const L5: usize = 4;
const L6: usize = 5;
const L7: usize = 6;
const L7B: usize = 7;

const SPECS: [Spec; 8] = [
    Spec { id: "l1-reported-is-logged", kind: INVARIANT, title: "An append that reported success is in the log, whole and once, whatever happens later", observed_from: &["Exited", "EntryWritten", "NewlineWritten"] },
    Spec { id: "l2-one-lock-holder", kind: INVARIANT, title: "Two writers never hold the lock at once, and a live writer's lock is never removed", observed_from: &["LockTried", "TakenOver", "LockRemoved"] },
    Spec { id: "l3-log-stays-valid", kind: HYPOTHESIS, title: "A log that verified still verifies after an append that reported success", observed_from: &["LogRead", "NewlineWritten", "Exited"] },
    Spec { id: "l4-next-writer-goes-on", kind: HYPOTHESIS, title: "After a writer is killed, the next writer can append without repair by hand", observed_from: &["Killed", "Exited"] },
    Spec { id: "l5-revoked-key-stays-out", kind: INVARIANT, title: "No record that relies on a revoked key comes after the revocation", observed_from: &["EntryWritten", "Exited"] },
    Spec { id: "l6-unlogged-gate-fails", kind: HYPOTHESIS, title: "A gate that cannot log its decision never exits 0 or 3", observed_from: &["Exited"] },
    Spec { id: "l7-serial-seen-by-gate", kind: INVARIANT, title: "No gate logs a layer serial below one the log had, for that layer and key, when the gate read it", observed_from: &["GateRead", "EntryWritten", "Exited"] },
    Spec { id: "l7b-serial-order-in-log", kind: HYPOTHESIS, title: "No gate's decision comes after one with a higher serial for that layer and key, even when gates run at once", observed_from: &["EntryWritten"] },
];

/// The checks and the measurements of one run.
pub struct Checked {
    pub checks: Vec<Check>,
    pub measurements: Json,
}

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
}

/// The log as the notes say it was written: each line's writes in order, `false` for a half entry.
#[derive(Clone, Default)]
pub(super) struct Rebuilt {
    pub(super) lines: Vec<Vec<(Rc<Entry>, bool)>>,
    unended: bool,
    pub(super) exists: bool,
}

impl Rebuilt {
    pub(super) fn write(&mut self, entry: &Rc<Entry>, whole: bool) {
        self.exists = true;
        let piece = (Rc::clone(entry), whole);
        match self.lines.last_mut() {
            Some(line) if self.unended => line.push(piece),
            _ => self.lines.push(vec![piece]),
        }
        self.unended = true;
    }

    pub(super) fn newline(&mut self) {
        if !self.unended {
            self.lines.push(Vec::new());
        }
        self.unended = false;
    }

    /// The entries of the lines that are one entry and nothing else.
    pub(super) fn entries(&self) -> impl Iterator<Item = &Rc<Entry>> {
        self.lines.iter().filter_map(|line| match &line[..] {
            [(entry, true)] => Some(entry),
            _ => None,
        })
    }

    pub(super) fn state(&self) -> State {
        let entries: Vec<&Rc<Entry>> = self.entries().collect();
        if !self.exists {
            return State::None;
        }
        if entries.len() < self.lines.len() {
            return State::Unreadable;
        }
        let chained = entries.iter().enumerate().all(|(i, entry)| match i {
            0 => entry.seq == 0 && entry.parent.is_none(),
            _ => {
                let before = entries[i - 1];
                entry.seq == before.seq + 1
                    && entry.parent == Some(before.command)
                    && entry.at >= before.at
            }
        });
        let trusted =
            (0..entries.len()).all(|i| revoked_before(&entries[..i], entries[i]).is_none());
        if chained && trusted {
            State::Valid
        } else {
            State::Invalid
        }
    }

    /// How often an entry of this command stands alone and whole on a line.
    pub(super) fn count(&self, command: u64) -> usize {
        self.entries().filter(|e| e.command == command).count()
    }

    /// A killed writer's text that is not a line of its own.
    fn spoiled_by(&self, killed: &BTreeSet<u64>) -> Option<u64> {
        let bad = self
            .lines
            .iter()
            .filter(|line| !matches!(&line[..], [(_, true)]));
        bad.flatten()
            .map(|(entry, _)| entry.command)
            .find(|command| killed.contains(command))
    }
}

/// The revocation among `earlier` of the key `entry` relies on.
pub(super) fn revoked_before<'a>(
    earlier: &[&'a Rc<Entry>],
    entry: &Entry,
) -> Option<&'a Rc<Entry>> {
    if entry.record.kind == Kind::Revocation {
        return None;
    }
    let key = entry.record.key.as_ref()?;
    earlier
        .iter()
        .find(|e| e.record.kind == Kind::Revocation && e.record.key.as_ref() == Some(key))
        .copied()
}

/// The decision among `earlier` with the highest serial for the layer and key of this one.
pub(super) fn highest<'a>(
    earlier: impl Iterator<Item = &'a Rc<Entry>>,
    record: &super::Record,
) -> Option<&'a Rc<Entry>> {
    let (layer, _) = record.layer.as_ref()?;
    earlier
        .filter(|e| e.record.kind == Kind::Decision && e.record.key == record.key)
        .filter(|e| e.record.layer.as_ref().is_some_and(|(l, _)| l == layer))
        .max_by_key(|e| serial(&e.record))
}

pub(super) fn serial(record: &super::Record) -> Option<u64> {
    record.layer.as_ref().map(|(_, serial)| *serial)
}

/// Checks one run's trace. `faults` is how many kills and pauses the scenario asks for.
pub fn check(trace: &[TraceEvent<CodeProofLog>], faults: usize) -> Checked {
    let mut tally = Tally::default();
    let mut log = Rebuilt::default();
    let mut lines: BTreeMap<u64, Command> = BTreeMap::new();
    // The process whose lock file is there now, and the processes between creating a lock and being done with it.
    let mut lock: Option<u64> = None;
    let mut holding: BTreeSet<u64> = BTreeSet::new();
    let (mut exited, mut killed) = (BTreeSet::new(), BTreeSet::new());
    // The log's state when an append read it, and what a gate's log had for its layer.
    let mut read_as: BTreeMap<u64, State> = BTreeMap::new();
    // The log's state just after an append's own last write. What another writer does later is not its doing.
    let mut left_as: BTreeMap<u64, State> = BTreeMap::new();
    let mut seen_by_gate: BTreeMap<u64, Rc<Entry>> = BTreeMap::new();
    // Appends that reported success and are still in the log.
    let mut reported: BTreeSet<u64> = BTreeSet::new();
    let (mut struck, mut succeeded, mut refused, mut takeovers) = (0usize, 0u64, 0u64, 0u64);

    for event in trace {
        let TraceEvent::Observed(time, node, note) = event else {
            continue;
        };
        let (at, node) = (time.ticks() as i64, *node);
        match note {
            Note::Started { command, line } => {
                lines.insert(*command, line.clone());
            }
            Note::GateRead { command, .. } => {
                let record = lines.get(command).and_then(Command::record);
                if let Some(entry) = record.and_then(|r| highest(log.entries(), r)) {
                    seen_by_gate.insert(*command, Rc::clone(entry));
                }
            }
            Note::LockTried {
                command,
                created: true,
            } => {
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
                lock = Some(*command);
            }
            Note::TakenOver {
                command,
                removed: true,
            }
            | Note::LockRemoved {
                command,
                removed: true,
            } => {
                if let Some(owner) = lock.take() {
                    let ended = exited.contains(&owner) || killed.contains(&owner);
                    if owner != *command && !ended {
                        tally.fail(
                            L2,
                            at,
                            node,
                            format!("command {command} removes the lock of command {owner}, which is still running"),
                        );
                    }
                    if killed.contains(&owner) {
                        takeovers += 1;
                    }
                }
                if matches!(note, Note::LockRemoved { .. }) {
                    holding.remove(command);
                }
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
            Note::EntryWritten { entry, whole } => {
                if *whole {
                    let earlier: Vec<&Rc<Entry>> = log.entries().collect();
                    if entry.record.key.is_some()
                        && earlier.iter().any(|e| e.record.kind == Kind::Revocation)
                    {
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
                    if matches!(lines.get(&entry.command), Some(Command::Gate(..))) {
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
                }
                log.write(entry, *whole);
                still_logged(&mut tally, &mut reported, &log, at, node);
            }
            Note::NewlineWritten { command } => {
                log.newline();
                left_as.insert(*command, log.state());
                still_logged(&mut tally, &mut reported, &log, at, node);
            }
            Note::Paused { .. } => struck += 1,
            Note::Killed { command, .. } => {
                struck += 1;
                killed.insert(*command);
                holding.remove(command);
            }
            Note::Exited { command, code, why } => {
                exited.insert(*command);
                holding.remove(command);
                let line = lines.get(command);
                let Some(record) = line.and_then(Command::record) else {
                    continue;
                };
                let gate = matches!(line, Some(Command::Gate(..)));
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
                if !killed.is_empty() {
                    tally.saw(L4);
                }
                match why {
                    Why::Revoked => tally.saw(L5),
                    Why::RolledBack if record.layer.is_some() => tally.saw(L7),
                    _ => {}
                }
                if *code != 2 {
                    succeeded += 1;
                    tally.saw(L1);
                    reported.insert(*command);
                    still_logged(&mut tally, &mut reported, &log, at, node);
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
                    continue;
                }
                refused += 1;
                match (why, lock.filter(|owner| killed.contains(owner))) {
                    (Why::Locked, Some(owner)) => tally.fail(
                        L4,
                        at,
                        node,
                        format!("command {command} cannot take the lock that command {owner} left when it was killed"),
                    ),
                    (Why::Log(State::Unreadable), _) => {
                        if let Some(owner) = log.spoiled_by(&killed) {
                            tally.fail(
                                L4,
                                at,
                                node,
                                format!("command {command} cannot read the log after what command {owner} left when it was killed"),
                            );
                        }
                    }
                    _ => {}
                }
            }
            Note::DecisionWritten { .. }
            | Note::LockTried { .. }
            | Note::LockWritten { .. }
            | Note::HolderRead { .. }
            | Note::HolderReread { .. }
            | Note::TakenOver { .. }
            | Note::LockReread { .. }
            | Note::Synced { .. }
            | Note::Verified { .. } => {}
        }
    }

    let measurements = Json::object([
        ("commands_started", Json::int(lines.len() as u64)),
        ("appends_reported", Json::int(succeeded)),
        ("appends_refused", Json::int(refused)),
        ("writers_killed", Json::int(killed.len() as u64)),
        ("dead_locks_removed", Json::int(takeovers)),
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

/// `l1` for every append that has reported success; each is reported lost once.
fn still_logged(
    tally: &mut Tally,
    reported: &mut BTreeSet<u64>,
    log: &Rebuilt,
    at: i64,
    node: NodeId,
) {
    reported.retain(|command| {
        let times = log.count(*command);
        if times != 1 {
            tally.fail(
                L1,
                at,
                node,
                format!("command {command} reported success and is {times} entries of the log"),
            );
        }
        times == 1
    });
}

/// Each state of the log a reader noted, with what the checker's own reading of the same file gives.
#[cfg(test)]
pub(super) fn readings(trace: &[TraceEvent<CodeProofLog>]) -> Vec<(State, State)> {
    let mut log = Rebuilt::default();
    let mut out = Vec::new();
    for event in trace {
        match event {
            TraceEvent::Observed(_, _, Note::EntryWritten { entry, whole }) => {
                log.write(entry, *whole)
            }
            TraceEvent::Observed(_, _, Note::NewlineWritten { .. }) => log.newline(),
            TraceEvent::Observed(_, _, Note::Verified { state, .. }) => {
                out.push((*state, log.state()))
            }
            _ => {}
        }
    }
    out
}
