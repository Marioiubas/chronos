//! Snapshots in chunks and the anchor (ADR-0034, R19), from Java's `SnapshotTransferTest` and `SnapshotPartsTest`:
//! one real RaftNode (n1) against scripted peers. Every link has latency 1, so a peer's message planned at t arrives
//! at t + 1. `prompt()`: n1 times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. Java's
//! property over faults is covered by the catch-up demo's fixtures and the differential sweep.

use super::*;
use crate::network::MessageBody;

const N5: NodeId = NodeId::of(5);
const THREE: [NodeId; 3] = [N1, N2, N3];

/// The state of five commands and a no-op at index 6, of term 1: five records.
fn five_keys() -> Snapshot {
    snapshot(
        6,
        1,
        &[("a", "1"), ("b", "2"), ("c", "3"), ("d", "4"), ("e", "5")],
        6,
    )
}

fn seven_keys() -> Snapshot {
    snapshot(
        8,
        1,
        &[
            ("a", "1"),
            ("b", "2"),
            ("c", "3"),
            ("d", "4"),
            ("e", "5"),
            ("f", "6"),
            ("g", "7"),
        ],
        8,
    )
}

fn chunking() -> RaftConfig {
    RaftConfig {
        snapshot_chunk: 2,
        ..with_threshold(prompt(), 1)
    }
}

fn anchoring() -> RaftConfig {
    RaftConfig {
        snapshot_anchor: true,
        ..with_threshold(prompt(), 1)
    }
}

fn piece(term: i64, snapshot: &Snapshot, from: i64, to: i64, done: bool) -> RaftBody {
    RaftBody::InstallSnapshot {
        term,
        snapshot: Rc::new(snapshot.slice(from, to).unwrap()),
        offset: from,
        done,
    }
}

/// A chunk of term 1, as the trace prints it.
fn chunk(snapshot: &Snapshot, from: i64, to: i64, done: bool) -> String {
    piece(1, snapshot, from, to, done).to_string()
}

fn snapshot_reply(term: i64, index: i64, received: i64) -> RaftBody {
    RaftBody::SnapshotReply {
        term,
        index,
        received,
    }
}

fn held(at: i64, received: i64) -> Planned {
    (at, N1, snapshot_reply(1, 6, received))
}

fn five_commands() -> Vec<LogEntry> {
    entries(&["a=1", "b=2", "c=3", "d=4", "e=5"])
}

/// n1 holds a=1 to e=5 (term 1) and leads term 1 from t=7 (n2's vote at t=6), appending its no-op at 6; n2's
/// acknowledgement at t=8 commits it at t=9, and with a threshold of 1 n1 compacts at 6 then: five records.
fn leader(config: RaftConfig, n3: Vec<Planned>) -> Cluster {
    let node = RaftNode::new(config, &servers(&THREE), first_three(), five_commands()).unwrap();
    cluster_with(
        3,
        node,
        vec![
            (
                N2,
                vec![
                    (6, N1, vote_reply(1, true)),
                    (8, N1, append_reply(1, true, 6)),
                ],
            ),
            (N3, n3),
        ],
    )
}

/// A scripted leader n2 sends n1 (a follower with an empty log) these messages.
fn follower(leader: Vec<Planned>) -> Cluster {
    cluster_with(
        3,
        server(prompt(), &THREE, first_three()),
        vec![(N2, leader)],
    )
}

fn send(at: i64, snapshot: &Snapshot, from: i64, to: i64, done: bool) -> Planned {
    (at, N1, piece(1, snapshot, from, to, done))
}

/// n1 to n3 are members and n4 a spare; n1 leads from t=7 and compacts at 6 at t=9, as in [`leader`]; n2 also sends
/// `n2_more`, and n4 sends `n4`.
fn with_spare(config: RaftConfig, n2_more: Vec<Planned>, n4: Vec<Planned>) -> Cluster {
    let node = RaftNode::new(
        config,
        &servers(&[N1, N2, N3, N4]),
        first_three(),
        five_commands(),
    )
    .unwrap();
    let mut n2 = vec![
        (6, N1, vote_reply(1, true)),
        (8, N1, append_reply(1, true, 6)),
    ];
    n2.extend(n2_more);
    cluster_with(4, node, vec![(N2, n2), (N4, n4)])
}

