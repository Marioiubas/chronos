//! Negative controls for the log's checks (ADR-0066 P1, ADR-0069): each place in `check.rs` that reports a violation is
//! shown to report one. The valid trace and the change to it are written by hand; the model did not produce them. They
//! show that a check speaks when its rule is broken, not that CodeProof or its model can break the rule.

use super::check::check;
use super::{CodeProofLog, Command, Entry, Kind, Note, Record, State, Step, Verdict, When, Why};
use crate::core::{NodeId, SimTime};
use crate::network::TraceEvent;
use crate::scenario::report::Check;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

type Trace = Vec<Note>;

fn record(kind: Kind, key: &str, serial: Option<u64>) -> Record {
    Record {
        kind,
        key: Some(key.into()),
        layer: serial.map(|s| ("org".into(), s)),
    }
}

fn gate(serial: u64) -> Command {
    Command::Gate(Verdict::Accept, record(Kind::Decision, "k1", Some(serial)))
}

/// A command that takes the lock, adds the entry after `parent` and reports success.
fn logs(trace: &mut Trace, command: u64, line: Command, seq: u64, parent: Option<u64>, dead: bool) {
    let record = line.record().unwrap().clone();
    let is_gate = matches!(line, Command::Gate(..));
    let state = State::Valid;
    trace.push(Note::Started { command, line });
    if is_gate {
        trace.push(Note::GateRead { command, state });
    }
    if dead {
        let removed = true;
        trace.push(Note::TakenOver { command, removed });
    }
    let entry = Rc::new(Entry {
        seq,
        at: seq as i64 * 10,
        parent,
        command,
        record,
    });
    trace.extend([
        Note::LockTried {
            command,
            created: true,
        },
        Note::LogRead { command, state },
        Note::EntryWritten { entry, whole: true },
        Note::NewlineWritten { command },
        Note::LockReread { command, own: true },
        Note::LockRemoved {
            command,
            removed: true,
        },
        exited(command, 0, Why::Done),
    ]);
}

fn exited(command: u64, code: i64, why: Why) -> Note {
    Note::Exited { command, code, why }
}

fn killed(command: u64) -> Note {
    Note::Killed {
        command,
        when: When::Before,
        step: Step::WriteEntry,
    }
}

fn started(command: u64, line: Command) -> Note {
    Note::Started { command, line }
}

fn policy() -> Command {
    Command::Append(record(Kind::Policy, "k9", None))
}

/// A gate; a writer killed while it holds the lock; a gate with a newer layer that takes the lock over; a revocation;
/// and an approval with another key. It exercises every check and breaks none.
fn valid() -> Trace {
    let mut t = Vec::new();
    logs(&mut t, 1, gate(3), 0, None, false);
    t.push(started(2, policy()));
    t.push(Note::LockTried {
        command: 2,
        created: true,
    });
    t.push(killed(2));
    logs(&mut t, 3, gate(4), 1, Some(1), true);
    let revokes = Command::Append(record(Kind::Revocation, "k2", None));
    logs(&mut t, 4, revokes, 2, Some(3), false);
    let approves = Command::Append(record(Kind::Approval, "k3", None));
    logs(&mut t, 5, approves, 3, Some(4), false);
    t
}

fn position(trace: &Trace, which: impl Fn(&Note) -> bool) -> usize {
    trace.iter().position(which).expect("a note to change")
}

fn written_by(command: u64) -> impl Fn(&Note) -> bool {
    move |n| matches!(n, Note::EntryWritten { entry, .. } if entry.command == command)
}

/// Changes the entry a command writes.
fn edit(trace: &mut Trace, command: u64, change: impl Fn(&mut Entry)) {
    let i = position(trace, written_by(command));
    if let Note::EntryWritten { entry, .. } = &mut trace[i] {
        change(Rc::make_mut(entry));
    }
}

fn after_log_read(trace: &mut Trace, of: u64, note: Note) {
    let i = position(
        trace,
        |n| matches!(n, Note::LogRead { command, .. } if *command == of),
    );
    trace.insert(i + 1, note);
}

/// One reporting place: the check, words only that place gives, the other checks the same change breaks, the change.
type Control = (
    &'static str,
    &'static str,
    &'static [&'static str],
    fn(&mut Trace),
);

