//! Negative controls for the repaired log's checks (ADR-0066 P1, ADR-0077): each place in `check.rs` that reports a
//! violation is shown to report one. The valid trace and the change to it are written by hand; the model did not produce
//! them. They show that a check speaks when its rule is broken, not that CodeProof or its model can break the rule.

use super::check::check;
use super::{Judged, Note, Part, RepairedLog, Step, Why};
use crate::codeproof::{Command, Entry, Kind, Record, State, Verdict, When};
use crate::core::{NodeId, SimTime};
use crate::network::TraceEvent;
use crate::scenario::report::Check;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// Each note with its tick.
type Trace = Vec<(i64, Note)>;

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

fn policy() -> Command {
    Command::Append(record(Kind::Policy, "k9", None))
}

fn add(trace: &mut Trace, notes: impl IntoIterator<Item = Note>) {
    for note in notes {
        let tick = trace.last().map_or(1, |(tick, _)| tick + 1);
        trace.push((tick, note));
    }
}

fn exited(command: u64, code: i64, why: Why) -> Note {
    Note::Exited { command, code, why }
}

fn started(command: u64, line: Command) -> Note {
    Note::Started { command, line }
}

fn killed(command: u64) -> Note {
    Note::Killed {
        command,
        when: When::Before,
        step: Step::WriteEntry,
    }
}

/// It creates the lock file and names itself, or finds the dead writer's and puts its name there.
fn locks(command: u64, dead: Option<u64>) -> Vec<Note> {
    let over = dead.is_some();
    let created = !over;
    let named = Note::LockNamed {
        command,
        over,
        whole: true,
    };
    let judged = dead.map_or(Judged::Own, Judged::Dead);
    let taken = Note::LockTaken {
        command,
        taken: true,
    };
    let judged = Note::LockJudged { command, judged };
    let tried = Note::LockTried { command, created };
    if over {
        vec![tried, taken, judged, named]
    } else {
        vec![tried, named, taken, judged]
    }
}

/// A command that takes the lock, adds the entry after `parent` and reports success.
fn logs(
    t: &mut Trace,
    command: u64,
    line: Command,
    seq: u64,
    parent: Option<u64>,
    dead: Option<u64>,
) {
    let record = line.record().unwrap().clone();
    let is_gate = matches!(line, Command::Gate(..));
    let state = State::Valid;
    add(t, [started(command, line)]);
    if is_gate {
        add(t, [Note::GateRead { command, state }]);
    }
    add(t, locks(command, dead));
    let entry = Rc::new(Entry {
        seq,
        at: seq as i64 * 10,
        parent,
        command,
        record,
    });
    add(
        t,
        [
            Note::LogRead { command, state },
            Note::LogOpened {
                command,
                created: seq == 0,
            },
            Note::EntryWritten {
                entry,
                fresh: false,
                part: Part::All,
            },
        ],
    );
    if is_gate {
        add(t, [Note::DecisionWritten { command }]);
    }
    add(
        t,
        [
            Note::LockReread { command, own: true },
            Note::LockRemoved {
                command,
                removed: true,
            },
            exited(command, 0, Why::Done),
        ],
    );
}

/// A gate; a writer killed while it holds the lock; a gate with a newer layer that takes the lock over; a revocation; an
/// approval with another key; a policy the disk refuses; and a writer killed after its entry, with one more after it.
fn valid() -> Trace {
    let mut t = Vec::new();
    logs(&mut t, 1, gate(3), 0, None, None);
    add(&mut t, [started(2, policy())]);
    add(&mut t, locks(2, None));
    add(&mut t, [killed(2)]);
    logs(&mut t, 3, gate(4), 1, Some(1), Some(2));
    let revokes = Command::Append(record(Kind::Revocation, "k2", None));
    logs(&mut t, 4, revokes, 2, Some(3), None);
    let approves = Command::Append(record(Kind::Approval, "k3", None));
    logs(&mut t, 5, approves, 3, Some(4), None);
    logs(&mut t, 6, policy(), 4, Some(5), None);
    let i = position(&t, |n| matches!(n, Note::Exited { command: 6, .. }));
    t[i].1 = exited(6, 2, Why::NotLogged);
    let i = position(&t, written_by(6));
    let tick = t[i].0;
    t.insert(i + 1, (tick, Note::TakenBack { command: 6 }));
    logs(&mut t, 7, policy(), 4, Some(5), None);
    let i = position(&t, |n| matches!(n, Note::Exited { command: 7, .. }));
    t[i].1 = killed(7);
    logs(&mut t, 8, policy(), 5, Some(7), None);
    t
}

fn position(trace: &Trace, which: impl Fn(&Note) -> bool) -> usize {
    trace
        .iter()
        .position(|(_, note)| which(note))
        .expect("a note to change")
}

fn written_by(command: u64) -> impl Fn(&Note) -> bool {
    move |n| matches!(n, Note::EntryWritten { entry, .. } if entry.command == command)
}

/// Changes the entry a command writes.
fn edit(trace: &mut Trace, command: u64, change: impl Fn(&mut Entry)) {
    let i = position(trace, written_by(command));
    if let Note::EntryWritten { entry, .. } = &mut trace[i].1 {
        change(Rc::make_mut(entry));
    }
}