#[test]
fn records_slice_in_order_and_append_back_to_the_whole() {
    let whole = five_keys();
    assert_eq!(5, whole.records());
    let first = whole.slice(0, 2).unwrap();
    let rest = whole.slice(2, 5).unwrap();
    assert_eq!(2, first.records());
    assert_eq!(whole, first.append(&rest).unwrap());
    assert_eq!(
        "InstallSnapshot[term=1, snapshot=Snapshot[index=6, term=1, values={a=1, b=2}, sessions={}, executed=6], \
         offset=0, done=false]",
        chunk(&whole, 0, 2, false)
    );
    // A whole snapshot prints as before ADR-0034, and a chunk's payload is its records.
    assert!(!install(1, whole.clone()).to_string().contains("offset"));
    assert_eq!(2, piece(1, &whole, 2, 4, false).payload());
    assert!(RaftBody::SnapshotReply {
        term: 1,
        index: 0,
        received: 0
    }
    .checked()
    .is_err());
}

#[test]
fn a_leader_sends_its_snapshot_in_chunks_one_at_a_time() {
    let mut c = leader(
        chunking(),
        vec![held(12, 2), held(16, 4), (18, N1, append_reply(1, true, 6))],
    );
    c.run(24);
    assert_eq!(
        strings(&["t=9 SnapshotTaken[index=6, term=1]"]),
        c.observed(taken_notes)
    );
    // The heartbeat at t=11 starts the transfer with records 0-1; n3's reply at t=13 brings records 2-3 at once,
    // the heartbeat at t=15 the same again, the reply at t=17 the last record, and the heartbeat at t=19 the last
    // again. Then entries.
    let five = five_keys();
    assert_eq!(
        vec![
            format!("t=12 {}", chunk(&five, 0, 2, false)),
            format!("t=14 {}", chunk(&five, 2, 4, false)),
            format!("t=16 {}", chunk(&five, 2, 4, false)),
            format!("t=18 {}", chunk(&five, 4, 5, true)),
            format!("t=20 {}", chunk(&five, 4, 5, true)),
        ],
        c.received_of_kind(N3, "InstallSnapshot")
    );
    assert!(c.received(N3).contains(
        &"t=24 AppendEntries[term=1, prevLogIndex=6, prevLogTerm=1, entries=[], leaderCommit=6]"
            .to_string()
    ));
    assert_eq!(state(1, Role::Leader, Some(N1), Some(N1)), c.state());
}

#[test]
fn a_follower_that_lost_its_part_gets_the_first_chunk_again() {
    let mut c = leader(
        chunking(),
        vec![held(12, 2), held(14, 0), (16, N1, snapshot_reply(1, 5, 4))],
    );
    c.run(21);
    let five = five_keys();
    assert_eq!(
        vec![
            format!("t=12 {}", chunk(&five, 0, 2, false)),
            format!("t=14 {}", chunk(&five, 2, 4, false)),
            format!("t=16 {}", chunk(&five, 2, 4, false)),
            format!("t=16 {}", chunk(&five, 0, 2, false)),
            format!("t=20 {}", chunk(&five, 0, 2, false)),
        ],
        c.received_of_kind(N3, "InstallSnapshot")
    );
}

