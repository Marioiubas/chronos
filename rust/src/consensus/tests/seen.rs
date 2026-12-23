//! What a client has seen (ADR-0036, R21), from Java's `SeenTest`: one real RaftNode (n1) against scripted peers (n2,
//! n3) and a scripted client n4, every link latency 1, so a message planned at t arrives at t + 1. `prompt()`: n1
//! times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. The tracking client's side is in
//! `client_tests.rs`; the property over faults is in `app/read_back_tests.rs`.

use super::*;
use crate::consensus::reads::Before;
use crate::consensus::values::query_held;

const THREE: [NodeId; 3] = [N1, N2, N3];

fn at(at: i64, body: RaftBody) -> Planned {
    (at, N1, body)
}

/// A query for `x` whose client has seen `seen`.
fn query(sequence: i64, mode: ReadMode, seen: i64) -> RaftBody {
    RaftBody::ClientQuery {
        sequence,
        key: "x".to_string(),
        mode,
        seen: Some(seen),
    }
}

/// A query for `x` from a client that does not track.
fn untracked(sequence: i64, mode: ReadMode) -> RaftBody {
    RaftBody::ClientQuery {
        sequence,
        key: "x".to_string(),
        mode,
        seen: None,
    }
}

fn request(sequence: i64, command: &str, session: i64, seen: Option<i64>) -> RaftBody {
    RaftBody::ClientRequest {
        sequence,
        command: command.to_string(),
        floor: 0,
        session,
        after: 0,
        seen,
    }
}

fn fresh(config: RaftConfig, plans: Vec<(NodeId, Vec<Planned>)>) -> Cluster {
    cluster_with(4, server(config, &THREE, first_three()), plans)
}

fn held_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::QueryHeld { .. })
}

/// n2 led term 1 and gave n1 x=1 at index 1 without the commit; n1 times out at t=8 and n3's vote (sent at 9) makes
/// it leader of term 2 at t=10, with its no-op at index 2 and nothing applied.
fn led_by_n1_in_term_2(n2: Vec<Planned>, n3: Vec<Planned>, n4: Vec<Planned>) -> Cluster {
    let mut first = vec![at(1, append(1, 0, 0, vec![e(1, "x=1")], 0))];
    first.extend(n2);
    let mut votes = vec![at(9, vote_reply(2, true))];
    votes.extend(n3);
    fresh(prompt(), vec![(N2, first), (N3, votes), (N4, n4)])
}

#[test]
fn a_server_holds_a_serializable_read_until_it_has_applied_what_its_client_saw() {
    let mut c = fresh(
        prompt(),
        vec![
            (
                N2,
                vec![
                    at(
                        1,
                        append(1, 0, 0, vec![e(1, "x=1"), e(1, "x=2"), e(1, "x=3")], 1),
                    ),
                    at(5, append(1, 3, 1, vec![], 2)),
                    at(7, append(1, 3, 1, vec![], 3)),
                ],
            ),
            (
                N4,
                vec![
                    at(2, query(1, ReadMode::Serializable, 3)),
                    at(3, query(2, ReadMode::Serializable, 1)),
                ],
            ),
        ],
    );
    c.run(10);
    assert_eq!(
        strings(&[
            "t=5 QueryReply[sequence=2, answered=true, value=1, index=1, leaderHint=n2]",
            "t=9 QueryReply[sequence=1, answered=true, value=3, index=3, leaderHint=n2]",
        ]),
        c.received_of_kind(N4, "QueryReply")
    );
    assert_eq!(
        strings(&["t=3 QueryHeld[client=n4, sequence=1, mode=SERIALIZABLE, seen=3, applied=1]"]),
        c.observed(held_notes)
    );
}

