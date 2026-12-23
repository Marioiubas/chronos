//! Negative controls for Raft's invariant checks (ADR-0066, P1): one short trace per place in `invariants.rs` that
//! reports a violation, written by hand to break one rule. No server produced these traces; they show that the check
//! speaks when its rule is broken, not that Raft can break it. The traces that must stay silent are in the tests
//! beside each check (`monitor_accepts_*` and the unbroken half of every `monitor_checks_*`).
//!
//! The table is compared with the rules of `scenario::report` and with the source of `invariants.rs`, so neither a new
//! rule nor a new reporting place can arrive without its control.

use super::seen::n7_read;
use super::*;
use crate::scenario::report::{classify, FAMILIES, RULES};

/// The rule a control breaks, a part of the message only its reporting place gives, and what the check reports.
type Control = (&'static str, &'static str, fn() -> Vec<String>);

const CONTROLS: [Control; 41] = [
    (
        "second-leader",
        "second leader in term 1 (first: n1)",
        || found(with(legitimate(), noted(4, 3, 1, Role::Leader, 1, 3))),
    ),
    (
        "leader-without-majority",
        "with only 1 observed votes of 3",
        || found(vec![noted(1, 1, 1, Role::Leader, 1, 1)]),
    ),
    ("term-decreased", "term decreased from 1 to 0", || {
        found(with(legitimate(), noted(4, 2, 0, Role::Follower, 0, 0)))
    }),
    (
        "vote-changed",
        "changed its term-1 vote from n1 to n3",
        || found(with(legitimate(), noted(4, 2, 1, Role::Follower, 3, 0))),
    ),
    ("leadership-resumed", "leads term 1 again", || {
        found(with(
            with(legitimate(), noted(4, 1, 1, Role::Follower, 1, 0)),
            noted(5, 1, 1, Role::Leader, 1, 1),
        ))
    }),
    (
        "pre-candidate-advanced",
        "became a pre-candidate in term 2",
        || found(with(legitimate(), noted(4, 2, 2, Role::PreCandidate, 0, 0))),
    ),
    ("transfer-to-itself", "started a transfer to itself", || {
        found(with(legitimate(), started(5, 1, 1, 1)))
    }),
    (
        "transfer-without-leading",
        "in term 1 without leading it",
        || found(with(legitimate(), started(5, 2, 1, 3))),
    ),
    (
        "transfer-outside-membership",
        "to n4, outside its membership",
        || found(with(legitimate(), started(5, 1, 1, 4))),
    ),
    (
        "append-while-transferring",
        "appended entry 2 while transferring",
        || found(with(transferring_again(), appended(6, 1, 2, 1, "x=1"))),
    ),
    (
        "apply-gap",
        "applied index 2 but its next index was 1",
        || found(vec![applied(1, 1, 2, 1, "b")]),
    ),
    (
        "different-entry-applied",
        "command=a] was applied before",
        || found(vec![applied(1, 1, 1, 1, "a"), applied(2, 2, 1, 1, "z")]),
    ),
    (
        "request-in-closed-session",
        "in session 9, which was not open",
        || found(vec![one(1, 1, "x=1", Some(in_session(9)), false)]),
    ),
    (
        "request-executed-again",
        "executed request n9#1 again",
        || {
            found(vec![
                request_applied(1, 1, 1, 1, false),
                request_applied(2, 1, 2, 1, false),
            ])
        },
    ),
    (
        "request-out-of-order",
        "before the request it follows, n4#1",
        || {
            let second = RequestId::naming(N4, 2, 1, 0, 1).unwrap();
            found(vec![one(1, 1, "x=1", Some(second), false)])
        },
    ),
    (
        "request-ignored-unexecuted",
        "without having executed it",
        || found(vec![request_applied(1, 1, 1, 1, true)]),
    ),
    (
        "request-answered-expired",
        "as expired in its implicit session",
        || {
            let request = RequestId::new(NodeId::of(6), 1).unwrap();
            found(vec![answered_expired(one(
                1,
                1,
                "x=1",
                Some(request),
                false,
            ))])
        },
    ),
    (
        "request-answered-expired",
        "as expired in open session 1",
        || {
            found(vec![
                one(1, 1, "register", Some(registration()), false),
                answered_expired(one(2, 2, "x=1", Some(in_session(1)), false)),
            ])
        },
    ),
    (
        "registration-answered-expired",
        "answered registration n6#1",
        || {
            found(vec![answered_expired(one(
                1,
                1,
                "register",
                Some(registration()),
                false,
            ))])
        },
    ),
    (
        "registration-disagreement",
        "the first node to apply it opened one",
        || {
            // n2 cannot ignore a registration it has no session of, so the disagreement comes with that violation.
            let mut trace = vec![one(1, 1, "register", Some(registration()), false)];
            trace.push(observed(
                2,
                2,
                entry(1, "register", Some(registration()), true),
            ));
            found(trace)
        },
    ),
    (
        "registration-ignored-without-session",
        "with no session it opened open",
        || found(vec![one(1, 1, "register", Some(registration()), true)]),
    ),
    (
        "session-expired-not-open",
        "expired session 9, which was not open",
        || found(vec![observed(1, 1, eviction(1, 6, 9, false))]),
    ),
    (
        "session-expired-out-of-order",
        "before index 5 but its next index was 2",
        || {
            found(vec![
                one(1, 1, "register", Some(registration()), false),
                observed(2, 1, eviction(5, 6, 1, false)),
            ])
        },
    ),
    (
        "sessions-expired-differently",
        "where [] were expired before",
        || {
            found(vec![
                one(1, 1, "register", Some(registration()), false),
                one(2, 2, "y=1", None, false),
                observed(3, 2, entry(1, "register", Some(registration()), false)),
                observed(4, 2, eviction(2, 6, 1, false)),
                observed(4, 2, entry(2, "y=1", None, false)),
            ])
        },
    ),
    (
        "eviction-without-registration",
        "which opens no session",
        || {
            found(vec![
                one(1, 1, "register", Some(registration()), false),
                observed(2, 1, eviction(2, 6, 1, true)),
                one(2, 2, "y=1", None, false),
            ])
        },
    ),
    (
        "eviction-not-least-recent",
        "while session 1 was less recently used",
        || {
            let seventh = RequestId::new(NodeId::of(7), 1).unwrap();
            found(vec![
                one(1, 1, "register", Some(registration()), false),
                one(2, 2, "register", Some(seventh), false),
                observed(3, 1, eviction(3, 7, 2, true)),
            ])
        },
    ),
    (
        "session-opened-twice",
        "while session 1, which it opened, was open",
        || {
            found(vec![
                one(1, 1, "register", Some(registration()), false),
                one(2, 2, "register", Some(registration()), false),
            ])
        },
    ),
    (
        "snapshot-beyond-applied",
        "at index 1 after applying through 2",
        || {
            found(vec![
                applied(1, 1, 1, 1, "a"),
                applied(2, 1, 2, 1, "b"),
                snapshot_event(3, 1, SnapshotEvent::Taken, 1, 1),
            ])
        },
    ),
    (
        "snapshot-differs-from-applied",
        "of term 1 where nothing was applied",
        || found(vec![snapshot_event(1, 2, SnapshotEvent::Installed, 5, 1)]),
    ),
    (
        "linearizable-read-stale",
        "missed a write acknowledged at index 1",
        || {
            found(vec![
                write(1, 1, 9, "x=1", false),
                completed(2, 9, "x=1"),
                read(5, "x", None, 0, ReadMode::ReadIndex, 4),
            ])
        },
    ),
    (
        "read-missed-own-write",
        "missed its own write at index 1",
        || {
            let own = RequestId::new(NodeId::of(7), 1).unwrap();
            let mut trace = vec![one(1, 1, "x=1", Some(own), false), completed(2, 7, "x=1")];
            trace.extend(n7_read(3, 2, Some(1), None, 0));
            found(trace)
        },
    ),
    ("read-went-back", "went back from index 1", || {
        let mut trace = vec![write(1, 1, 9, "x=1", false)];
        trace.extend(n7_read(3, 1, Some(0), Some("1"), 1));
        trace.extend(n7_read(5, 2, Some(1), None, 0));
        found(trace)
    }),
    (
        "read-wrong-value",
        "read x=9 at index 1 where the log gives 1",
        || {
            found(vec![
                write(1, 1, 9, "x=1", false),
                read(5, "x", Some("9"), 1, ReadMode::Local, 4),
            ])
        },
    ),
    (
        "configuration-before-term-entry",
        "before applying an entry of that term",
        || {
            let mut trace = leading_and_applied();
            trace.truncate(4);
            found(with(trace, config_appended(5, 1, 2, 1, all_four())))
        },
    ),
    (
        "configuration-before-previous-applied",
        "applied through 1, before its configuration entry 2",
        || {
            let five = all_four().with(NodeId::of(5)).unwrap();
            let mut trace = leading_and_applied();
            trace.push(config_appended(5, 1, 2, 1, all_four()));
            trace.push(adopted(5, 1, 2, all_four()));
            found(with(trace, config_appended(6, 1, 3, 1, five)))
        },
    ),
    (
        "configuration-invalid-step",
        "which may not follow n1,n2,n3",
        || {
            let five = all_four().with(NodeId::of(5)).unwrap();
            found(with(
                leading_and_applied(),
                config_appended(5, 1, 2, 1, five),
            ))
        },
    ),
    (
        "logs-diverge",
        "logs of n1 and n2 have the same term at index 2",
        || {
            in_logs(
                vec![
                    vec![e(1, "a"), e(2, "b")],
                    vec![e(1, "x"), e(2, "b")],
                    vec![],
                ],
                vec![],
            )
        },
    ),
    (
        "applied-not-on-majority",
        "is stored on only 1 of 3 logs",
        || {
            in_logs(
                vec![vec![e(1, "a")], vec![], vec![]],
                vec![applied(2, 1, 1, 1, "a")],
            )
        },
    ),
    (
        "applied-missing-from-leader",
        "is missing from the log of n1",
        || {
            in_logs(
                vec![vec![], vec![e(1, "a")], vec![e(1, "a")]],
                vec![noted(1, 1, 1, Role::Leader, 1, 1), applied(2, 2, 1, 1, "a")],
            )
        },
    ),
    (
        "state-differs",
        "n2 applied through index 1 like n1",
        || {
            let state = |value: &str| AppliedState {
                values: BTreeMap::from([("x".to_string(), value.to_string())]),
                sessions: BTreeMap::new(),
                floors: BTreeMap::new(),
                registered: BTreeMap::new(),
                executed: 1,
            };
            invariants::state_violations(
                &BTreeMap::from([(N1, 1), (N2, 1)]),
                &BTreeMap::from([(N1, state("1")), (N2, state("2"))]),
            )
            .unwrap()
        },
    ),
    ("halted", "halted: its disk disagrees", || {
        found(vec![observed(
            1,
            2,
            RaftNote::Halted("its disk disagrees".into()),
        )])
    }),
];