#[test]
fn a_chunk_answer_is_hearing_for_check_quorum() {
    let checking = RaftConfig {
        check_quorum: true,
        ..chunking()
    };
    let mut c = leader(
        checking,
        vec![held(12, 2), held(16, 4), (18, N1, append_reply(1, true, 6))],
    );
    c.run(26);
    assert_eq!(state(1, Role::Leader, Some(N1), Some(N1)), c.state());
    // Without n3's answers, the check of t=19 finds no majority.
    let mut silent = leader(checking, vec![]);
    silent.run(20);
    assert_eq!(Role::Follower, silent.state().role);
    // An answer that moves no offset is hearing too.
    let mut no_news = leader(checking, vec![held(12, 0), held(16, 0)]);
    no_news.run(20);
    assert_eq!(state(1, Role::Leader, Some(N1), Some(N1)), no_news.state());
}

#[test]
fn a_follower_appends_chunks_in_order_and_installs_with_the_last() {
    let five = five_keys();
    let mut c = follower(vec![
        send(1, &five, 0, 2, false),
        send(3, &five, 4, 5, true), // beyond a gap: nothing appended
        send(5, &five, 2, 4, false),
        send(7, &five, 0, 2, false), // already held: nothing appended, the part kept
        send(9, &five, 4, 5, true),
    ]);
    c.run(12);
    assert_eq!(
        strings(&[
            "t=3 SnapshotReply[term=1, index=6, received=2]",
            "t=5 SnapshotReply[term=1, index=6, received=2]",
            "t=7 SnapshotReply[term=1, index=6, received=4]",
            "t=9 SnapshotReply[term=1, index=6, received=4]",
            "t=11 AppendReply[term=1, success=true, matchIndex=6]",
        ]),
        c.received(N2)
    );
    assert_eq!(
        strings(&["t=10 SnapshotInstalled[index=6, term=1]"]),
        c.observed(installed_notes)
    );
    assert_eq!(Some(five.clone()), c.snapshot());
    assert_eq!(6, c.commit());
    // Every chunk is leader contact: n1, which times out 6 ticks after a reset, never stands.
    assert!(c
        .observed(state_notes)
        .iter()
        .all(|line| !line.contains("CANDIDATE")));
    assert_eq!(state(1, Role::Follower, None, Some(N2)), c.state());
}

#[test]
fn a_first_chunk_of_another_snapshot_replaces_the_part_and_a_crash_loses_it() {
    let (five, seven) = (five_keys(), seven_keys());
    let mut c = follower(vec![
        send(1, &five, 0, 2, false),
        send(3, &seven, 0, 2, false), // another snapshot's first chunk replaces the part
        send(5, &five, 2, 4, false),  // a later chunk of the first: not held, so received 0
        send(9, &seven, 2, 4, false), // after the crash: the part is lost
    ]);
    c.network.schedule_crash(SimTime::at(7), N1).unwrap();
    c.network.schedule_recover(SimTime::at(8), N1).unwrap();
    c.run(12);
    assert_eq!(
        strings(&[
            "t=3 SnapshotReply[term=1, index=6, received=2]",
            "t=5 SnapshotReply[term=1, index=8, received=2]",
            "t=7 SnapshotReply[term=1, index=6, received=0]",
            "t=11 SnapshotReply[term=1, index=8, received=0]",
        ]),
        c.received(N2)
    );
    assert_eq!(None, c.snapshot());
    assert!(c.observed(installed_notes).is_empty());
}

#[test]
fn a_chunk_of_a_committed_snapshot_is_answered_at_once() {
    let mut commands = five_commands();
    commands.push(e(1, NOOP));
    let mut c = follower(vec![
        (1, N1, append(1, 0, 0, commands, 6)),
        send(3, &five_keys(), 0, 2, false),
    ]);
    c.run(6);
    assert_eq!(
        strings(&[
            "t=3 AppendReply[term=1, success=true, matchIndex=6]",
            "t=5 AppendReply[term=1, success=true, matchIndex=6]",
        ]),
        c.received(N2)
    );
    assert_eq!(None, c.snapshot());
    assert_eq!(6, c.log().len());
}