#[test]
fn a_recovered_server_holds_reads_until_it_catches_up() {
    let mut c = fresh(
        prompt(),
        vec![
            (
                N2,
                vec![
                    at(1, append(1, 0, 0, vec![e(1, "x=1"), e(1, "x=2")], 2)),
                    at(7, append(1, 2, 1, vec![], 2)),
                ],
            ),
            (
                N4,
                vec![
                    at(2, query(1, ReadMode::Serializable, 0)),
                    at(5, query(2, ReadMode::Serializable, 2)),
                    at(5, untracked(3, ReadMode::Serializable)),
                ],
            ),
        ],
    );
    c.network.schedule_crash(SimTime::at(4), N1).unwrap();
    c.network.schedule_recover(SimTime::at(5), N1).unwrap();
    c.run(10);
    assert_eq!(
        strings(&[
            "t=4 QueryReply[sequence=1, answered=true, value=2, index=2, leaderHint=n2]",
            "t=7 QueryReply[sequence=3, answered=true, value=null, index=0, leaderHint=null]",
            "t=9 QueryReply[sequence=2, answered=true, value=2, index=2, leaderHint=n2]",
        ]),
        c.received_of_kind(N4, "QueryReply")
    );
    assert_eq!(
        strings(&["t=6 QueryHeld[client=n4, sequence=2, mode=SERIALIZABLE, seen=2, applied=0]"]),
        c.observed(held_notes)
    );
}

#[test]
fn a_read_held_before_a_crash_is_lost_with_it() {
    let mut c = fresh(
        prompt(),
        vec![
            (
                N2,
                vec![
                    at(1, append(1, 0, 0, vec![e(1, "x=1"), e(1, "x=2")], 1)),
                    at(7, append(1, 2, 1, vec![], 2)),
                ],
            ),
            (
                N4,
                vec![
                    at(2, query(1, ReadMode::Serializable, 2)),
                    at(5, query(2, ReadMode::Serializable, 2)),
                ],
            ),
        ],
    );
    c.network.schedule_crash(SimTime::at(4), N1).unwrap();
    c.network.schedule_recover(SimTime::at(5), N1).unwrap();
    c.run(12);
    assert_eq!(
        strings(&[
            "t=3 QueryHeld[client=n4, sequence=1, mode=SERIALIZABLE, seen=2, applied=1]",
            "t=6 QueryHeld[client=n4, sequence=2, mode=SERIALIZABLE, seen=2, applied=0]",
        ]),
        c.observed(held_notes)
    );
    assert_eq!(
        strings(&["t=9 QueryReply[sequence=2, answered=true, value=2, index=2, leaderHint=n2]"]),
        c.received_of_kind(N4, "QueryReply")
    );
}

#[test]
fn a_new_leader_confirms_a_local_read_before_answering_below_what_its_client_saw() {
    let mut c = led_by_n1_in_term_2(
        vec![],
        vec![
            at(12, append_reply(2, true, 2)),
            at(
                14,
                RaftBody::AppendReply {
                    term: 2,
                    success: true,
                    match_index: 2,
                    probe: 1,
                },
            ),
        ],
        vec![
            at(10, query(1, ReadMode::Local, 1)),
            at(10, untracked(2, ReadMode::Local)),
        ],
    );
    c.run(17);
    assert_eq!(Role::Leader, c.state().role);
    assert_eq!(2, c.state().term);
    assert_eq!(
        strings(&[
            "t=12 QueryReply[sequence=2, answered=true, value=null, index=0, leaderHint=n1]",
            "t=16 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n1]",
        ]),
        c.received_of_kind(N4, "QueryReply")
    );
    assert_eq!(
        strings(&["t=11 QueryHeld[client=n4, sequence=1, mode=LOCAL, seen=1, applied=0]"]),
        c.observed(held_notes)
    );
}

#[test]
fn a_transferring_leader_answers_a_held_read_with_its_target() {
    let mut c = led_by_n1_in_term_2(
        vec![],
        vec![at(12, append_reply(2, true, 2))],
        vec![at(10, query(1, ReadMode::Serializable, 1))],
    );
    c.input(11, transfer(N3));
    c.run(15);
    assert_eq!(
        strings(&["t=11 QueryHeld[client=n4, sequence=1, mode=SERIALIZABLE, seen=1, applied=0]"]),
        c.observed(held_notes)
    );
    assert_eq!(
        strings(&["t=14 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n3]"]),
        c.received_of_kind(N4, "QueryReply")
    );
    assert_eq!(
        strings(&["t=14 TimeoutNow[term=2]"]),
        c.received_of_kind(N3, "TimeoutNow")
    );
}

