//! Negative controls for the Sandbox checks (ADR-0066 P1, ADR-0070): each place in `check.rs` that reports a violation
//! is shown to report one. The valid trace and the change to it are written by hand; the model did not produce them. They
//! show that a check speaks when its rule is broken, not that Sandbox or its model can break the rule.

use super::check::{check, Given};
use super::{
    Command, End, Ender, Model, Note, Reply, Row, SandboxAuthority, Scope, Start, Step,
    LEASE_EXPIRED, REFUSED_REVOKED, REVOKED, SUCCEEDED,
};
use crate::core::{NodeId, SimTime};
use crate::network::TraceEvent;
use crate::scenario::report::Check;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Trace = Vec<(i64, u32, Note)>;

pub(super) fn start(
    attempt: &str,
    fence: Option<u64>,
    lease: Option<i64>,
    hand_over: bool,
) -> Command {
    Command::Start(Start {
        attempt: attempt.into(),
        fence,
        lease,
        work: 100,
        outputs: 0,
        policy: 1,
        capability: None,
        mcp: 0,
        mcp_start: 0,
        hand_over,
    })
}

pub(super) fn sent(command: u64, line: Command) -> Note {
    Note::Sent { command, line }
}

pub(super) fn row(
    command: u64,
    row: Row,
    written: bool,
    end: Option<End>,
    until: Option<i64>,
) -> Note {
    Note::Row {
        command,
        row,
        written,
        end,
        until,
    }
}

pub(super) fn plain(command: u64, what: Row) -> Note {
    row(command, what, true, None, None)
}

pub(super) fn stop(command: u64, end: End) -> Note {
    row(command, Row::Stop, true, Some(end), None)
}

pub(super) fn launched(command: u64) -> Note {
    Note::Launched { command, policy: 1 }
}

pub(super) fn ended(run: u64, by: Ender) -> Note {
    Note::Ended { run, by }
}

pub(super) fn answered(command: u64, reply: Reply) -> Note {
    Note::Answered { command, reply }
}

fn renew(fence: u64) -> Command {
    Command::Renew { fence, ttl: 80 }
}

pub(super) fn revoke(scope: Scope) -> Command {
    Command::Revoke {
        scope,
        ticks: Some(400),
    }
}

pub(super) fn grant(attempt: &str) -> Command {
    Command::Grant {
        attempt: attempt.into(),
    }
}

/// Two hosts and eleven commands. Command 5 is what Sandbox does not do: it revokes while the log is down. Revocation 11
/// runs out before the attempt it covers has a result.
fn valid() -> Trace {
    let a1 = || "a1".to_string();
    vec![
        (1, 1, sent(1, start("a1", Some(1), Some(50), false))),
        (2, 1, Note::DaemonStarted),
        (4, 1, plain(1, Row::Start)),
        (5, 1, launched(1)),
        (6, 1, plain(1, Row::Ready)),
        (10, 1, sent(2, grant("a1"))),
        (11, 1, plain(2, Row::Granted)),
        (12, 1, Note::Granted { command: 2, run: 1 }),
        (13, 1, answered(2, Reply::Ok)),
        (15, 1, sent(3, renew(1))),
        (
            16,
            1,
            Note::Extended {
                command: 3,
                run: 1,
                until: 96,
            },
        ),
        (17, 1, row(3, Row::Renewed, true, None, Some(96))),
        (18, 1, answered(3, Reply::Ok)),
        (19, 1, sent(4, renew(9))),
        (20, 1, answered(4, Reply::Error)),
        (30, 1, Note::LogWritable(false)),
        (31, 1, sent(5, revoke(Scope::Attempt(a1())))),
        (32, 1, row(5, Row::Revoked, false, None, Some(431))),
        (33, 1, ended(1, Ender::Daemon)),
        (34, 1, answered(5, Reply::Ok)),
        (35, 1, Note::LogWritable(true)),
        (36, 1, stop(1, REVOKED)),
        (37, 1, answered(1, Reply::End(REVOKED))),
        (60, 2, sent(6, start("a2", Some(2), Some(50), true))),
        (61, 2, Note::DaemonStarted),
        (62, 2, plain(6, Row::Start)),
        (63, 2, launched(6)),
        (
            70,
            1,
            Note::Killed {
                command: 7,
                after: false,
                step: Step::Admit,
            },
        ),
        (71, 1, sent(7, start("a3", Some(3), None, false))),
        (72, 1, Note::DaemonStarted),
        (73, 1, plain(7, Row::Start)),
        (74, 1, launched(7)),
        (80, 1, ended(7, Ender::Itself)),
        (81, 1, stop(7, SUCCEEDED)),
        (82, 1, answered(7, Reply::End(SUCCEEDED))),
        (90, 1, sent(8, revoke(Scope::Workload))),
        (91, 1, row(8, Row::Revoked, true, None, Some(490))),
        (92, 1, answered(8, Reply::Ok)),
        (95, 1, sent(9, start("a3", Some(4), None, false))),
        (
            96,
            1,
            row(9, Row::Refused, true, Some(REFUSED_REVOKED), None),
        ),
        (97, 1, answered(9, Reply::End(REFUSED_REVOKED))),
        (98, 1, sent(10, grant("a3"))),
        (99, 1, answered(10, Reply::Error)),
        (106, 2, sent(11, revoke(Scope::Attempt("a2".into())))),
        (107, 2, row(11, Row::Revoked, true, None, Some(109))),
        (108, 2, answered(11, Reply::Ok)),
        (112, 2, ended(6, Ender::Daemon)),
        (113, 2, stop(6, LEASE_EXPIRED)),
        (114, 2, answered(6, Reply::End(LEASE_EXPIRED))),
    ]
}