const CONTROLS: [Control; 10] = [
    (
        "l1-reported-is-logged",
        "command 5 reported success and is 2 entries",
        &[],
        |t| {
            let again = t[position(t, written_by(5))].clone();
            t.push(again);
        },
    ),
    (
        "l2-one-lock-holder",
        "takes the lock while command 4 holds it",
        &[],
        |t| {
            let created = true;
            after_log_read(
                t,
                4,
                Note::LockTried {
                    command: 5,
                    created,
                },
            );
        },
    ),
    (
        "l2-one-lock-holder",
        "removes the lock of command 4, which is still running",
        &[],
        |t| {
            let removed = true;
            after_log_read(
                t,
                4,
                Note::TakenOver {
                    command: 5,
                    removed,
                },
            );
        },
    ),
    (
        "l3-log-stays-valid",
        "command 5 reports success on a log that verified and was then INVALID",
        &[],
        |t| edit(t, 5, |e| e.at = 19),
    ),
    (
        "l4-next-writer-goes-on",
        "command 6 cannot take the lock that command 2 left",
        &[],
        |t| {
            let i = position(t, |n| matches!(n, Note::Killed { .. })) + 1;
            t.insert(i, exited(6, 2, Why::Locked));
            t.insert(i, started(6, policy()));
        },
    ),
    (
        "l4-next-writer-goes-on",
        "command 7 cannot read the log after what command 6 left",
        &[],
        |t| {
            let mut half = t[position(t, written_by(5))].clone();
            if let Note::EntryWritten { entry, whole } = &mut half {
                Rc::make_mut(entry).command = 6;
                *whole = false;
            }
            t.extend([
                started(6, policy()),
                half,
                killed(6),
                started(7, policy()),
                exited(7, 2, Why::Log(State::Unreadable)),
            ]);
        },
    ),
    (
        "l5-revoked-key-stays-out",
        "relies on key k3, which command 4 revoked before",
        // `audit verify-log` refuses such a log, so it does not verify either.
        &["l3-log-stays-valid"],
        |t| edit(t, 4, |e| e.record.key = Some("k3".into())),
    ),
    (
        "l6-unlogged-gate-fails",
        "command 6, a gate, exits 0 and its decision is no entry",
        // What a gate reports is an append like any other.
        &["l1-reported-is-logged"],
        |t| t.extend([started(6, gate(4)), exited(6, 0, Why::Done)]),
    ),
    (
        "l7-serial-seen-by-gate",
        "command 3 logs decision key k1 layer org@2, though it had read",
        &["l7b-serial-order-in-log"],
        |t| edit(t, 3, |e| e.record.layer = Some(("org".into(), 2))),
    ),
    (
        "l7b-serial-order-in-log",
        "command 3 logs decision key k1 layer org@2 after decision key k1 layer org@3",
        &[],
        |t| {
            edit(t, 3, |e| e.record.layer = Some(("org".into(), 2)));
            // The gate read the log before the newer layer was in it.
            t.retain(|n| !matches!(n, Note::GateRead { command: 3, .. }));
        },
    ),
];

fn checks(trace: Trace) -> Vec<Check> {
    let events: Vec<TraceEvent<CodeProofLog>> = trace
        .into_iter()
        .enumerate()
        .map(|(i, note)| TraceEvent::Observed(SimTime::at(i as u64), NodeId::of(1), note))
        .collect();
    check(&events, 0).checks
}

fn failures(checks: &[Check]) -> BTreeMap<&'static str, Vec<String>> {
    checks
        .iter()
        .filter(|c| !c.violations.is_empty())
        .map(|c| {
            let messages = c.violations.iter().map(|v| v.message.clone());
            (c.id, messages.collect())
        })
        .collect()
}

#[test]
fn the_valid_trace_exercises_every_check_and_breaks_none() {
    let checks = checks(valid());
    assert_eq!(failures(&checks), BTreeMap::new());
    for check in &checks {
        assert!(check.observations > 0, "{} is not exercised", check.id);
    }
}

#[test]
fn every_check_fails_on_a_trace_changed_to_break_it() {
    for (id, says, also, change) in CONTROLS {
        let mut trace = valid();
        change(&mut trace);
        let failed = failures(&checks(trace));
        let own = failed.get(id).cloned().unwrap_or_default();
        let hits = own.iter().filter(|m| m.contains(says)).count();
        assert_eq!(hits, 1, "{id}: {says:?} in {failed:?}");
        let expected: BTreeSet<&str> = also.iter().copied().chain([id]).collect();
        let ids: BTreeSet<&str> = failed.keys().copied().collect();
        assert_eq!(ids, expected, "{says}: {failed:?}");
    }
}

#[test]
fn no_check_and_no_reporting_place_is_without_a_control() {
    let covered: BTreeSet<&str> = CONTROLS.iter().map(|c| c.0).collect();
    let reported: BTreeSet<&str> = checks(valid()).iter().map(|c| c.id).collect();
    assert_eq!(covered, reported);
    let source: String = include_str!("check.rs").split_whitespace().collect();
    assert_eq!(source.matches("tally.fail(").count(), CONTROLS.len());
}

/// A block is no permission, so a gate that blocks without a log entry breaks l1 and not l6; an escalation does both.
#[test]
fn only_a_gate_that_may_let_a_change_through_breaks_l6() {
    for (code, l6) in [(0, true), (1, false), (3, true)] {
        let mut trace = valid();
        trace.extend([started(6, gate(4)), exited(6, code, Why::Done)]);
        let failed = failures(&checks(trace));
        assert!(failed.contains_key("l1-reported-is-logged"));
        assert_eq!(failed.contains_key("l6-unlogged-gate-fails"), l6, "{code}");
    }
}