#[test]
fn a_chunk_of_the_same_index_but_another_term_is_another_snapshot() {
    let five = five_keys();
    let second = snapshot(
        6,
        2,
        &[("a", "1"), ("b", "2"), ("c", "3"), ("d", "4"), ("e", "5")],
        6,
    );
    let mut c = follower(vec![
        (1, N1, piece(2, &five, 0, 2, false)),
        (3, N1, piece(2, &second, 0, 2, false)),
        (5, N1, piece(2, &second, 2, 4, false)),
    ]);
    c.run(8);
    assert_eq!(
        strings(&[
            "t=3 SnapshotReply[term=2, index=6, received=2]",
            "t=5 SnapshotReply[term=2, index=6, received=2]",
            "t=7 SnapshotReply[term=2, index=6, received=4]",
        ]),
        c.received(N2)
    );
}

#[test]
fn a_transfer_keeps_its_snapshot_once_the_peer_holds_part_of_it() {
    let node = RaftNode::new(chunking(), &servers(&THREE), first_three(), five_commands()).unwrap();
    let mut c = cluster_with(
        3,
        node,
        vec![
            (
                N2,
                vec![
                    (6, N1, vote_reply(1, true)),
                    (8, N1, append_reply(1, true, 6)),
                    (13, N1, append_reply(1, true, 7)),
                ],
            ),
            (
                N3,
                vec![held(12, 2), held(16, 4), (18, N1, append_reply(1, true, 6))],
            ),
        ],
    );
    c.input(12, command("f=6"));
    c.run(24);
    assert_eq!(
        strings(&[
            "t=9 SnapshotTaken[index=6, term=1]",
            "t=14 SnapshotTaken[index=7, term=1]"
        ]),
        c.observed(taken_notes)
    );
    let five = five_keys();
    let seven = snapshot(
        7,
        1,
        &[
            ("a", "1"),
            ("b", "2"),
            ("c", "3"),
            ("d", "4"),
            ("e", "5"),
            ("f", "6"),
        ],
        7,
    );
    assert_eq!(
        vec![
            format!("t=12 {}", chunk(&five, 0, 2, false)),
            format!("t=13 {}", chunk(&five, 0, 2, false)),
            format!("t=14 {}", chunk(&five, 2, 4, false)),
            format!("t=16 {}", chunk(&five, 2, 4, false)),
            format!("t=18 {}", chunk(&five, 4, 5, true)),
            format!("t=20 {}", chunk(&five, 4, 5, true)),
            format!("t=20 {}", chunk(&seven, 0, 2, false)),
            format!("t=24 {}", chunk(&seven, 0, 2, false)),
        ],
        c.received_of_kind(N3, "InstallSnapshot")
    );
}

#[test]
fn a_learners_chunks_are_progress_for_its_addition() {
    let mut c = with_spare(
        chunking(),
        vec![],
        vec![
            (14, N1, snapshot_reply(1, 6, 2)),
            (19, N1, snapshot_reply(1, 6, 4)),
            (24, N1, append_reply(1, true, 6)),
        ],
    );
    c.input(10, add(N4));
    c.run(26);
    assert!(c.observed(change_aborted_notes).is_empty());
    let configs: Vec<String> = c
        .observed(appended_notes)
        .into_iter()
        .filter(|note| note.contains("config"))
        .collect();
    assert_eq!(
        strings(&["t=25 EntryAppended[index=7, term=1, command=config, membership=n1,n2,n3,n4]"]),
        configs
    );
    let five = five_keys();
    assert_eq!(
        vec![
            format!("t=11 {}", chunk(&five, 0, 2, false)),
            format!("t=12 {}", chunk(&five, 0, 2, false)),
            format!("t=16 {}", chunk(&five, 0, 2, false)),
            format!("t=16 {}", chunk(&five, 2, 4, false)),
            format!("t=20 {}", chunk(&five, 2, 4, false)),
            format!("t=21 {}", chunk(&five, 4, 5, true)),
            format!("t=24 {}", chunk(&five, 4, 5, true)),
        ],
        c.received_of_kind(N4, "InstallSnapshot")
    );
}