/// The place of the one note at a tick; ticks are used once in the valid trace.
fn at(t: &Trace, tick: i64) -> usize {
    let places: Vec<usize> = (0..t.len()).filter(|i| t[*i].0 == tick).collect();
    assert_eq!(places.len(), 1, "tick {tick}");
    places[0]
}

pub(super) fn change(t: &mut Trace, tick: i64, note: Note) {
    let i = at(t, tick);
    t[i].2 = note;
}

pub(super) fn remove(t: &mut Trace, tick: i64) {
    let i = at(t, tick);
    t.remove(i);
}

/// Moves notes to just after the one at `after`, and to its tick.
pub(super) fn postpone(t: &mut Trace, ticks: &[i64], after: i64) {
    for tick in ticks.iter().rev() {
        let i = at(t, *tick);
        let (_, node, note) = t.remove(i);
        let i = t.iter().position(|n| n.0 == after).unwrap() + 1;
        t.insert(i, (after, node, note));
    }
}

/// Puts notes on host 1 just before the one at `tick`.
pub(super) fn insert(t: &mut Trace, tick: i64, notes: Vec<Note>) {
    let i = at(t, tick);
    let notes = notes.into_iter().map(|note| (tick, 1, note));
    t.splice(i..i, notes);
}

/// The log is down for the one note at `tick`.
fn without_log(t: &mut Trace, tick: i64) {
    insert(t, tick + 1, vec![Note::LogWritable(true)]);
    insert(t, tick, vec![Note::LogWritable(false)]);
}

/// The check, words of its message, the other checks the change also breaks, and the change to the valid trace.
type Control = (
    &'static str,
    &'static str,
    &'static [&'static str],
    fn(&mut Trace),
);

