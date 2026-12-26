//! The model of `169912a`, Sandbox's repair of trials T19 to T21 (its ADR-088, "In Force from the Row On"), on the
//! scenarios of the earlier models and on its own; and the negative controls of what this commit was the first to
//! promise. `5cf2305` keeps all of it, so its model is held to the same.

use super::control_tests::{
    answered, change, checks_of, ended, failures, grant, insert, launched, plain, revoke, row,
    sent, start, stop, Trace,
};
use super::merged_tests::{broken, drawn};
use super::scenario::{limitations, run, AuthorityScenario};
use super::tests::{as_expected, failed, Expected};
use super::{
    Command, End, Ender, Model, Note, Repair, Reply, Row, Scope, Step, LEASE_EXPIRED, REVOKED,
    SUCCEEDED, SUPERSEDED,
};
use crate::evidence::Json;
use crate::network::TraceEvent;
use std::collections::{BTreeMap, BTreeSet};

const NEW: Model = Model::R169912a;
/// The commits that have its repairs.
const BOTH: [Model; 2] = [NEW, Model::M5cf2305];
const B10: &str = "b10-revocable-without-a-log";
const B16: &str = "b16-revoked-while-there";
const B18: &str = "b18-over-is-ended-soon";
const B23: &str = "b23-unrecorded-is-not-claimed";
const B24: &str = "b24-over-is-not-launched";
const B25: &str = "b25-no-revocation-waits-for-a-file";

macro_rules! committed {
    ($name:literal) => {
        include_str!(concat!("../../scenarios/sandbox/", $name, ".json"))
    };
}

fn read(text: &str, model: Model) -> AuthorityScenario {
    AuthorityScenario::read_as(&Json::parse(text).unwrap(), model).unwrap()
}

