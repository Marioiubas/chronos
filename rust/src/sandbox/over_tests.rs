//! Negative controls for `b17` to `b23`, as in `control_tests`: a hand-written trace of what Sandbox's `main` promises
//! for attempts that are over, and one change for every place that reports a failure.

use super::control_tests::{
    answered, change, checks_of, ended, failures, grant, insert, launched, plain, postpone, remove,
    revoke, row, sent, start, stop, Trace,
};
use super::{
    Ender, Model, Note, Reply, Row, Scope, AFTER_END, CANCELLED, LEASE_EXPIRED, REVOKED, SIGNALLED,
    SUCCEEDED, SUPERSEDED,
};
use crate::scenario::report::Check;
use std::collections::{BTreeMap, BTreeSet};

/// The owner answered it (trial T5): the revocation fails, and the attempt is stopped. So it fails here as well.
const B10: &str = "b10-revocable-without-a-log";

fn fence(command: u64, fence: u64) -> Note {
    let stored = true;
    Note::FenceStored {
        command,
        fence,
        stored,
    }
}

fn settled(command: u64, end: super::End) -> Note {
    Note::Settled { command, end }
}

fn server_ended(run: u64, by: Ender) -> Note {
    Note::ServerEnded { run, by }
}

/// Attempt 1 is stopped by a revocation that cannot be recorded, 3 loses its lease while its outputs are read, the
/// caller of 6 dies, 8 takes the fence from 7 and leaves an MCP server when it ends, and 9 waits for that.
fn valid() -> Trace {
    let events = vec![
        (1, sent(1, start("a1", Some(1), Some(50), false))),
        (2, Note::DaemonStarted),
        (3, fence(1, 1)),
        (4, plain(1, Row::Start)),
        (5, launched(1)),
        (6, plain(1, Row::Ready)),
        (7, Note::ServerAsked { run: 1 }),
        (8, Note::ServerStarted { run: 1 }),
        (10, Note::LogWritable(false)),
        (11, sent(2, revoke(Scope::Attempt("a1".into())))),
        (12, row(2, Row::Revoked, false, None, Some(411))),
        (13, ended(1, Ender::Enforcer)),
        (14, server_ended(1, Ender::Enforcer)),
        (15, answered(2, Reply::Error)),
        (16, Note::LogWritable(true)),
        (17, settled(1, CANCELLED)),
        (18, stop(1, CANCELLED)),
        (19, answered(1, Reply::End(CANCELLED))),
        (30, sent(3, start("a2", Some(2), Some(50), false))),
        (31, fence(3, 2)),
        (32, plain(3, Row::Start)),
        (33, launched(3)),
        (34, plain(3, Row::Ready)),
        (35, sent(4, grant("a2"))),
        (36, plain(4, Row::Granted)),
        (37, Note::Granted { command: 4, run: 3 }),
        (38, answered(4, Reply::Ok)),
        (39, ended(3, Ender::Itself)),
        (40, Note::ReadingBegan { command: 3 }),
        (82, Note::ReadingEnded { command: 3 }),
        (83, settled(3, LEASE_EXPIRED)),
        (84, sent(5, grant("a2"))),
        (85, answered(5, Reply::Error)),
        (86, stop(3, LEASE_EXPIRED)),
        (87, answered(3, Reply::End(LEASE_EXPIRED))),
        (100, sent(6, start("a3", None, None, false))),
        (101, plain(6, Row::Start)),
        (102, launched(6)),
        (103, plain(6, Row::Ready)),
        (104, Note::ServerStarted { run: 6 }),
        (105, Note::CallerDied { command: 6 }),
        (107, ended(6, Ender::Daemon)),
        (108, server_ended(6, Ender::Enforcer)),
        (109, settled(6, SIGNALLED)),
        (110, stop(6, SIGNALLED)),
        (111, answered(6, Reply::Lost)),
        (120, sent(7, start("a4", None, None, false))),
        (121, plain(7, Row::Start)),
        (122, launched(7)),
        (123, plain(7, Row::Ready)),
        (125, sent(8, start("a5", Some(5), None, false))),
        (126, fence(8, 5)),
        (127, ended(7, Ender::Enforcer)),
        (128, settled(7, SUPERSEDED)),
        (129, stop(7, SUPERSEDED)),
        (130, answered(7, Reply::End(SUPERSEDED))),
        (131, plain(8, Row::Start)),
        (132, launched(8)),
        (133, plain(8, Row::Ready)),
        (134, Note::ServerStarted { run: 8 }),
        (135, ended(8, Ender::Itself)),
        (136, settled(8, SUCCEEDED)),
        (137, stop(8, SUCCEEDED)),
        (138, answered(8, Reply::End(SUCCEEDED))),
        (325, server_ended(8, Ender::Enforcer)),
        (330, sent(9, start("a6", Some(6), None, false))),
        (331, fence(9, 6)),
        (332, plain(9, Row::Start)),
        (333, launched(9)),
        (340, ended(9, Ender::Itself)),
        (341, settled(9, SUCCEEDED)),
        (342, stop(9, SUCCEEDED)),
        (343, answered(9, Reply::End(SUCCEEDED))),
    ];
    let events = events.into_iter();
    events.map(|(tick, note)| (tick, 1, note)).collect()
}