fn after_log_read(trace: &mut Trace, of: u64, note: Note) {
    let i = position(
        trace,
        |n| matches!(n, Note::LogRead { command, .. } if *command == of),
    );
    let tick = trace[i].0;
    trace.insert(i + 1, (tick, note));
}

fn without(trace: &mut Trace, which: impl Fn(&Note) -> bool) {
    let i = position(trace, which);
    trace.remove(i);
}

/// Command 9 is killed with the lock, and command 10 is refused it after `waited` ticks.
fn refused_after(t: &mut Trace, whole: bool, waited: i64) {
    let over = false;
    add(
        t,
        [
            started(9, policy()),
            Note::LockTried {
                command: 9,
                created: true,
            },
            Note::LockNamed {
                command: 9,
                over,
                whole,
            },
            killed(9),
            started(10, policy()),
        ],
    );
    let tick = t.last().unwrap().0 + waited;
    t.push((tick, exited(10, 2, Why::Locked)));
}

/// One reporting place: the check, words only that place gives, the other checks the same change breaks, the change.
type Control = (
    &'static str,
    &'static str,
    &'static [&'static str],
    fn(&mut Trace),
);

const CONTROLS: [Control; 14] = [
    (
        "l1-reported-is-logged",
        "command 5 reported success and is 2 entries",
        &[],
        |t| {
            let again = t[position(t, written_by(5))].1.clone();
            add(t, [again]);
        },
    ),
    (
        "l2-one-lock-holder",
        "takes the lock while command 4 holds it",
        &[],
        |t| {
            let judged = Judged::Dead(4);
            after_log_read(t, 4, Note::LockJudged { command: 5, judged });
        },
    ),
    (
        "l2-one-lock-holder",
        "removes the lock file while command 4 holds the lock",
        &[],
        |t| {
            let removed = true;
            after_log_read(
                t,
                4,
                Note::LockRemoved {
                    command: 5,
                    removed,
                },
            );
        },
    ),
    (
        "l3-log-stays-valid",
        "command 8 reports success on a log that verified and was then INVALID",
        &[],
        |t| edit(t, 8, |e| e.at = 19),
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
        "command 9, a gate, exits 0 and its decision is no entry",
        // What a gate reports is an append like any other, and it has no decision file.
        &["l1-reported-is-logged", "l10-decision-is-logged"],
        |t| add(t, [started(9, gate(4)), exited(9, 0, Why::Done)]),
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
            without(t, |n| matches!(n, Note::GateRead { command: 3, .. }));
        },
    ),
    (
        "l8-refused-leaves-nothing",
        "command 8 exits 2 and has something in the log",
        &[],
        |t| {
            let i = position(t, |n| matches!(n, Note::Exited { command: 8, .. }));
            t[i].1 = exited(8, 2, Why::NotLogged);
        },
    ),
    (
        "l9-dead-lock-stops-nobody",
        "command 10 waited 60 ticks for the lock that command 9 left",
        &[],
        |t| refused_after(t, true, 60),
    ),
    (
        "l9-dead-lock-stops-nobody",
        "command 10 waited 560 ticks for the lock that command 9 left",
        &[],
        |t| refused_after(t, false, 560),
    ),
    (
        "l10-decision-is-logged",
        "command 3 hands out a decision that is no entry of the log",
        &[],
        |t| {
            let i = position(t, |n| matches!(n, Note::DecisionWritten { command: 3 }));
            let (_, note) = t.remove(i);
            after_log_read(t, 3, note);
        },
    ),
    (
        "l10-decision-is-logged",
        "command 3, a gate, exits 0 without its decision file",
        &[],
        |t| without(t, |n| matches!(n, Note::DecisionWritten { command: 3 })),
    ),
    (
        "l11-dead-entry-stops-nobody",
        "command 8 refuses the log after what command 7 left",
        &[],
        |t| {
            let i = position(t, written_by(7));
            if let Note::EntryWritten { part, .. } = &mut t[i].1 {
                *part = Part::Half;
            }
            without(t, written_by(8));
            let i = position(t, |n| matches!(n, Note::Exited { command: 8, .. }));
            t[i].1 = exited(8, 2, Why::Log(State::Unreadable));
        },
    ),
];

fn checks(trace: Trace) -> Vec<Check> {
    let events: Vec<TraceEvent<RepairedLog>> = trace
        .into_iter()
        .map(|(tick, note)| TraceEvent::Observed(SimTime::at(tick as u64), NodeId::of(1), note))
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
    // `l9` has one place and two limits.
    let places = source.matches("tally.fail(").count() + source.matches("self.fail(").count();
    assert_eq!(places, CONTROLS.len() - 1);
}

/// What counts as a promise kept: a short wait for a dead writer's lock, and what a command says it left.
#[test]
fn a_limit_that_is_documented_is_no_violation() {
    let changes: [fn(&mut Trace); 3] = [
        |t| refused_after(t, true, 40),
        |t| refused_after(t, false, 540),
        |t| {
            let i = position(t, |n| matches!(n, Note::Exited { command: 8, .. }));
            t[i].1 = exited(8, 2, Why::LeftInLog);
        },
    ];
    for (i, change) in changes.into_iter().enumerate() {
        let mut trace = valid();
        change(&mut trace);
        assert_eq!(failures(&checks(trace)), BTreeMap::new(), "{i}");
    }
}