/// What the trace checks report for a cluster of n1 to n3.
fn found(trace: Vec<TraceEvent<Raft>>) -> Vec<String> {
    violations(&trace, 3)
}

/// What the final-log checks report.
fn in_logs(logs: Vec<Vec<LogEntry>>, trace: Vec<TraceEvent<Raft>>) -> Vec<String> {
    log_violations(logs, trace).unwrap()
}

/// n1 applies one entry.
fn one(
    tick: u64,
    index: i64,
    command: &str,
    request: Option<RequestId>,
    duplicate: bool,
) -> TraceEvent<Raft> {
    observed(tick, 1, entry(index, command, request, duplicate))
}

/// The same entry, answered as expired.
fn answered_expired(event: TraceEvent<Raft>) -> TraceEvent<Raft> {
    match event {
        TraceEvent::Observed(
            time,
            node,
            RaftNote::Applied {
                index,
                term,
                command,
                request,
                ..
            },
        ) => TraceEvent::Observed(
            time,
            node,
            RaftNote::Applied {
                index,
                term,
                command,
                request,
                duplicate: false,
                membership: None,
                expired: true,
                time: 0,
            },
        ),
        _ => panic!("not an applied entry"),
    }
}

/// n6's registration.
fn registration() -> RequestId {
    RequestId::new(NodeId::of(6), 1).unwrap()
}

