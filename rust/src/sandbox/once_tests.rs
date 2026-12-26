//! The model of `5cf2305`, Sandbox's `main` after its pull requests 33 to 39: what runs is told of a revocation once.
//! What it keeps of `169912a` is in `row_on_tests`.

use super::control_tests::{
    answered, checks_of, ended, failures, launched, plain, row, sent, start, stop, Trace,
};
use super::scenario::{limitations, run, AuthorityScenario};
use super::tests::{as_expected, failed};
use super::{
    Command, End, Ender, Model, Note, Repair, Reply, Row, Scope, Step, REFUSED_REVOKED, REVOKED,
    SUCCEEDED,
};
use crate::evidence::Json;
use std::collections::BTreeSet;

const NEWEST: Model = Model::M5cf2305;
const BEFORE: Model = Model::R169912a;
const B26: &str = "b26-admission-alone-decides";

macro_rules! committed {
    ($name:literal) => {
        include_str!(concat!("../../scenarios/sandbox/", $name, ".json"))
    };
}

fn read(text: &str, model: Model) -> AuthorityScenario {
    AuthorityScenario::read_as(&Json::parse(text).unwrap(), model).unwrap()
}

#[test]
fn its_own_scenarios_come_out_as_written() {
    as_expected(NEWEST, &[
        (
            committed!("once-ran-out-while-it-came-in"),
            "1:ok 2:succeeded log:1.session.revoked,2.session.start,2.session.ready,2.session.stop",
            &[],
        ),
        (
            committed!("once-refused-while-the-file-is-slow"),
            "1:ok 2:refused/revoked log:1.session.revoked,2.launch_refused",
            &[],
        ),
        (
            committed!("once-capability-while-the-file-is-slow"),
            "1:ok 2:refused/capability_invalid log:1.capability.revoked,2.launch_refused",
            &[],
        ),
        // Told of it, because it was there before the row.
        (
            committed!("once-came-in-before-the-row"),
            "1:ok 2:refused/revoked log:1.session.revoked,2.launch_refused",
            &[],
        ),
    ]);
}

/// Told a second time, as `169912a` does it, the attempt that was let in is ended. Whom admission refuses is refused
/// either way: nobody needed the second time.
#[test]
fn only_what_was_let_in_notices_the_second_time() {
    let again = |text: &str| {
        let scenario = AuthorityScenario {
            without: BTreeSet::from([Repair::ToldOnce]),
            ..read(text, NEWEST)
        };
        failed(&run(&scenario).unwrap())
    };
    assert_eq!(again(committed!("once-ran-out-while-it-came-in")), [B26]);
    for text in [
        committed!("once-refused-while-the-file-is-slow"),
        committed!("once-capability-while-the-file-is-slow"),
        committed!("once-came-in-before-the-row"),
    ] {
        assert_eq!(again(text), Vec::<&str>::new());
    }
}

/// The commit before has no such step, so its model cannot be asked about it, and says so in its limits.
#[test]
fn the_model_before_names_this_among_its_limits() {
    let (old, new) = (limitations(BEFORE), limitations(NEWEST));
    assert_eq!(new.len(), old.len());
    let gone: Vec<&&str> = old.iter().filter(|limit| !new.contains(limit)).collect();
    assert_eq!(gone.len(), 1);
    assert!(gone[0].contains("notes it a second time after the file"));
    let text = committed!("once-refused-while-the-file-is-slow");
    assert!(AuthorityScenario::read_as(&Json::parse(text).unwrap(), BEFORE).is_ok());
    let slow = text.replace("store-book", "watch");
    let error = AuthorityScenario::read_as(&Json::parse(&slow).unwrap(), BEFORE).unwrap_err();
    assert!(error.to_string().contains("Unknown step watch"), "{error}");
}

fn revoked(command: u64, until: i64) -> Note {
    row(command, Row::Revoked, true, None, Some(until))
}

/// Revocation 1 lasts from tick 1 to 20. Attempt 2 comes in at 11, is admitted at 25 and runs; `then` is its end.
fn let_in(then: Vec<(i64, Note)>) -> Trace {
    let short = Command::Revoke {
        scope: Scope::Attempt("a1".into()),
        ticks: Some(19),
    };
    let events = vec![
        (1, sent(1, short)),
        (1, Note::DaemonStarted),
        (3, revoked(1, 20)),
        (10, sent(2, start("a1", None, None, false))),
        (11, Note::Watching { command: 2 }),
        (25, Note::Admitted { command: 2 }),
        (27, plain(2, Row::Start)),
        (28, launched(2)),
        (29, plain(2, Row::Ready)),
        (40, answered(1, Reply::Ok)),
    ];
    let events = events.into_iter().chain(then);
    events.map(|(tick, note)| (tick, 1, note)).collect()
}