/// What was seen on the real program at this commit, on Linux (EXP-0086): the same three trials, a later attempt that is
/// left alone, and a refusal that leaves nothing on record.
#[test]
fn what_failed_before_holds() {
    let cases: [Expected; 5] = [
        (
            committed!("t19-server-of-a-refused-attempt"),
            "1:refused/launch_refused log:1.session.start",
            &[],
        ),
        (
            committed!("t20-revocation-waits-for-its-file"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.session.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("t20-capability-waits-for-its-file"),
            "1:cancelled/revoked 2:ok log:1.session.start,1.session.ready,2.capability.revoked,1.session.stop",
            &[],
        ),
        (
            committed!("t20-ends-a-later-attempt"),
            "1:ok 2:succeeded log:1.session.revoked,2.session.start,2.session.ready,2.session.stop",
            &[],
        ),
        (
            committed!("t21-granted-while-it-starts"),
            "1:succeeded 2:done 3:error log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
    ];
    for model in BOTH {
        as_expected(model, &cases);
    }
}

/// What came with the repairs.
#[test]
fn its_own_scenarios_come_out_as_written() {
    let cases: [Expected; 8] = [
        (
            committed!("row-second-revocation"),
            "1:cancelled/revoked 2:cancelled/revoked 3:ok 4:ok log:1.session.start,1.session.ready,2.session.start,2.session.ready,3.session.revoked,1.session.stop,4.session.revoked,2.session.stop",
            &[],
        ),
        (
            committed!("row-revoked-beside-a-fence"),
            "1:cancelled/superseded 2:succeeded 3:ok log:1.session.start,1.session.ready,3.session.revoked,1.session.stop,2.session.start,2.session.ready,2.session.stop",
            &[],
        ),
        (
            committed!("row-over-before-its-launch"),
            "1:refused/lease_expired log:1.session.start,1.launch_refused",
            &[],
        ),
        (
            committed!("row-server-asked-for-in-time"),
            "1:succeeded log:1.session.start,1.session.ready,1.session.stop",
            &[],
        ),
        (
            committed!("row-ran-out-before-its-row"),
            "1:ok 2:succeeded log:2.session.start,2.session.ready,1.session.revoked,2.session.stop",
            &[],
        ),
        (
            committed!("row-fence-after-the-last-look"),
            "1:succeeded 2:succeeded log:1.session.start,1.session.ready,1.session.stop,2.session.start,2.session.ready,2.session.stop",
            &[],
        ),
        (
            committed!("row-refused-before-its-fence"),
            "1:succeeded 2:refused/revoked 3:ok log:1.session.start,1.session.ready,3.session.revoked,2.launch_refused,1.session.stop",
            &[],
        ),
        // The earlier model launches it, and its thread ends it at its first look.
        (
            committed!("over-revoked-after-its-program-was-read"),
            "1:refused/revoked 2:ok log:2.session.revoked,1.session.start,1.launch_refused",
            &[],
        ),
    ];
    // The first one's rows can come in another order at `5cf2305`; see `once_tests`.
    as_expected(NEW, &cases[..1]);
    for model in BOTH {
        as_expected(model, &cases[1..]);
    }
}

/// Every other scenario of the earlier models: what failed there still does, and nothing else.
#[test]
fn what_was_left_is_still_left() {
    const TO_THE_LOG: &[&str] = &[B10];
    let left: [(&str, &[&str]); 22] = [
        (committed!("t5-revoked-without-a-log"), TO_THE_LOG),
        (committed!("over-stopped-and-requested-again"), TO_THE_LOG),
        (committed!("over-stopped-by-its-capability"), TO_THE_LOG),
        (
            committed!("over-orphan-past-its-lease"),
            &["b6-ends-with-its-lease", "b14-nothing-after-the-result"],
        ),
        (
            committed!("untried-daemon-stands-still"),
            &["b6-ends-with-its-lease", "b11-one-host-at-a-time"],
        ),
        (
            committed!("untried-macos-killed-before-ready"),
            &["b14-nothing-after-the-result"],
        ),
        (
            committed!("untried-renewal-answer-lost"),
            &["b11-one-host-at-a-time"],
        ),
        (
            committed!("old-x1-clock-behind"),
            &["b11-one-host-at-a-time"],
        ),
        (committed!("t7-ready-row-waits"), &[]),
        (committed!("t9-call-of-a-revoked-attempt"), &[]),
        (committed!("t10-granted-after-it-ran-out"), &[]),
        (committed!("t11-caller-dies-while-it-starts"), &[]),
        (committed!("t13-revoked-while-read-for-long"), &[]),
        (committed!("over-server-starts-too-late"), &[]),
        (committed!("over-server-starts-late"), &[]),
        (committed!("over-the-older-one-is-not-gone"), &[]),
        (committed!("over-restart-beside-a-call"), &[]),
        (committed!("control-hand-over"), &[]),
        (committed!("control-grant"), &[]),
        (committed!("fix-result-first"), &[]),
        (committed!("fix-fence-while-read"), &[]),
        (committed!("fix-capability-after-restart"), &[]),
    ];
    for (text, fails) in left {
        for scenario in BOTH.map(|model| read(text, model)) {
            assert_eq!(failed(&run(&scenario).unwrap()), fails, "{}", scenario.name);
        }
    }
}

/// Every event of the run after its step's tick, as text.
fn notes(scenario: &AuthorityScenario) -> Vec<String> {
    let run = run(scenario).unwrap();
    let notes = run.network.trace().iter().filter_map(|e| match e {
        TraceEvent::Observed(_, _, note) => Some(note.to_string()),
        _ => None,
    });
    notes.collect()
}

fn without(text: &str, repair: Repair, model: Model) -> AuthorityScenario {
    AuthorityScenario {
        without: BTreeSet::from([repair]),
        ..read(text, model)
    }
}

/// Each repair of this commit, taken away alone, brings a failure back.
#[test]
fn each_of_its_repairs_is_needed() {
    let needed: [(Repair, &str, &[&str]); 7] = [
        (
            Repair::NoteFirst,
            committed!("t20-revocation-waits-for-its-file"),
            &[B18, "b20-servers-end-too"],
        ),
        (
            Repair::RefusedEndsServers,
            committed!("t19-server-of-a-refused-attempt"),
            &["b20-servers-end-too"],
        ),
        (
            Repair::GrantAsksRegistered,
            committed!("t21-granted-while-it-starts"),
            &["b13-granted-row-takes-effect"],
        ),
        (
            Repair::GateBeforeFile,
            committed!("row-second-revocation"),
            &[B25],
        ),
        (
            Repair::AsksBeforeLaunch,
            committed!("row-over-before-its-launch"),
            &[B24],
        ),
        (
            Repair::AsksBeforeLaunch,
            committed!("row-server-asked-for-in-time"),
            &[B24],
        ),
        (
            Repair::OnlyWhileItLasts,
            committed!("row-ran-out-before-its-row"),
            &[B23],
        ),
    ];
    for (repair, text, fails) in needed {
        for scenario in BOTH.map(|model| without(text, repair, model)) {
            assert_eq!(failed(&run(&scenario).unwrap()), fails, "{}", repair.word());
        }
    }
}

/// Two changes that no check misses. Without the one, a start that is refused has ended an attempt that could go on.
/// The other only moves the wait for the gate behind the file.
#[test]
fn two_changes_break_no_promise_when_they_are_taken_away() {
    BOTH.into_iter().for_each(two_changes_break_no_promise);
}

fn two_changes_break_no_promise(model: Model) {
    let says = |notes: &[String], what: &str| notes.iter().any(|n| n.contains(what));
    let text = committed!("row-refused-before-its-fence");
    let other = without(text, Repair::AsksBeforeFence, model);
    assert_eq!(failed(&run(&other).unwrap()), Vec::<&str>::new());
    assert!(says(
        &notes(&read(text, model)),
        "command=1, reply=succeeded"
    ));
    assert!(says(
        &notes(&other),
        "command=1, reply=cancelled/superseded"
    ));

    let text = committed!("row-fence-after-the-last-look");
    let other = without(text, Repair::FenceFileFirst, model);
    assert_eq!(failed(&run(&other).unwrap()), Vec::<&str>::new());
    let place = |notes: &[String], what: &str| notes.iter().position(|n| n.contains(what));
    let stored_first = |notes: &[String]| {
        let stored = place(notes, "FenceStored[command=2");
        let result = place(notes, "Row[command=1, row=session.stop");
        let taken = place(notes, "FenceTaken[command=2");
        assert!(result < taken && taken.is_some());
        stored < result
    };
    assert!(stored_first(&notes(&read(text, model))));
    assert!(!stored_first(&notes(&other)));
}

/// The limits of the third model that this commit moved, and the one that came with it.
#[test]
fn its_limits_are_its_own() {
    let (old, new) = (limitations(Model::M4ede5de), limitations(NEW));
    assert_eq!(new.len(), old.len() + 5);
    let gone: Vec<&&str> = old.iter().filter(|limit| !new.contains(limit)).collect();
    assert_eq!(gone.len(), 1);
    assert!(gone[0].contains("gets no row for its end"));
    let text = committed!("row-revoked-beside-a-fence").replace("169912a", "4ede5de");
    let error = AuthorityScenario::from_json(&Json::parse(&text).unwrap()).unwrap_err();
    assert!(error.to_string().contains("tell-fence"), "{error}");
}

fn slowed(command: u64, before: Step, ticks: i64) -> Note {
    Note::Slowed {
        command,
        before,
        ticks,
    }
}

fn settled(command: u64, end: End) -> Note {
    Note::Settled { command, end }
}

/// Attempt 1 loses its fence to 2 while its result is being written, and 2 its lease between its row and its launch.
/// Revocation 3 waits for its row longer than it lasts; attempt 4 was requested in between, and its MCP server starts.
fn valid() -> Trace {
    let short = Command::Revoke {
        scope: Scope::Workload,
        ticks: Some(10),
    };
    let stored = |command: u64, fence: u64| Note::FenceStored {
        command,
        fence,
        stored: true,
    };
    let taken = |command: u64, fence: u64| Note::FenceTaken { command, fence };
    let events = vec![
        (1, sent(1, start("a1", Some(1), None, false))),
        (2, Note::DaemonStarted),
        (3, stored(1, 1)),
        (4, taken(1, 1)),
        (5, plain(1, Row::Start)),
        (6, launched(1)),
        (7, plain(1, Row::Ready)),
        (20, ended(1, Ender::Itself)),
        (21, settled(1, SUCCEEDED)),
        (22, sent(2, start("a2", Some(2), Some(30), false))),
        (23, stored(2, 2)),
        (24, stop(1, SUCCEEDED)),
        (25, answered(1, Reply::End(SUCCEEDED))),
        (26, taken(2, 2)),
        (27, plain(2, Row::Start)),
        (53, plain(2, Row::Refused)),
        (54, answered(2, Reply::End(super::REFUSED_LEASE))),
        (60, sent(3, short)),
        (61, slowed(3, Step::RevokeRow, 18)),
        (75, sent(4, start("a3", None, None, false))),
        (76, plain(4, Row::Start)),
        (80, row(3, Row::Revoked, true, None, Some(71))),
        (81, answered(3, Reply::Ok)),
        (82, launched(4)),
        (83, plain(4, Row::Ready)),
        (84, Note::ServerAsked { run: 4 }),
        (85, Note::ServerStarted { run: 4 }),
        (86, sent(5, grant("a3"))),
        (87, plain(5, Row::Granted)),
        (88, Note::Granted { command: 5, run: 4 }),
        (89, answered(5, Reply::Ok)),
        (90, sent(6, revoke(Scope::Attempt("a3".into())))),
        (91, row(6, Row::Revoked, true, None, Some(490))),
        (92, ended(4, Ender::Enforcer)),
        (
            93,
            Note::ServerEnded {
                run: 4,
                by: Ender::Enforcer,
            },
        ),
        (94, answered(6, Reply::Ok)),
        (95, settled(4, REVOKED)),
        (96, stop(4, REVOKED)),
        (97, answered(4, Reply::End(REVOKED))),
    ];
    let events = events.into_iter();
    events.map(|(tick, note)| (tick, 1, note)).collect()
}

fn fails(trace: Trace) -> BTreeMap<&'static str, Vec<String>> {
    failures(&checks_of(NEW, 1000, trace))
}

/// Everything from this tick on comes so many ticks later.
fn later(trace: &mut Trace, tick: i64, by: i64) {
    for event in trace.iter_mut().filter(|e| e.0 >= tick) {
        event.0 += by;
    }
}

type Control = (&'static str, &'static str, fn(&mut Trace));

/// The places in `check/over.rs` that report for `b24` and `b25`.
pub(super) const NEW_PLACES: usize = 2;

/// One change of the valid trace for each way in which this commit is judged otherwise than the one before.
const CONTROLS: [Control; 10] = [
    (
        B24,
        "the attempt of start 2 was launched although that was past its lease",
        |t| {
            change(t, 53, launched(2));
            let after = vec![ended(2, Ender::Enforcer), stop(2, LEASE_EXPIRED)];
            insert(t, 54, after);
        },
    ),
    (
        B24,
        "the MCP server of start 4 was launched although that was revoked",
        |t| {
            // Asked for in time, and launched when the attempt has just been ended.
            t.retain(|(tick, _, _)| *tick != 85);
            insert(t, 92, vec![Note::ServerStarted { run: 4 }]);
        },
    ),
    (
        B25,
        "revocation 6 had no row 31 ticks after it was asked for",
        |t| {
            later(t, 91, 30);
        },
    ),
    (
        B25,
        "revocation 7 had no row 900 ticks after it was asked for",
        |t| t.push((100, 1, sent(7, revoke(Scope::Attempt("a9".into()))))),
    ),
    (
        B25,
        "revocation 7 had no row 100 ticks after it was asked for",
        |t| {
            let refused = [
                (100, sent(7, revoke(Scope::Attempt("a9".into())))),
                (200, answered(7, Reply::Error)),
            ];
            t.extend(refused.map(|(tick, note)| (tick, 1, note)));
        },
    ),
    (
        "b19-over-cannot-succeed",
        "attempt 1 succeeded although it had been superseded",
        |t| {
            t.retain(|(tick, _, _)| *tick != 26);
            insert(
                t,
                23,
                vec![Note::FenceTaken {
                    command: 2,
                    fence: 2,
                }],
            );
        },
    ),
    (
        B16,
        "attempt 4 succeeded although revocation 6 came on record while it was there",
        |t| {
            t.retain(|(tick, _, _)| *tick < 90);
            let short = row(6, Row::Revoked, true, None, Some(95));
            t.extend(
                [
                    (90, sent(6, revoke(Scope::Attempt("a3".into())))),
                    (91, short),
                    (92, ended(4, Ender::Itself)),
                    (
                        93,
                        Note::ServerEnded {
                            run: 4,
                            by: Ender::Itself,
                        },
                    ),
                    (94, answered(6, Reply::Ok)),
                    (100, stop(4, SUCCEEDED)),
                    (101, answered(4, Reply::End(SUCCEEDED))),
                ]
                .map(|(tick, note)| (tick, 1, note)),
            );
        },
    ),
    (
        B23,
        "attempt 4 is recorded as revoked and no revocation is on record",
        |t| {
            // The one that had run out before it was requested is no reason to stop it.
            t.retain(|(tick, _, _)| ![90, 91, 94].contains(tick));
        },
    ),
    (
        B18,
        "attempt 4 still ran 6 ticks after it was revoked",
        |t| {
            t.retain(|(tick, _, _)| *tick != 93);
            insert(
                t,
                92,
                vec![Note::ServerEnded {
                    run: 4,
                    by: Ender::Enforcer,
                }],
            );
            later(t, 93, 5);
            let place = t
                .iter()
                .position(|e| matches!(e.2, Note::Ended { run: 4, .. }))
                .unwrap();
            t[place].0 = 97;
        },
    ),
    (
        "b5-one-fenced-attempt",
        "attempt 7 started with fence 1 after fence 1",
        |t| {
            let again = sent(7, start("a4", Some(1), None, false));
            t.extend(
                [
                    (100, again),
                    (101, plain(7, Row::Start)),
                    (102, launched(7)),
                    (103, ended(7, Ender::Enforcer)),
                    (104, stop(7, SUPERSEDED)),
                    (105, answered(7, Reply::End(SUPERSEDED))),
                ]
                .map(|(tick, note)| (tick, 1, note)),
            );
        },
    ),
];

#[test]
fn the_valid_trace_breaks_nothing_here_and_the_new_checks_are_exercised() {
    assert_eq!(fails(valid()), BTreeMap::new());
    let checks = checks_of(NEW, 1000, valid());
    assert_eq!(checks.len(), 25);
    for check in &checks[23..] {
        assert!(check.observations > 0, "{} is not exercised", check.id);
    }
    let from = |id: &str| {
        let check = checks.iter().find(|c| c.id == id).unwrap();
        check.observed_from.clone()
    };
    assert!(from("b19-over-cannot-succeed").contains(&"FenceTaken"));
    // The commit before has neither, and judges the same trace by the fence's file and by the revocation's row alone.
    let before = checks_of(Model::M4ede5de, 1000, valid());
    assert_eq!(before.len(), 23);
    let ids: Vec<&str> = failures(&before).into_keys().collect();
    assert_eq!(
        ids,
        [
            "b17-over-is-granted-nothing",
            B18,
            "b19-over-cannot-succeed",
            "b20-servers-end-too"
        ]
    );
}

#[test]
fn every_change_is_reported_once() {
    for (id, says, change) in CONTROLS {
        let mut trace = valid();
        change(&mut trace);
        let failed = fails(trace);
        let messages: Vec<&String> = failed.get(id).into_iter().flatten().collect();
        let found = messages.iter().filter(|m| m.contains(says)).count();
        assert!(found >= 1, "{says}: {failed:?}");
        assert_eq!(failed.len(), 1, "{says}: {failed:?}");
    }
    for id in [B24, B25] {
        assert!(CONTROLS.iter().any(|c| c.0 == id));
    }
}

/// The valid trace with revocation 6 on record 40 ticks later, and these delays: tick, host, command, step, ticks.
fn held(delays: &[(i64, u32, u64, Step, i64)]) -> bool {
    let mut trace = valid();
    later(&mut trace, 91, 40);
    for (at, node, command, before, ticks) in delays.iter().copied() {
        let place = trace.iter().position(|e| e.0 > at).unwrap();
        trace.insert(place, (at, node, slowed(command, before, ticks)));
    }
    fails(trace).contains_key(B25)
}

/// A revocation may wait for what has the gate, for its own steps and for a daemon that stands still, and for nothing
/// else. The independent review found the first version too generous (EXP-0087).
#[test]
fn only_the_gate_is_an_excuse_for_a_late_row() {
    let gate = [
        Step::StopRow,
        Step::GrantRow,
        Step::Grant,
        Step::RevokeRow,
        Step::TellRevoked,
    ];
    for step in gate {
        assert!(!held(&[(90, 1, 4, step, 40)]), "{}", step.word());
        assert!(!held(&[(89, 1, 4, step, 40)]), "{}", step.word());
        assert!(held(&[(90, 2, 4, step, 40)]), "another host's");
        assert!(held(&[(20, 1, 4, step, 40)]), "over by then");
    }
    // A result keeps the gate until it is answered, and a revocation does not.
    assert!(!held(&[(90, 1, 4, Step::Answer, 40)]));
    assert!(held(&[(90, 1, 3, Step::Answer, 40)]));
    let others = Step::ALL.iter().copied();
    for step in others.filter(|step| !gate.contains(step) && *step != Step::Answer) {
        assert!(held(&[(90, 1, 4, step, 40)]), "{}", step.word());
        assert!(!held(&[(90, 1, 6, step, 40)]), "its own {}", step.word());
    }
    // Two delays at once are no longer than one.
    assert!(held(&[
        (89, 1, 1, Step::StopRow, 20),
        (90, 1, 4, Step::StopRow, 20)
    ]));
}

/// What else the independent review got past the first version of these checks.
#[test]
fn a_revocation_before_the_first_row_counts_while_it_lasts() {
    // Revocation 3 lasts until long after attempt 4's first row, and comes before it.
    let mut trace = valid();
    trace.retain(|(tick, _, _)| *tick != 80 && *tick != 81 && *tick < 90);
    let place = trace.iter().position(|e| e.0 == 60).unwrap();
    let lasting = Command::Revoke {
        scope: Scope::Workload,
        ticks: Some(900),
    };
    trace[place].2 = sent(3, lasting);
    insert(
        &mut trace,
        75,
        vec![
            row(3, Row::Revoked, true, None, Some(960)),
            answered(3, Reply::Ok),
        ],
    );
    let failed = fails(trace.clone());
    for id in [B18, "b20-servers-end-too", B24] {
        assert!(failed.contains_key(id), "{id}: {failed:?}");
    }
    let after = [
        ended(4, Ender::Itself),
        settled(4, SUCCEEDED),
        stop(4, SUCCEEDED),
        answered(4, Reply::End(SUCCEEDED)),
    ];
    trace.extend((90..).zip(after).map(|(tick, note)| (tick, 1, note)));
    assert!(fails(trace).contains_key(B16));
}

/// A revocation is woken for after its file. Until then the thread looks at its usual time (ADR-088, limits).
#[test]
fn nobody_is_woken_before_the_file_is_there() {
    let run = run(&read(committed!("t20-revocation-waits-for-its-file"), NEW)).unwrap();
    let mut row_at = None;
    let mut ended_at = None;
    for event in run.network.trace() {
        if let TraceEvent::Observed(tick, _, note) = event {
            match note {
                Note::Row {
                    row: Row::Revoked, ..
                } => row_at = Some(tick.ticks()),
                Note::Ended { .. } => ended_at = Some(tick.ticks()),
                _ => {}
            }
        }
    }
    let waited = ended_at.unwrap() - row_at.unwrap();
    assert!((1..=3).contains(&waited), "{waited}");
}

/// A search for a schedule that breaks what this commit promises. `CHRONOS_DRAWS` and `CHRONOS_FROM` make it a longer or
/// another one.
pub(super) fn no_drawn_schedule_breaks_a_promise_of(model: Model) {
    let set = |name: &str, usual: i64| std::env::var(name).map_or(usual, |n| n.parse().unwrap());
    let from = set("CHRONOS_FROM", 0);
    for seed in from..from + set("CHRONOS_DRAWS", 3000) {
        let scenario = drawn(model, seed);
        let fails = broken(&scenario, &[]);
        assert_eq!(
            fails,
            BTreeSet::new(),
            "seed {seed}: {}",
            scenario.resolved().compact()
        );
    }
}

#[test]
fn no_drawn_schedule_breaks_a_promise() {
    no_drawn_schedule_breaks_a_promise_of(NEW);
}

/// The same draws notice each repair since `b5bd38c` when it is taken away, but for the two that break no promise and one
/// that has nothing left to do: a revocation is in force from memory now before anybody knows whether its file can be
/// replaced.
pub(super) fn the_draws_find_each_repair_of(model: Model, from: impl Fn(Repair) -> i64) {
    let silent = [
        Repair::RowIsEnough,
        Repair::AsksBeforeFence,
        Repair::FenceFileFirst,
    ];
    let since_the_first = model.repairs()[5..].iter();
    for repair in since_the_first.filter(|r| !silent.contains(r)) {
        let from = from(*repair);
        let seed = (from..from + 60_000).find(|seed| {
            let mut scenario = drawn(model, *seed);
            scenario.without.insert(*repair);
            !broken(&scenario, &[]).is_empty()
        });
        println!("without {}: {seed:?}", repair.word());
        assert!(seed.is_some(), "{}", repair.word());
    }
}

/// Two take a coincidence: about one draw in 150,000 grants an approval in the few steps before its session is
/// registered, and one in 230,000 requests an attempt between a revocation's end and its late row.
#[test]
fn the_draws_can_find_each_repair_that_is_gone() {
    the_draws_find_each_repair_of(NEW, |repair| match repair {
        Repair::GrantAsksRegistered => 120_000,
        Repair::OnlyWhileItLasts => 150_000,
        _ => 0,
    });
}