/// What only this commit promises.
fn later(trace: Trace) -> Vec<Check> {
    checks_of(Model::M4ede5de, 1000, trace).split_off(16)
}

/// What fails, `b10` aside.
fn fails(trace: Trace) -> BTreeMap<&'static str, Vec<String>> {
    let mut failed = failures(&checks_of(Model::M4ede5de, 1000, trace));
    failed.remove(B10);
    failed
}

type Control = (&'static str, &'static str, fn(&mut Trace));

const CONTROLS: [Control; 11] = [
    (
        "b17-over-is-granted-nothing",
        "grant 5 went to attempt 3, which was past its lease",
        |t| {
            change(t, 85, answered(5, Reply::Ok));
            insert(t, 85, vec![plain(5, Row::Granted)]);
        },
    ),
    (
        "b18-over-is-ended-soon",
        "attempt 1 still ran 6 ticks after it was stopped",
        |t| postpone(t, &[13], 18),
    ),
    (
        "b19-over-cannot-succeed",
        "attempt 1 succeeded although it had been stopped",
        |t| {
            change(t, 18, stop(1, SUCCEEDED));
            change(t, 19, answered(1, Reply::End(SUCCEEDED)));
        },
    ),
    (
        "b19-over-cannot-succeed",
        "attempt 3 was decided to have succeeded after its lease",
        |t| change(t, 83, settled(3, SUCCEEDED)),
    ),
    (
        "b20-servers-end-too",
        "of attempt 1 still worked 6 ticks after that was stopped",
        |t| postpone(t, &[14], 18),
    ),
    (
        "b20-servers-end-too",
        "an MCP server was started for attempt 1 although that was stopped",
        |t| insert(t, 13, vec![Note::ServerAsked { run: 1 }]),
    ),
    (
        "b20-servers-end-too",
        "attempt 9 started while the MCP server of attempt 8 works",
        |t| postpone(t, &[325], 333),
    ),
    (
        "b21-an-end-has-its-row",
        "attempt 6 ended and its daemon wrote no row",
        |t| remove(t, 110),
    ),
    (
        "b22-over-is-read-no-further",
        "of attempt 3 were still read 6 ticks after it was past its lease",
        |t| postpone(t, &[82], 86),
    ),
    (
        "b23-unrecorded-is-not-claimed",
        "revocation 2 is reported done and has no row",
        |t| change(t, 15, answered(2, Reply::Ok)),
    ),
    (
        "b23-unrecorded-is-not-claimed",
        "attempt 1 is recorded as revoked and no revocation is on record",
        |t| change(t, 18, stop(1, REVOKED)),
    ),
];

#[test]
fn the_valid_trace_exercises_every_later_check_and_breaks_none() {
    assert_eq!(fails(valid()), BTreeMap::new());
    for check in later(valid()) {
        assert!(check.observations > 0, "{} is not exercised", check.id);
    }
}

#[test]
fn every_later_check_fails_on_a_trace_changed_to_break_it() {
    for (id, says, change) in CONTROLS {
        let mut trace = valid();
        change(&mut trace);
        let failed = fails(trace);
        let ids: Vec<&str> = failed.keys().copied().collect();
        assert_eq!(ids, [id], "{says}: {failed:?}");
        let messages = &failed[id];
        assert_eq!(messages.len(), 1, "{messages:?}");
        assert!(messages[0].contains(says), "{messages:?}");
    }
}

#[test]
fn no_later_check_and_no_reporting_place_is_without_a_control() {
    let covered: BTreeSet<&str> = CONTROLS.iter().map(|c| c.0).collect();
    let reported: BTreeSet<&str> = later(valid()).iter().map(|c| c.id).collect();
    assert_eq!(covered, reported);
    let source: String = include_str!("check/over.rs").split_whitespace().collect();
    // `row_on_tests` has the controls of the two places that belong to what `169912a` promises, and `once_tests` that of
    // the two that `5cf2305` does.
    let places = CONTROLS.len() + super::row_on_tests::NEW_PLACES + 2;
    assert_eq!(source.matches("tally.fail(").count(), places);
}