#[test]
fn a_held_read_outlives_its_leaders_step_down() {
    let mut c = led_by_n1_in_term_2(
        vec![at(11, append(3, 1, 1, vec![e(3, "noop")], 2))],
        vec![],
        vec![at(10, query(1, ReadMode::Serializable, 1))],
    );
    c.run(14);
    assert_eq!(
        strings(&["t=11 QueryHeld[client=n4, sequence=1, mode=SERIALIZABLE, seen=1, applied=0]"]),
        c.observed(held_notes)
    );
    assert_eq!(
        strings(&["t=13 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n2]"]),
        c.received_of_kind(N4, "QueryReply")
    );
    let state = c.state();
    assert_eq!(
        (3, Role::Follower, None, Some(N2)),
        (state.term, state.role, state.voted_for, state.leader)
    );
}

#[test]
fn a_deposed_leader_serves_a_local_read_below_what_its_client_saw_by_read_index() {
    let mut c = fresh(
        prompt(),
        vec![
            (
                N2,
                vec![at(6, vote_reply(1, true)), at(8, append_reply(1, true, 1))],
            ),
            (
                N4,
                vec![
                    at(10, query(1, ReadMode::Local, 5)),
                    at(10, untracked(2, ReadMode::Local)),
                ],
            ),
        ],
    );
    c.run(15);
    assert_eq!(Role::Leader, c.state().role);
    assert_eq!(
        strings(&["t=11 QueryHeld[client=n4, sequence=1, mode=LOCAL, seen=5, applied=1]"]),
        c.observed(held_notes)
    );
    assert_eq!(
        strings(&[
            "t=12 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]"
        ]),
        c.received_of_kind(N4, "QueryReply")
    );
}

#[test]
fn a_keep_alives_success_names_its_index() {
    let config = RaftConfig {
        session_timeout: 100,
        ..prompt()
    }
    .checked()
    .unwrap();
    let mut c = fresh(
        config,
        vec![
            (
                N2,
                vec![
                    at(6, vote_reply(1, true)),
                    at(9, append_reply(1, true, 2)),
                    at(13, append_reply(1, true, 4)),
                ],
            ),
            (
                N4,
                vec![
                    at(7, RaftBody::RegisterClient { sequence: 1 }),
                    at(11, request(2, "keepalive", 2, Some(0))),
                    at(11, request(3, "keepalive", 2, None)),
                ],
            ),
        ],
    );
    c.run(16);
    assert_eq!(
        strings(&["t=11 RegisterReply[sequence=1, session=2, leaderHint=n1]"]),
        c.received_of_kind(N4, "RegisterReply")
    );
    assert_eq!(
        strings(&[
            "t=15 ClientReply[sequence=2, applied=true, leaderHint=n1, index=3]",
            "t=15 ClientReply[sequence=3, applied=true, leaderHint=n1]",
        ]),
        c.received_of_kind(N4, "ClientReply")
    );
}

#[test]
fn a_leader_under_lease_serves_by_read_index_what_it_has_not_applied() {
    let leasing = RaftConfig {
        vote_lease: true,
        lease_bound: 1250,
        ..RaftConfig::new(10, 10, 4).unwrap()
    }
    .checked()
    .unwrap();
    let mut c = fresh(
        leasing,
        vec![
            (
                N2,
                vec![
                    at(11, vote_reply(1, true)),
                    at(
                        13,
                        RaftBody::AppendReply {
                            term: 1,
                            success: true,
                            match_index: 1,
                            probe: 1,
                        },
                    ),
                ],
            ),
            (
                N4,
                vec![
                    at(15, query(1, ReadMode::Lease, 2)),
                    at(15, untracked(2, ReadMode::Lease)),
                ],
            ),
        ],
    );
    c.run(19);
    assert_eq!(
        strings(&[
            "t=17 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1, lease=true]"
        ]),
        c.received_of_kind(N4, "QueryReply")
    );
    assert_eq!(
        strings(&["t=16 QueryHeld[client=n4, sequence=1, mode=LEASE, seen=2, applied=1]"]),
        c.observed(held_notes)
    );
    let appends = c.received_of_kind(N2, "AppendEntries");
    let ticks: Vec<&str> = appends
        .iter()
        .map(|line| &line[..line.find(' ').unwrap()])
        .collect();
    assert_eq!(vec!["t=13", "t=17", "t=17"], ticks);
    assert!(appends.last().unwrap().ends_with("probe=4]"));
}

