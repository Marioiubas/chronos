//! Serializable reads (ADR-0035, R20), from Java's `SerializableReadTest`: one real RaftNode (n1) against scripted
//! peers and a scripted client n4. Every link has latency 1, so a message planned at t arrives at t + 1. `prompt()`:
//! n1 times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. The client's side is in
//! `client_tests.rs`; the property over faults is covered by the readers demo's sweep.

use super::*;

const THREE: [NodeId; 3] = [N1, N2, N3];

fn ask(at: i64, sequence: i64, key: &str, mode: ReadMode) -> Planned {
    (
        at,
        N1,
        RaftBody::ClientQuery {
            seen: None,
            sequence,
            key: key.to_string(),
            mode,
        },
    )
}

fn serializable(at: i64, sequence: i64, key: &str) -> Planned {
    ask(at, sequence, key, ReadMode::Serializable)
}

fn fresh(plans: Vec<(NodeId, Vec<Planned>)>) -> Cluster {
    cluster_with(4, server(prompt(), &THREE, first_three()), plans)
}

#[test]
fn any_server_answers_at_once_from_its_own_state() {
    let mut c = fresh(vec![
        (N2, vec![(1, N1, append(1, 0, 0, vec![e(1, "x=1")], 1))]),
        (
            N4,
            vec![
                serializable(2, 1, "x"),
                ask(3, 2, "x", ReadMode::ReadIndex),
                serializable(4, 3, "y"),
                serializable(8, 4, "x"),
            ],
        ),
    ]);
    c.run(12);
    assert_eq!(
        strings(&[
            "t=4 QueryReply[sequence=1, answered=true, value=1, index=1, leaderHint=n2]",
            "t=5 QueryReply[sequence=2, answered=false, value=null, index=0, leaderHint=n2]",
            "t=6 QueryReply[sequence=3, answered=true, value=null, index=1, leaderHint=n2]",
            "t=10 QueryReply[sequence=4, answered=true, value=1, index=1, leaderHint=null]",
        ]),
        c.received_of_kind(N4, "QueryReply")
    );
    assert_eq!(Role::Candidate, c.state().role);
    assert_eq!(2, c.state().term);
}

#[test]
fn a_new_leader_answers_before_its_no_op_commits() {
    let mut c = fresh(vec![
        (N2, vec![(6, N1, vote_reply(1, true))]),
        (
            N4,
            vec![serializable(7, 1, "x"), ask(7, 2, "x", ReadMode::ReadIndex)],
        ),
    ]);
    c.run(12);
    assert_eq!(Role::Leader, c.state().role);
    assert_eq!(
        strings(&["t=9 QueryReply[sequence=1, answered=true, value=null, index=0, leaderHint=n1]"]),
        c.received_of_kind(N4, "QueryReply")
    );
}

#[test]
fn a_transferring_leader_answers_with_its_target_as_hint() {
    let mut c = fresh(vec![
        (
            N2,
            vec![
                (6, N1, vote_reply(1, true)),
                (8, N1, append_reply(1, true, 1)),
            ],
        ),
        (
            N4,
            vec![
                serializable(11, 1, "x"),
                ask(11, 2, "x", ReadMode::ReadIndex),
            ],
        ),
    ]);
    c.input(10, transfer(N2));
    c.run(18);
    assert_eq!(
        strings(&["t=11 TimeoutNow[term=1]"]),
        c.received_of_kind(N2, "TimeoutNow")
    );
    assert_eq!(
        strings(&[
            "t=13 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n2]",
            "t=13 QueryReply[sequence=2, answered=false, value=null, index=0, leaderHint=n2]",
        ]),
        c.received_of_kind(N4, "QueryReply")
    );
    assert_eq!(state(1, Role::Leader, Some(N1), Some(N1)), c.state());
}

#[test]
fn a_follower_without_a_leader_or_halfway_through_a_snapshot_answers_too() {
    let five = snapshot(
        6,
        1,
        &[("a", "1"), ("b", "2"), ("c", "3"), ("d", "4"), ("e", "5")],
        6,
    );
    let piece = |from: i64, to: i64, done: bool| RaftBody::InstallSnapshot {
        term: 1,
        snapshot: Rc::new(five.slice(from, to).unwrap()),
        offset: from,
        done,
    };
    let mut c = fresh(vec![
        (
            N2,
            vec![(2, N1, piece(0, 2, false)), (5, N1, piece(2, 5, true))],
        ),
        (
            N4,
            vec![
                serializable(1, 1, "a"),
                serializable(3, 2, "a"),
                serializable(6, 3, "a"),
            ],
        ),
    ]);
    c.run(9);
    assert_eq!(
        strings(&[
            "t=3 QueryReply[sequence=1, answered=true, value=null, index=0, leaderHint=null]",
            "t=5 QueryReply[sequence=2, answered=true, value=null, index=0, leaderHint=n2]",
            "t=8 QueryReply[sequence=3, answered=true, value=1, index=6, leaderHint=n2]",
        ]),
        c.received_of_kind(N4, "QueryReply")
    );
    assert_eq!(6, c.subject.borrow().applied_index());
}

#[test]
fn servers_outside_their_membership_answer_too() {
    let mut spare = cluster_with(
        4,
        server(prompt(), &THREE, Membership::EMPTY),
        vec![(N4, vec![serializable(1, 1, "x")])],
    );
    spare.run(4);
    assert_eq!(
        strings(&[
            "t=3 QueryReply[sequence=1, answered=true, value=null, index=0, leaderHint=null]"
        ]),
        spare.received_of_kind(N4, "QueryReply")
    );
    let shrunk = Membership::of([N2, N3]);
    let entries = vec![
        e(1, "x=1"),
        LogEntry::configuration(1, shrunk.clone()).unwrap(),
    ];
    let mut removed = fresh(vec![
        (N2, vec![(1, N1, append(1, 0, 0, entries, 2))]),
        (N4, vec![serializable(3, 1, "x")]),
    ]);
    removed.run(6);
    assert_eq!(shrunk, removed.membership());
    assert_eq!(
        strings(&["t=5 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n2]"]),
        removed.received_of_kind(N4, "QueryReply")
    );
}

#[test]
fn the_mode_reads_at_a_home_and_is_not_linearizable() {
    assert_eq!("serializable", ReadMode::Serializable.label());
    assert_eq!(
        ReadMode::Serializable,
        ReadMode::parse("serializable").unwrap()
    );
    assert!(!ReadMode::Serializable.linearizable());
    assert!(ReadMode::Serializable.reads_at_home());
    let policy = ClientPolicy::of(Mode::ExactlyOnce, 1, 5).unwrap();
    assert!(policy.reading_at_in(N2, ReadMode::Local).is_err());
    let home = policy.reading_at_in(N2, ReadMode::Serializable).unwrap();
    assert_eq!(Some(N2), home.home());
    assert_eq!(
        ReadMode::Serializable,
        home.with_window(4).unwrap().read_mode()
    );
    assert_eq!(
        ReadMode::Follower,
        policy.reading_at(N2).unwrap().read_mode()
    );
}