const CONTROLS: [Control; 20] = [
    (
        "b1-revoked-is-over",
        "succeeded after revocation 8 was reported done",
        &["b2-no-success-after-revoked-row", "b16-revoked-while-there"],
        |t| postpone(t, &[81, 82], 92),
    ),
    (
        "b1-revoked-is-over",
        "requested after revocation 8 was reported done, started",
        &[],
        |t| {
            change(t, 96, plain(9, Row::Start));
            change(t, 97, launched(9));
            let after = vec![ended(9, Ender::Daemon), answered(9, Reply::End(REVOKED))];
            insert(t, 98, after);
        },
    ),
    (
        "b2-no-success-after-revoked-row",
        "after the row of revocation 8",
        &["b16-revoked-while-there"],
        |t| postpone(t, &[81, 82], 91),
    ),
    (
        "b3-extension-has-its-row",
        "its row could not be written",
        &[],
        |t| change(t, 17, row(3, Row::Renewed, false, None, Some(96))),
    ),
    (
        "b4-failed-renewal-changes-nothing",
        "is reported failed and extended",
        &[],
        |t| change(t, 18, answered(3, Reply::Error)),
    ),
    (
        "b5-one-fenced-attempt",
        "started while fenced attempt 7 runs",
        &[],
        |t| {
            let line = start("a4", Some(5), None, false);
            let other = vec![
                sent(11, line),
                plain(11, Row::Start),
                launched(11),
                ended(11, Ender::Daemon),
            ];
            insert(t, 80, other);
        },
    ),
    (
        "b5-one-fenced-attempt",
        "with fence 1 after fence 1",
        &[],
        |t| change(t, 71, sent(7, start("a3", Some(1), None, false))),
    ),
    (
        "b6-ends-with-its-lease",
        "still ran 8 ticks after its lease",
        &[],
        |t| {
            for i in [at(t, 112), at(t, 113), at(t, 114)] {
                t[i].0 += 6;
            }
        },
    ),
    (
        "b7-nothing-new-without-a-log",
        "started without its row",
        &[],
        |t| {
            change(t, 73, row(7, Row::Start, false, None, None));
            insert(t, 80, vec![Note::LogWritable(true)]);
            insert(t, 73, vec![Note::LogWritable(false)]);
        },
    ),
    (
        "b7-nothing-new-without-a-log",
        "extended the lease while the log is down",
        &[],
        |t| without_log(t, 16),
    ),
    (
        "b7-nothing-new-without-a-log",
        "took effect in attempt 1 without its row",
        &[],
        |t| {
            without_log(t, 12);
            remove(t, 11);
        },
    ),
    (
        "b8-success-has-its-stop-row",
        "has no row that says so",
        &[],
        |t| remove(t, 81),
    ),
    ("b9-runs-under-its-policy", "runs under 2", &[], |t| {
        change(
            t,
            74,
            Note::Launched {
                command: 7,
                policy: 2,
            },
        );
    }),
    (
        "b10-revocable-without-a-log",
        "failed because the log is down",
        &[],
        |t| change(t, 34, answered(5, Reply::Error)),
    ),
    (
        "b11-one-host-at-a-time",
        "while attempt 1 runs on n1",
        &[],
        |t| postpone(t, &[33, 36, 37], 63),
    ),
    (
        "b12-no-grant-after-revocation",
        "after revocation 8 was reported done",
        &[],
        |t| {
            change(t, 99, answered(10, Reply::Ok));
            insert(t, 99, vec![plain(10, Row::Granted)]);
        },
    ),
    (
        "b13-granted-row-takes-effect",
        "is on record and had no effect",
        &[],
        |t| {
            remove(t, 12);
            change(t, 13, answered(2, Reply::Error));
        },
    ),
    ("b14-nothing-after-the-result", "and still runs", &[], |t| {
        postpone(t, &[80], 82)
    }),
    (
        "b15-no-orphan-beside-an-attempt",
        "which an earlier daemon left",
        &[],
        |t| {
            insert(t, 80, vec![ended(11, Ender::Itself)]);
            let line = start("a4", None, None, false);
            let left = vec![sent(11, line), plain(11, Row::Start), launched(11)];
            insert(t, 70, left);
        },
    ),
    (
        "b16-revoked-while-there",
        "although revocation 11 came on record while it was there",
        &[],
        |t| {
            change(t, 113, stop(6, SUCCEEDED));
            change(t, 114, answered(6, Reply::End(SUCCEEDED)));
        },
    ),
];

fn checks(trace: Trace) -> Vec<Check> {
    checks_of(Model::R5b294e4, 200, trace)
}

pub(super) fn checks_of(model: Model, horizon: i64, trace: Trace) -> Vec<Check> {
    let events: Vec<TraceEvent<SandboxAuthority>> = trace
        .into_iter()
        .map(|(tick, node, note)| {
            TraceEvent::Observed(SimTime::at(tick as u64), NodeId::of(node), note)
        })
        .collect();
    let given = Given {
        jitter: 0,
        horizon,
        faults: 0,
        model,
    };
    check(&events, &given).checks
}

pub(super) fn failures(checks: &[Check]) -> BTreeMap<&'static str, Vec<String>> {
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

/// An attempt that never ends is found at the end of the trace; a clock set back moves its lease's end, as Sandbox says.
#[test]
fn a_lease_is_judged_by_the_hosts_clock_and_to_the_end() {
    let mut trace = valid();
    trace.retain(|(tick, _, _)| *tick < 112);
    let id = "b6-ends-with-its-lease";
    assert!(failures(&checks(trace.clone())).contains_key(id));
    trace.push((111, 2, Note::ClockMoved { by: -100 }));
    assert_eq!(failures(&checks(trace.clone())), BTreeMap::new());
    trace.push((112, 2, Note::ClockMoved { by: 100 }));
    assert!(failures(&checks(trace)).contains_key(id));
}

/// By the host's clock a revocation is over, so what follows is not judged by it.
#[test]
fn an_expired_revocation_covers_nothing() {
    let mut trace = valid();
    let broken = "b1-revoked-is-over";
    CONTROLS[1].3(&mut trace);
    assert!(failures(&checks(trace.clone())).contains_key(broken));
    insert(&mut trace, 95, vec![Note::ClockMoved { by: 400 }]);
    assert_eq!(failures(&checks(trace.clone())), BTreeMap::new());
    // Set right after the request, the clock does not bring it back for that attempt; before the request it does.
    let mut late = trace.clone();
    insert(&mut late, 96, vec![Note::ClockMoved { by: -400 }]);
    assert_eq!(failures(&checks(late)), BTreeMap::new());
    let request = trace.iter().rposition(|n| n.0 == 95).unwrap();
    trace.insert(request, (95, 1, Note::ClockMoved { by: -400 }));
    assert!(failures(&checks(trace)).contains_key(broken));
}