#[test]
fn a_success_names_its_index_only_for_a_request_that_carried_seen() {
    let mut c = fresh(
        prompt(),
        vec![
            (
                N2,
                vec![at(6, vote_reply(1, true)), at(9, append_reply(1, true, 4))],
            ),
            (
                N4,
                vec![
                    at(7, request(1, "a=1", 0, Some(0))),
                    at(7, request(2, "b=1", 0, None)),
                    at(7, request(1, "a=1", 0, Some(0))),
                ],
            ),
        ],
    );
    c.run(12);
    assert_eq!(
        strings(&[
            "t=11 ClientReply[sequence=1, applied=true, leaderHint=n1, index=2]",
            "t=11 ClientReply[sequence=2, applied=true, leaderHint=n1]",
            "t=11 ClientReply[sequence=1, applied=true, leaderHint=n1, index=4]",
        ]),
        c.received_of_kind(N4, "ClientReply")
    );
    assert_eq!(
        strings(&[
            "t=10 EntryApplied[index=1, term=1, command=noop]",
            "t=10 EntryApplied[index=2, term=1, command=a=1, request=n4#1, seen=0, duplicate=false]",
            "t=10 EntryApplied[index=3, term=1, command=b=1, request=n4#2, duplicate=false]",
            "t=10 EntryApplied[index=4, term=1, command=a=1, request=n4#1, seen=0, duplicate=true]",
        ]),
        c.observed(applied_notes)
    );
}

/// n7's query `sequence` sent to n2 at `tick` carrying `seen`, answered `value` from `index` at `tick + 1`: the send,
/// the delivery, and the client's observation.
fn read(
    client: NodeId,
    tick: u64,
    sequence: i64,
    seen: Option<i64>,
    value: Option<&str>,
    index: i64,
) -> Vec<TraceEvent<Raft>> {
    let sent = SimTime::at(tick);
    let answered = SimTime::at(tick + 1);
    let query = RaftBody::ClientQuery {
        sequence,
        key: "x".to_string(),
        mode: ReadMode::Serializable,
        seen,
    };
    let reply = RaftBody::QueryReply {
        sequence,
        answered: true,
        value: value.map(str::to_string),
        index,
        leader_hint: None,
        lease: false,
    };
    vec![
        TraceEvent::Sent(
            sent,
            Message::new(2 * sequence, client, N2, sent, Rc::new(query)).unwrap(),
        ),
        TraceEvent::Delivered(
            answered,
            Message::new(2 * sequence + 1, N2, client, answered, Rc::new(reply)).unwrap(),
        ),
        TraceEvent::Observed(
            answered,
            client,
            RaftNote::QueryAnswered(answer_of(value, index, tick as i64)),
        ),
    ]
}

fn answer_of(value: Option<&str>, index: i64, invoked_at: i64) -> QueryAnswered {
    QueryAnswered {
        key: "x".to_string(),
        value: value.map(str::to_string),
        index,
        mode: ReadMode::Serializable,
        invoked_at,
        attempts: 1,
        lease: false,
    }
}

const N7: NodeId = NodeId::of(7);
const N8: NodeId = NodeId::of(8);

pub(super) fn n7_read(
    tick: u64,
    sequence: i64,
    seen: Option<i64>,
    value: Option<&str>,
    index: i64,
) -> Vec<TraceEvent<Raft>> {
    read(N7, tick, sequence, seen, value, index)
}

fn executed(tick: u64, index: i64, command: &str, sequence: i64) -> TraceEvent<Raft> {
    TraceEvent::Observed(
        SimTime::at(tick),
        N1,
        RaftNote::Applied {
            index,
            term: 1,
            command: command.to_string(),
            request: Some(RequestId::new(N7, sequence).unwrap()),
            duplicate: false,
            membership: None,
            expired: false,
            time: 0,
        },
    )
}