#[test]
fn a_joint_change_waits_on_its_slowest_learners_chunks() {
    let five_servers = [N1, N2, N3, N4, N5];
    let start = |plans: Vec<(NodeId, Vec<Planned>)>| {
        let node = RaftNode::new(
            chunking(),
            &servers(&five_servers),
            first_three(),
            five_commands(),
        )
        .unwrap();
        let mut c = cluster_with(5, node, plans);
        c.input(
            10,
            RaftBody::Change(MembershipChange::joint(Membership::of(five_servers)).unwrap()),
        );
        c
    };
    let n2 = || {
        vec![
            (6, N1, vote_reply(1, true)),
            (8, N1, append_reply(1, true, 6)),
        ]
    };
    // n4 stores chunks, n5 never answers: the slowest learner makes no progress, so the change is aborted at t=16.
    let mut c = start(vec![(N2, n2()), (N4, vec![held(12, 2), held(14, 4)])]);
    c.run(18);
    let aborted = c.observed(change_aborted_notes);
    assert_eq!(1, aborted.len());
    assert!(aborted[0].starts_with("t=16 "));
    // The slowest learner's own chunks count, whatever the others hold: n4 acknowledges the whole log at once, while
    // n5 holds two records at t=15 and four at t=20; each answer restarts the timer, and C_old,new is appended at 7
    // at t=25.
    let mut joint = start(vec![
        (N2, n2()),
        (N4, vec![(11, N1, append_reply(1, true, 6))]),
        (
            N5,
            vec![held(14, 2), held(19, 4), (24, N1, append_reply(1, true, 6))],
        ),
    ]);
    joint.run(26);
    assert!(joint.observed(change_aborted_notes).is_empty());
    let configs: Vec<String> = joint
        .observed(appended_notes)
        .into_iter()
        .filter(|note| note.contains("command=config"))
        .map(|note| note[..note.find(',').unwrap()].to_string())
        .collect();
    assert_eq!(strings(&["t=25 EntryAppended[index=7"]), configs);
}

#[test]
fn a_follower_one_reply_behind_gets_entries_anchored_at_the_snapshot() {
    let mut silent = leader(anchoring(), vec![]);
    silent.run(17);
    let whole = install(1, silent.snapshot().unwrap()).to_string();
    let opening = [
        "t=7 RequestVote[term=1, lastLogIndex=5, lastLogTerm=1]".to_string(),
        "t=8 AppendEntries[term=1, prevLogIndex=5, prevLogTerm=1, entries=[LogEntry[term=1, command=noop]], \
         leaderCommit=0]"
            .to_string(),
        "t=12 AppendEntries[term=1, prevLogIndex=6, prevLogTerm=1, entries=[], leaderCommit=6]".to_string(),
    ];
    let mut expected = opening.to_vec();
    expected.push(format!("t=16 {whole}"));
    assert_eq!(expected, silent.received(N3));
    // A refusal shows n3 lacks what n1 sent it: the snapshot goes at once, and again with the next heartbeat.
    let mut refusing = leader(anchoring(), vec![(12, N1, append_reply(1, false, 0))]);
    refusing.run(17);
    let mut expected = opening.to_vec();
    expected.push(format!("t=14 {whole}"));
    expected.push(format!("t=16 {whole}"));
    assert_eq!(expected, refusing.received(N3));
    // Without the anchor, the heartbeat of t=11 already sends the snapshot.
    let mut plain = leader(with_threshold(prompt(), 1), vec![]);
    plain.run(13);
    assert_eq!(
        vec![format!("t=12 {whole}")],
        plain.received_of_kind(N3, "InstallSnapshot")
    );
}