fn ends_as(end: End, by: Ender) -> Vec<(i64, Note)> {
    vec![
        (41, ended(2, by)),
        (42, Note::Settled { command: 2, end }),
        (43, stop(2, end)),
        (44, answered(2, Reply::End(end))),
    ]
}

fn fails(trace: Trace) -> Vec<(&'static str, Vec<String>)> {
    failures(&checks_of(NEWEST, 1000, trace))
        .into_iter()
        .collect()
}

#[test]
fn ended_for_what_had_run_out_when_it_was_admitted() {
    let good = let_in(ends_as(SUCCEEDED, Ender::Itself));
    let checks = checks_of(NEWEST, 1000, good.clone());
    assert_eq!((checks.len(), checks[25].id), (26, B26));
    assert_eq!(checks[25].observations, 1);
    assert_eq!(fails(good), []);

    let says = "attempt 2 was ended as revoked, and revocation 1 had run out when it was admitted";
    let bad = fails(let_in(ends_as(REVOKED, Ender::Enforcer)));
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert_eq!((bad[0].0, bad[0].1.len()), (B26, 1), "{bad:?}");
    assert!(bad[0].1[0].contains(says), "{bad:?}");

    // Refused after its admission, by the row that says so.
    let mut refused = let_in(Vec::new());
    refused.retain(|(tick, _, _)| !(27..=29).contains(tick));
    refused.push((
        41,
        1,
        row(2, Row::Refused, true, Some(REFUSED_REVOKED), None),
    ));
    refused.push((42, 1, answered(2, Reply::End(REFUSED_REVOKED))));
    let bad = fails(refused);
    assert_eq!((bad.len(), bad[0].0), (1, B26), "{bad:?}");
    // The commit before promises nothing of the kind.
    let before = checks_of(BEFORE, 1000, let_in(ends_as(REVOKED, Ender::Enforcer)));
    assert_eq!(before.len(), 25);
    assert!(failures(&before).is_empty());
}

/// What is a reason to end an attempt that was admitted.
#[test]
fn a_revocation_that_counts_is_not_reported() {
    let killed = || ends_as(REVOKED, Ender::Enforcer);
    let place = |trace: &Trace, tick: i64| trace.iter().position(|e| e.0 == tick).unwrap();
    // Its row came after the attempt did (ADR-088, limits).
    let mut late = let_in(killed());
    let moved = late.remove(place(&late, 3));
    let after = place(&late, 25);
    late.insert(after, (12, 1, moved.2));
    // Another one came, and lasts.
    let mut another = let_in(killed());
    let lasting = Command::Revoke {
        scope: Scope::Workload,
        ticks: Some(500),
    };
    let at = place(&another, 40);
    another.insert(at, (38, 1, sent(3, lasting)));
    another.insert(at + 1, (40, 1, revoked(3, 538)));
    // The host's clock was set back to when it was in force.
    let mut back = let_in(killed());
    let at = place(&back, 40);
    back.insert(at, (39, 1, Note::ClockMoved { by: -25 }));
    for trace in [late, another, back] {
        let failed = fails(trace);
        assert!(failed.iter().all(|(id, _)| *id != B26), "{failed:?}");
    }
}

#[test]
fn no_drawn_schedule_breaks_a_promise() {
    super::row_on_tests::no_drawn_schedule_breaks_a_promise_of(NEWEST);
}

/// About one draw in 50,000 tells an attempt a second time that was let in, one in 45,000 grants an approval in the few
/// steps before its session is registered, and one in 270,000 requests an attempt between a revocation's end and its late
/// row.
#[test]
fn the_draws_can_find_each_repair_that_is_gone() {
    super::row_on_tests::the_draws_find_each_repair_of(NEWEST, |repair| match repair {
        Repair::OnlyWhileItLasts => 250_000,
        _ => 0,
    });
}

/// A step of its own is where a fault can hold a start up, and only there.
#[test]
fn the_new_step_is_this_commits_alone() {
    let with_it = Model::ALL.into_iter().filter(|m| m.has_step(Step::Watch));
    assert_eq!(with_it.collect::<Vec<_>>(), [NEWEST]);
    assert_eq!(NEWEST.repairs().last(), Some(&Repair::ToldOnce));
    assert!(Model::ALL[..4]
        .iter()
        .all(|m| !m.repairs().contains(&Repair::ToldOnce)));
}