fn completed(tick: u64, command: &str) -> TraceEvent<Raft> {
    TraceEvent::Observed(
        SimTime::at(tick),
        N7,
        RaftNote::CommandCompleted {
            command: command.to_string(),
            attempts: 1,
        },
    )
}

#[test]
fn the_monitor_holds_a_tracking_client_to_what_it_had_seen() {
    let write = || vec![executed(1, 1, "x=1", 1), completed(2, "x=1")];
    let mut tracked = write();
    tracked.extend(read(N8, 2, 9, None, Some("1"), 1));
    tracked.extend(n7_read(3, 2, Some(1), None, 0));
    assert_eq!(
        strings(&[
            "t=4 n7: read of x at index 0 missed its own write at index 1, acknowledged before it sent the query"
        ]),
        violations(&tracked, 3)
    );
    let outcome = Reads::of(&tracked).pop().unwrap();
    assert_eq!(
        Before {
            own_write: 1,
            answered: 0,
            tracked: true
        },
        outcome.before
    );
    assert!(outcome.missed_own_write());
    // Untracked, the same read is measured, not a violation.
    let mut untracked = write();
    untracked.extend(n7_read(3, 2, None, None, 0));
    assert!(violations(&untracked, 3).is_empty());
    assert!(Reads::of(&untracked)[0].missed_own_write());
    // A query sent before the success was heard need not see the write: the trace's order decides.
    let mut early = vec![executed(1, 1, "x=1", 1)];
    early.extend(n7_read(2, 2, Some(0), None, 0).into_iter().take(1));
    early.push(completed(2, "x=1"));
    early.extend(n7_read(3, 2, Some(0), None, 0).into_iter().skip(1));
    assert!(violations(&early, 3).is_empty());
    assert_eq!(
        Before {
            own_write: 0,
            answered: 0,
            tracked: true
        },
        Reads::of(&early)[0].before
    );
    // A read is judged by the attempt that was answered.
    let mut retried = vec![executed(1, 1, "x=1", 1)];
    retried.extend(n7_read(2, 2, Some(0), None, 0).into_iter().take(1));
    retried.push(completed(2, "x=1"));
    retried.extend(n7_read(4, 3, Some(1), None, 0).into_iter().take(1));
    let late = SimTime::at(5);
    let reply = RaftBody::QueryReply {
        sequence: 2,
        answered: true,
        value: None,
        index: 0,
        leader_hint: None,
        lease: false,
    };
    retried.push(TraceEvent::Delivered(
        late,
        Message::new(5, N2, N7, SimTime::at(3), Rc::new(reply)).unwrap(),
    ));
    let mut answer = answer_of(None, 0, 2);
    answer.attempts = 2;
    retried.push(TraceEvent::Observed(
        late,
        N7,
        RaftNote::QueryAnswered(answer),
    ));
    assert!(violations(&retried, 3).is_empty());
    assert_eq!(
        Before {
            own_write: 0,
            answered: 0,
            tracked: true
        },
        Reads::of(&retried)[0].before
    );
    // A read answered from index 5, then a query sent after it answered from index 3: the client saw the state go
    // back.
    let back = || {
        let mut back = write();
        back.extend(n7_read(3, 2, Some(1), Some("1"), 5));
        back.extend(n7_read(5, 3, Some(5), Some("1"), 3));
        back
    };
    assert_eq!(
        strings(&[
            "t=6 n7: read of x at index 3 went back from index 5, read before it sent the query"
        ]),
        violations(&back(), 3)
    );
    assert!(Reads::of(&back()).pop().unwrap().went_backward());
    // What a client has read is the highest index of its answers, not the latest.
    let mut twice = back();
    twice.extend(n7_read(7, 4, Some(5), Some("1"), 4));
    assert_eq!(
        strings(&[
            "t=6 n7: read of x at index 3 went back from index 5, read before it sent the query",
            "t=8 n7: read of x at index 4 went back from index 5, read before it sent the query",
        ]),
        violations(&twice, 3)
    );
    // Likewise its own writes: a read sent after both is held to index 2, not to the write acknowledged last.
    let mut out_of_order = vec![
        executed(1, 1, "x=1", 1),
        executed(1, 2, "y=2", 5),
        completed(2, "y=2"),
        completed(3, "x=1"),
    ];
    out_of_order.extend(n7_read(4, 6, Some(2), Some("1"), 1));
    assert_eq!(
        strings(&[
            "t=5 n7: read of x at index 1 missed its own write at index 2, acknowledged before it sent the query"
        ]),
        violations(&out_of_order, 3)
    );
}