/// The same places report for every reason there is.
#[test]
fn every_reason_an_attempt_can_be_over_for_is_seen() {
    let b18 = "b18-over-is-ended-soon";
    let b20 = "b20-servers-end-too";
    let of = |change: &dyn Fn(&mut Trace)| {
        let mut trace = valid();
        change(&mut trace);
        fails(trace)
    };
    let superseded = of(&|t| postpone(t, &[127, 128, 129, 130], 132));
    assert!(superseded[b18][0].contains("after it was superseded"));
    let unheard = of(&|t| postpone(t, &[107, 108, 109, 110, 111], 120));
    assert!(unheard[b18][0].contains("after it was left by its caller"));
    assert!(unheard[b20][0].contains("after that was left by its caller"));
    let long = of(&|t| {
        t.retain(|(tick, _, _)| *tick < 325);
        t.push((135 + AFTER_END + 6, 1, server_ended(8, Ender::Itself)));
    });
    assert!(long[b20][0].contains("206 ticks after that was at its end"));
    // A revocation that ran out while the attempt was there still counts, and what never ends is found at the end.
    let grants = |t: &mut Trace| {
        let short = row(10, Row::Revoked, true, None, Some(106));
        let revocation = vec![sent(10, revoke(Scope::Workload)), short];
        insert(t, 105, revocation);
        insert(t, 109, vec![sent(11, grant("a3")), plain(11, Row::Granted)]);
    };
    let granted = of(&grants);
    assert!(granted["b17-over-is-granted-nothing"][0].contains("attempt 6, which was revoked"));
    let left = of(&|t| {
        t.retain(|(tick, _, _)| *tick < 107 && *tick > 87);
        t.insert(0, (88, 1, Note::DaemonStarted));
    });
    assert_eq!(left.keys().copied().collect::<Vec<_>>(), [b18, b20]);
    let unsaid = of(&|t| t.retain(|(tick, _, _)| *tick < 109 && *tick > 87));
    assert_eq!(
        unsaid.keys().copied().collect::<Vec<_>>(),
        ["b21-an-end-has-its-row"]
    );
}

/// Nothing is promised for what a dead daemon left, but what went on too long before that is still seen.
#[test]
fn a_dead_daemons_attempts_are_judged_up_to_its_death() {
    let killed = |tick: i64| {
        let mut trace = valid();
        trace.retain(|(tick, _, _)| *tick > 87 && *tick < 107);
        let step = super::Step::Supervise;
        let after = false;
        let note = Note::Killed {
            command: 6,
            after,
            step,
        };
        trace.push((tick, 1, note));
        fails(trace)
    };
    assert_eq!(killed(107), BTreeMap::new());
    assert!(killed(130).contains_key("b18-over-is-ended-soon"));
}

/// What the independent review got past the checks (EXP-0085): one trace for each.
#[test]
fn nothing_else_excuses_an_attempt_that_goes_on() {
    let of = |change: &dyn Fn(&mut Trace)| {
        let mut trace = valid();
        change(&mut trace);
        fails(trace)
    };
    let slowed = |command: u64| Note::Slowed {
        command,
        before: super::Step::Settle,
        ticks: 20,
    };
    let b18 = "b18-over-is-ended-soon";
    // Another command was held up, or the start itself before its caller died; and the start itself, after that.
    let late = |command: u64, at: i64| {
        of(&|t| {
            postpone(t, &[107, 108, 109, 110, 111], 120);
            let place = t.iter().position(|(tick, _, _)| *tick > at).unwrap();
            t.insert(place, (at, 1, slowed(command)));
        })
    };
    assert!(late(2, 14).contains_key(b18));
    assert!(late(6, 103).contains_key(b18));
    assert_eq!(late(6, 106), BTreeMap::new());
    // A revocation that had run out before the attempt was requested, unless the clock was set back since.
    let revoked = |by: i64| {
        of(&|t| {
            let short = row(10, Row::Revoked, true, None, Some(95));
            let revocation = vec![sent(10, revoke(Scope::Workload)), short];
            insert(t, 100, revocation);
            insert(t, 101, vec![Note::ClockMoved { by }]);
            change(t, 110, stop(6, REVOKED));
        })
    };
    let b23 = "b23-unrecorded-is-not-claimed";
    assert!(revoked(0)[b23][0].contains("attempt 6 is recorded as revoked"));
    assert!(!revoked(-20).contains_key(b23));
    // Only a normal end leaves the server a while.
    let killed = of(&|t| change(t, 135, ended(8, Ender::Daemon)));
    assert!(killed["b20-servers-end-too"][0].contains("190 ticks after that was killed"));
    // A fence that was taken after the attempt was requested and before its session.start row.
    let before = of(&|t| {
        let newer = sent(10, start("a9", Some(4), None, false));
        insert(t, 121, vec![newer, fence(10, 4)]);
        postpone(t, &[127, 128, 129, 130], 131);
    });
    assert!(before[b18][0].contains("attempt 7 still ran 9 ticks after it was superseded"));
}