/// n6's first request in `session`.
fn in_session(session: i64) -> RequestId {
    RequestId::in_session(NodeId::of(6), 2, 0, session).unwrap()
}

#[test]
fn every_raft_check_fails_on_a_trace_written_to_break_it() {
    for (rule, fragment, report) in CONTROLS {
        let messages = report();
        let hits: Vec<&String> = messages.iter().filter(|m| m.contains(fragment)).collect();
        assert_eq!(hits.len(), 1, "{rule}: {fragment:?} in {messages:?}");
        assert_eq!(classify(hits[0]).rule, rule, "{}", hits[0]);
        // Nothing else is broken, but for the one rule that cannot be broken alone.
        let alone = rule != "registration-disagreement";
        assert_eq!(
            messages.len(),
            if alone { 1 } else { 2 },
            "{rule}: {messages:?}"
        );
    }
}

#[test]
fn no_raft_check_is_without_a_control() {
    let covered: BTreeSet<&str> = CONTROLS.iter().map(|(rule, ..)| *rule).collect();
    for rule in &RULES {
        assert!(covered.contains(rule.id), "no control for {}", rule.id);
    }
    assert_eq!(
        covered.len(),
        RULES.len(),
        "a control names an unknown rule"
    );
    for family in &FAMILIES {
        let mut rules = RULES.iter().filter(|rule| rule.family == family.id);
        assert!(rules.any(|rule| covered.contains(rule.id)), "{}", family.id);
    }
    // One control per place that reports, so that a second place under a known rule needs its own.
    let source: String = include_str!("../invariants.rs")
        .split_whitespace()
        .collect();
    assert_eq!(source.matches("errors.push(").count(), CONTROLS.len());
}