#[test]
fn seen_values_print_only_when_tracked() {
    assert_eq!(
        "ClientQuery[sequence=1, key=x, mode=LOCAL]",
        untracked(1, ReadMode::Local).to_string()
    );
    assert_eq!(
        "ClientQuery[sequence=1, key=x, mode=LOCAL, seen=0]",
        query(1, ReadMode::Local, 0).to_string()
    );
    let full = |seen| RaftBody::ClientRequest {
        sequence: 5,
        command: "a=1".to_string(),
        floor: 4,
        session: 3,
        after: 4,
        seen,
    };
    assert_eq!(
        "ClientRequest[sequence=5, command=a=1, session=3, floor=4, after=4]",
        full(None).to_string()
    );
    assert_eq!(
        "ClientRequest[sequence=5, command=a=1, session=3, floor=4, after=4, seen=9]",
        full(Some(9)).to_string()
    );
    let id = |floor, after, seen| {
        RequestId::naming(N7, 5, floor, 0, after)
            .unwrap()
            .seeing(seen)
            .unwrap()
    };
    assert_eq!(
        "n7#5, floor=4, after=4, seen=9",
        id(4, 4, Some(9)).to_string()
    );
    // The request itself drops seen, as it drops the floor and the predecessor; an empty seen orders first.
    let plain = RequestId::new(N7, 5).unwrap();
    assert_eq!(plain, id(4, 4, Some(9)).identity());
    assert_eq!(plain, id(0, 0, Some(0)).identity());
    assert!(id(0, 0, None) < id(0, 0, Some(0)));
    assert!(id(0, 0, Some(3)) < id(0, 0, Some(4)));
    let reply = |applied, index| RaftBody::ClientReply {
        sequence: 2,
        applied,
        leader_hint: Some(N1),
        expired: false,
        index,
    };
    assert_eq!(
        "ClientReply[sequence=2, applied=true, leaderHint=n1, index=7]",
        reply(true, 7).to_string()
    );
    assert_eq!(
        "ClientReply[sequence=2, applied=true, leaderHint=n1]",
        reply(true, 0).to_string()
    );
    assert_eq!(
        "QueryHeld[client=n7, sequence=1, mode=SERIALIZABLE, seen=3, applied=2]",
        query_held(N7, 1, ReadMode::Serializable, 3, 2)
            .unwrap()
            .to_string()
    );
    // Only a success names an index; an index seen is never negative; a query is held only below what its client
    // saw, and only in a mode answered at once from a server's own state.
    assert!(reply(false, 7).checked().is_err());
    assert!(reply(true, -1).checked().is_err());
    assert!(query(1, ReadMode::Local, -1).checked().is_err());
    assert!(full(Some(-1)).checked().is_err());
    assert!(RequestId::new(N7, 5).unwrap().seeing(Some(-1)).is_err());
    assert!(query_held(N7, 1, ReadMode::Serializable, 3, 3).is_err());
    assert!(query_held(N7, 1, ReadMode::ReadIndex, 3, 2).is_err());
    assert!(query_held(N7, 1, ReadMode::Follower, 3, 2).is_err());
    let policy = ClientPolicy::of(Mode::AtMostOnce, 1, 5).unwrap();
    assert!(!policy.seen());
    assert!(!policy.with_fifo(false).unwrap().seen());
    // Every way of deriving a policy keeps what it tracks.
    let tracking = policy.with_seen(true).unwrap();
    for derived in [
        tracking.with_reads(ReadMode::Local),
        tracking.reading_at(N2),
        tracking.reading_at_in(N2, ReadMode::Serializable),
        tracking.with_window(3),
        tracking.with_session(None),
        tracking.with_fifo(false),
    ] {
        assert!(derived.unwrap().seen());
    }
    assert!(!tracking.with_seen(false).unwrap().seen());
}