/// A clock set back brings an expired revocation back for a result that is still open, not for one that is settled.
#[test]
fn a_settled_result_is_not_judged_by_a_clock_set_back_later() {
    let end = SUCCEEDED;
    let broken = "b1-revoked-is-over";
    let with = |settled: i64| {
        let mut trace = valid();
        trace.truncate(at(&trace, 95));
        trace.retain(|n| n.1 == 1);
        let rest = [
            (200, sent(9, start("a3", Some(4), None, false))),
            (201, plain(9, Row::Start)),
            (202, launched(9)),
            (210, ended(9, Ender::Itself)),
            (220, Note::ClockMoved { by: -400 }),
            (230, stop(9, SUCCEEDED)),
            (231, answered(9, Reply::End(SUCCEEDED))),
        ];
        trace.push((150, 1, Note::ClockMoved { by: 400 }));
        trace.extend(rest.map(|(tick, note)| (tick, 1, note)));
        let place = trace.iter().position(|n| n.0 > settled).unwrap();
        trace.insert(place, (settled, 1, Note::Settled { command: 9, end }));
        failures(&checks(trace))
    };
    assert_eq!(with(211), BTreeMap::new());
    assert!(with(221).contains_key(broken));
}

/// Two attempts of one name: a grant is judged by the one it went to.
#[test]
fn a_grant_is_judged_by_the_attempt_it_went_to() {
    let broken = "b12-no-grant-after-revocation";
    let with = |first: Option<&str>, second: Option<&str>, change: &dyn Fn(&mut Trace)| {
        let named = |capability: Option<&str>| {
            let Command::Start(mut line) = start("a3", None, None, false) else {
                unreachable!()
            };
            line.capability = capability.map(str::to_string);
            Command::Start(line)
        };
        let trace = [
            (1, sent(1, named(first))),
            (2, Note::DaemonStarted),
            (3, plain(1, Row::Start)),
            (4, launched(1)),
            (5, sent(2, named(second))),
            (6, plain(2, Row::Start)),
            (7, launched(2)),
            (8, ended(2, Ender::Itself)),
            (9, stop(2, SUCCEEDED)),
            (10, answered(2, Reply::End(SUCCEEDED))),
            (11, sent(3, revoke(Scope::Capability("c1".into())))),
            (12, row(3, Row::CapabilityRevoked, true, None, Some(500))),
            (13, answered(3, Reply::Ok)),
            (14, sent(4, grant("a3"))),
            (15, plain(4, Row::Granted)),
            (16, Note::Granted { command: 4, run: 1 }),
            (17, answered(4, Reply::Ok)),
        ];
        let mut trace = trace.map(|(tick, note)| (tick, 1, note)).to_vec();
        change(&mut trace);
        failures(&checks(trace)).contains_key(broken)
    };
    let (c1, asis) = (Some("c1"), |_: &mut Trace| {});
    assert!(!with(None, c1, &asis));
    assert!(with(c1, None, &asis));
    // Without its effect nobody can tell which one it was for, unless there is only one.
    let no_effect = |t: &mut Trace| remove(t, 16);
    assert!(!with(None, c1, &no_effect));
    let one_only = |t: &mut Trace| {
        t.retain(|n| !(5..=10).contains(&n.0));
        remove(t, 16);
    };
    assert!(with(c1, None, &one_only));
    // The revocation had run out when the daemon looked, and came back with the clock just before the row.
    let clock = |before_row: i64| {
        move |t: &mut Trace| {
            let set = |tick, by| (tick, 1, Note::ClockMoved { by });
            let asked = at(t, 14);
            t.insert(asked, set(13, 600));
            let place = at(t, before_row);
            t.insert(place, set(before_row, -600));
        }
    };
    assert!(!with(c1, None, &clock(15)));
    assert!(with(c1, None, &clock(14)));
}

/// Sandbox promises `b16` only since its ADR-076, so the reports of the first model stay as they were.
#[test]
fn the_first_model_is_not_judged_by_what_only_the_repair_promises() {
    let old = checks_of(Model::B5bd38c, 200, valid());
    let new = checks(valid());
    assert_eq!((old.len(), new.len()), (15, 16));
    assert!(old.iter().zip(&new).all(|(a, b)| a.id == b.id));
}