#[test]
fn a_chunk_answer_reopens_the_anchors_window() {
    let config = RaftConfig {
        snapshot_anchor: true,
        ..chunking()
    };
    let mut c = leader(config, vec![held(16, 2)]);
    c.run(21);
    let anchored =
        "AppendEntries[term=1, prevLogIndex=6, prevLogTerm=1, entries=[], leaderCommit=6]";
    assert_eq!(
        vec![
            "t=7 RequestVote[term=1, lastLogIndex=5, lastLogTerm=1]".to_string(),
            "t=8 AppendEntries[term=1, prevLogIndex=5, prevLogTerm=1, entries=[LogEntry[term=1, command=noop]], \
             leaderCommit=0]"
                .to_string(),
            format!("t=12 {anchored}"),
            format!("t=16 {}", chunk(&five_keys(), 0, 2, false)),
            format!("t=18 {anchored}"),
            format!("t=20 {anchored}"),
        ],
        c.received(N3)
    );
}

#[test]
fn a_new_leadership_starts_its_transfers_from_the_first_record() {
    let node = RaftNode::new(chunking(), &servers(&THREE), first_three(), five_commands()).unwrap();
    let mut c = cluster_with(
        3,
        node,
        vec![
            (
                N2,
                vec![
                    (6, N1, vote_reply(1, true)),
                    (8, N1, append_reply(1, true, 6)),
                    (14, N1, append(2, 6, 1, vec![], 6)),
                    (22, N1, vote_reply(3, true)),
                ],
            ),
            (N3, vec![held(12, 2), (24, N1, append_reply(3, false, 0))]),
        ],
    );
    c.run(27);
    assert_eq!(state(3, Role::Leader, Some(N1), Some(N1)), c.state());
    let five = five_keys();
    assert_eq!(
        vec![
            format!("t=12 {}", chunk(&five, 0, 2, false)),
            format!("t=14 {}", chunk(&five, 2, 4, false)),
            format!("t=16 {}", chunk(&five, 2, 4, false)),
            format!("t=26 {}", piece(3, &five, 0, 2, false)),
        ],
        c.received_of_kind(N3, "InstallSnapshot")
    );
}

#[test]
fn a_chunk_answer_of_an_earlier_term_is_not_hearing() {
    let late = || vec![held(14, 2), held(16, 4)];
    let checking = RaftConfig {
        check_quorum: true,
        ..prompt()
    };
    let mut c = cluster_with(
        3,
        server(checking, &THREE, first_three()),
        vec![(N2, vec![(12, N1, vote_reply(2, true))]), (N3, late())],
    );
    c.run(18);
    assert_eq!(state(2, Role::Leader, Some(N1), Some(N1)), c.state());
    c.run(20);
    assert_eq!(state(2, Role::Follower, Some(N1), None), c.state());
}

#[test]
fn a_new_leadership_forgets_the_records_peers_held() {
    let mut c = with_spare(
        chunking(),
        vec![
            (14, N1, append(2, 6, 1, vec![], 6)),
            (22, N1, vote_reply(3, true)),
        ],
        vec![held(11, 2), held(13, 4), (25, N1, snapshot_reply(3, 6, 2))],
    );
    c.input(10, RaftBody::CatchUp { server: N4 });
    c.input(24, add(N4));
    c.run(34);
    assert_eq!(state(3, Role::Leader, Some(N1), Some(N1)), c.state());
    assert_eq!(
        strings(&[
            "t=32 MembershipChangeAborted[term=3, change=AddServer[server=n4], reason=TIMEOUT]"
        ]),
        c.observed(change_aborted_notes)
    );
    // In one leadership the mark reached while caught up ahead counts: two records after four is no progress.
    let mut ahead = with_spare(
        chunking(),
        vec![],
        vec![held(11, 2), held(13, 4), held(17, 2)],
    );
    ahead.input(10, RaftBody::CatchUp { server: N4 });
    ahead.input(16, add(N4));
    ahead.run(24);
    assert_eq!(
        strings(&[
            "t=22 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=TIMEOUT]"
        ]),
        ahead.observed(change_aborted_notes)
    );
}
