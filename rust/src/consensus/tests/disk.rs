//! Disks (ADR-0038, R22), from Java's `DiskTest`: one real RaftNode (n1) against scripted peers, every link latency 1,
//! so a message planned at t arrives at t + 1. `disk_patient()`: n1 never times out within these tests, and its disk
//! takes 3 ticks to sync; `disk_prompt()`: n1 times out exactly 6 ticks after any reset, with the same disk. The
//! power-loss demo's own checks are in `app/power_loss_tests.rs`.

use super::*;
use crate::consensus::disk::{Disk, Image, Write};
use crate::simulation::SplitMix64;

const THREE: [NodeId; 3] = [N1, N2, N3];

fn with_disk(config: RaftConfig, delay: i32) -> RaftConfig {
    RaftConfig {
        disk_delay: delay,
        ..config
    }
    .checked()
    .unwrap()
}

/// n1 never times out within these tests; its disk takes 3 ticks to sync.
fn disk_patient() -> RaftConfig {
    with_disk(config(50, 50, 4), 3)
}

/// n1 times out exactly 6 ticks after any reset; its disk takes 3 ticks to sync.
fn disk_prompt() -> RaftConfig {
    with_disk(config(6, 6, 4), 3)
}

/// The configuration answering before its writes are synced.
fn later(config: RaftConfig) -> RaftConfig {
    RaftConfig {
        persist_later: true,
        ..config
    }
    .checked()
    .unwrap()
}

/// The configuration whose crashes keep a drawn prefix of the unsynced writes.
fn torn(config: RaftConfig) -> RaftConfig {
    RaftConfig {
        torn_writes: true,
        ..config
    }
    .checked()
    .unwrap()
}

fn three(config: RaftConfig, plans: Vec<(NodeId, Vec<Planned>)>) -> Cluster {
    cluster_of(3, &THREE, config, vec![], plans)
}

/// n2's AppendEntries of term 1 with entries a and b and commit 0, sent at t=1.
fn two_entries() -> Vec<(NodeId, Vec<Planned>)> {
    vec![(N2, vec![(1, N1, append(1, 0, 0, entries(&["a", "b"]), 0))])]
}

fn restored(note: &RaftNote) -> bool {
    matches!(note, RaftNote::DiskRestored { .. })
}

fn halted(note: &RaftNote) -> bool {
    matches!(note, RaftNote::Halted(_))
}

fn states(note: &RaftNote) -> bool {
    matches!(note, RaftNote::State(_))
}

fn leading(c: &Cluster) -> Vec<String> {
    c.observed(states)
        .into_iter()
        .filter(|note| note.contains("LEADER"))
        .collect()
}

fn crash_and_recover(c: &mut Cluster, crash: u64, recover: u64) {
    c.network.schedule_crash(SimTime::at(crash), N1).unwrap();
    c.network
        .schedule_recover(SimTime::at(recover), N1)
        .unwrap();
}

#[test]
fn a_follower_answers_only_once_its_writes_are_synced() {
    // t=2: n1 adopts term 1 (write 1, the sync due at 2 + 3 = 5) and appends a and b (writes 2 and 3); its reply waits.
    // t=5: the sync makes all three durable and the reply leaves, reaching n2 at t=6.
    let mut first = three(disk_patient(), two_entries());
    first.run_until(3).unwrap();
    assert_eq!(first.subject.borrow().unsynced_writes(), 3);
    assert_eq!(first.subject.borrow().held_messages(), 1);
    assert!(first.subject.borrow().stored_log().is_empty());
    first.run_until(6).unwrap();
    assert_eq!(first.subject.borrow().unsynced_writes(), 0);
    assert_eq!(first.subject.borrow().held_messages(), 0);
    assert_eq!(first.subject.borrow().stored_log(), entries(&["a", "b"]));
    assert_eq!(
        first.received(N2),
        strings(&["t=6 AppendReply[term=1, success=true, matchIndex=2]"])
    );
    // Without a disk, and when answering early, the reply leaves at t=2 and arrives at t=3.
    for config in [config(50, 50, 4), later(disk_patient())] {
        let mut other = three(config, two_entries());
        other.run_until(6).unwrap();
        assert_eq!(
            other.received(N2),
            strings(&["t=3 AppendReply[term=1, success=true, matchIndex=2]"])
        );
    }
}

#[test]
fn a_crash_loses_the_writes_not_yet_synced() {
    // A crash at t=4, before the sync due at t=5: the three writes are lost and the held reply never leaves.
    let mut c = three(disk_patient(), two_entries());
    crash_and_recover(&mut c, 4, 6);
    c.run_until(10).unwrap();
    assert_eq!(
        c.observed(restored),
        strings(&["t=6 DiskRestored[kept=0, lost=3, term=0, vote=null, lastIndex=0]"])
    );
    assert_eq!(c.state(), state(0, Role::Follower, None, None));
    assert!(c.log().is_empty());
    assert!(c.received(N2).is_empty());
    // Its term went from 1 back to 0, but it had told nobody: the monitor checks it from what its disk kept.
    assert!(violations(c.network.trace(), 3).is_empty());
    // A crash at t=5, the sync's own tick, scheduled before the run, comes first and loses them too; one at t=6, after
    // the sync, loses nothing and is not observed.
    let mut same = three(disk_patient(), two_entries());
    crash_and_recover(&mut same, 5, 6);
    same.run_until(10).unwrap();
    assert_eq!(
        same.observed(restored),
        strings(&["t=6 DiskRestored[kept=0, lost=3, term=0, vote=null, lastIndex=0]"])
    );
    let mut after = three(disk_patient(), two_entries());
    crash_and_recover(&mut after, 6, 7);
    after.run_until(10).unwrap();
    assert!(after.observed(restored).is_empty());
    assert_eq!(after.log(), entries(&["a", "b"]));
}

#[test]
fn a_torn_crash_keeps_a_prefix_drawn_from_the_disk_stream() {
    // With torn writes, recovery keeps the first k of the 3 unsynced writes, k uniform in 0..3: the first draw of the
    // stream (seed 0, domain 4, node 1) with bound 4 is 1, so n1 keeps its term and loses both entries.
    assert_eq!(SplitMix64::stream(0, &[4, 1]).next_bounded(4).unwrap(), 1);
    let mut c = three(torn(disk_patient()), two_entries());
    crash_and_recover(&mut c, 4, 6);
    c.run_until(10).unwrap();
    assert_eq!(
        c.observed(restored),
        strings(&["t=6 DiskRestored[kept=1, lost=2, term=1, vote=null, lastIndex=0]"])
    );
    assert_eq!(c.state(), state(1, Role::Follower, None, None));
    assert!(c.log().is_empty());
    // One draw more than the same run without torn writes: the tear's, on the disk stream.
    let mut lost = three(disk_patient(), two_entries());
    crash_and_recover(&mut lost, 4, 6);
    lost.run_until(10).unwrap();
    assert_eq!(lost.network.draws() + 1, c.network.draws());
}

#[test]
fn answering_early_forgets_what_it_acknowledged() {
    // persist=later: the reply leaves at t=2 (n2 hears matchIndex 2 at t=3), and the crash at t=4 still loses both
    // entries, so n1 holds nothing it acknowledged.
    let mut c = three(later(disk_patient()), two_entries());
    crash_and_recover(&mut c, 4, 6);
    c.run_until(10).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&["t=3 AppendReply[term=1, success=true, matchIndex=2]"])
    );
    assert!(c.log().is_empty());
    assert_eq!(
        c.observed(restored),
        strings(&["t=6 DiskRestored[kept=0, lost=3, term=0, vote=null, lastIndex=0]"])
    );
}

/// How many distinct candidates `voter` sent a granted VoteReply of `term` to.
fn grants(trace: &[TraceEvent<Raft>], voter: NodeId, term: i64) -> usize {
    trace
        .iter()
        .filter_map(|event| match event {
            TraceEvent::Sent(_, message)
                if message.source() == voter
                    && matches!(message.body(), RaftBody::VoteReply { term: t, granted: true } if *t == term) =>
            {
                Some(message.destination())
            }
            _ => None,
        })
        .collect::<BTreeSet<_>>()
        .len()
}

#[test]
fn a_lost_vote_is_granted_twice_only_when_answered_early() {
    // n3 asks for n1's vote in term 1 (sent at 1, at n1 at 2: writes term 1, then the vote), n1 crashes at t=4 and
    // recovers at t=6 with neither, and n2 asks in term 1 at t=7 (at n1 at 8).
    let plans = || {
        vec![
            (N3, vec![(1, N1, request_vote(1, 0, 0))]),
            (N2, vec![(7, N1, request_vote(1, 0, 0))]),
        ]
    };
    // Persisting first: n3's grant waited for the sync at t=5 and was lost with the crash; n2's leaves at the sync of
    // t=8 + 3 = 11 and arrives at t=12. One grant in term 1.
    let mut first = three(disk_patient(), plans());
    crash_and_recover(&mut first, 4, 6);
    first.run_until(13).unwrap();
    assert!(first.received(N3).is_empty());
    assert_eq!(
        first.received(N2),
        strings(&["t=12 VoteReply[term=1, granted=true]"])
    );
    assert_eq!(
        first.observed(restored),
        strings(&["t=6 DiskRestored[kept=0, lost=2, term=0, vote=null, lastIndex=0]"])
    );
    // Answering early: n3 hears its grant at t=3, and n2 at t=9: two candidates granted in one term.
    let mut early = three(later(disk_patient()), plans());
    crash_and_recover(&mut early, 4, 6);
    early.run_until(13).unwrap();
    assert_eq!(
        early.received(N3),
        strings(&["t=3 VoteReply[term=1, granted=true]"])
    );
    assert_eq!(
        early.received(N2),
        strings(&["t=9 VoteReply[term=1, granted=true]"])
    );
    assert_eq!(grants(early.network.trace(), N1, 1), 2);
    // The monitor follows n1's disk: neither vote is a violation by itself; a second leader would be.
    assert!(violations(early.network.trace(), 3).is_empty());
}

#[test]
fn a_leader_counts_itself_only_for_entries_it_has_synced() {
    // A one-member cluster (n1 alone; n2 a silent node outside it): n1 times out at t=6 and votes for itself (a write,
    // the sync due at 6 + 3 = 9). Persisting first, its vote counts only once synced, so it leads at t=9 and appends its
    // no-op (a write, the sync due at 12); it counts itself for the no-op only once its disk holds it (§10.2.1), and
    // applies it at t=12. Without a disk, or answering early, all at t=6.
    let mut first = cluster_of(2, &[N1], disk_prompt(), vec![], vec![]);
    first.run_until(13).unwrap();
    assert_eq!(
        leading(&first),
        strings(&["t=9 RaftState[term=1, role=LEADER, votedFor=n1, leader=n1]"])
    );
    assert_eq!(
        first.observed(applied_notes),
        strings(&["t=12 EntryApplied[index=1, term=1, command=noop]"])
    );
    for config in [config(6, 6, 4), later(disk_prompt())] {
        let mut other = cluster_of(2, &[N1], config, vec![], vec![]);
        other.run_until(13).unwrap();
        assert_eq!(
            other.observed(applied_notes),
            strings(&["t=6 EntryApplied[index=1, term=1, command=noop]"])
        );
    }
}

#[test]
fn a_lone_candidate_counts_its_own_vote_only_once_synced() {
    // n1 alone in its membership stands for term 1 at t=6 (its term and vote a write, the sync due at 9) and crashes at
    // t=7, before the sync: back at t=9 its disk holds term 0, and it never led on the term it lost. It stands for
    // term 1 again at 9 + 6 = 15, leads it at the sync of 18, and applies its no-op at the sync of 21: one leadership of
    // term 1, no violation.
    let mut c = cluster_of(2, &[N1], disk_prompt(), vec![], vec![]);
    crash_and_recover(&mut c, 7, 9);
    c.run_until(22).unwrap();
    assert_eq!(
        c.observed(restored),
        strings(&["t=9 DiskRestored[kept=0, lost=1, term=0, vote=null, lastIndex=0]"])
    );
    assert_eq!(
        leading(&c),
        strings(&["t=18 RaftState[term=1, role=LEADER, votedFor=n1, leader=n1]"])
    );
    assert_eq!(
        c.observed(applied_notes),
        strings(&["t=21 EntryApplied[index=1, term=1, command=noop]"])
    );
    assert!(violations(c.network.trace(), 1).is_empty());
}

/// n2's grant (sent at 7) makes n1 leader of term 1 at t=8; n3's AppendEntries of term 1 (sent at 9) reaches it at
/// t=10: two leaders in one term.
fn two_leaders() -> Vec<(NodeId, Vec<Planned>)> {
    vec![
        (
            N2,
            vec![
                (7, N1, vote_reply(1, true)),
                (11, N1, append_reply(1, true, 1)),
            ],
        ),
        (N3, vec![(9, N1, append(1, 0, 0, vec![], 0))]),
    ]
}

#[test]
fn a_server_answering_early_halts_where_others_fail() {
    let mut early = three(later(disk_prompt()), two_leaders());
    early.run_until(20).unwrap();
    assert!(!early.network.failed());
    assert!(early.subject.borrow().halted());
    assert_eq!(
        early.observed(halted),
        strings(&["t=10 Halted[reason=Two leaders in term 1: n1 and n3]"])
    );
    assert_eq!(early.state(), state(1, Role::Follower, Some(N1), None));
    // Its last state note is the follower it became, for the monitor, the timeline, and the laboratory.
    assert_eq!(
        early.observed(states).last().unwrap(),
        "t=10 RaftState[term=1, role=FOLLOWER, votedFor=n1, leader=null]"
    );
    // Halted, it times nothing and answers nothing: no timer of n1 fires after t=10, and nothing it sends after.
    assert!(!early.network.trace().iter().any(|event| match event {
        TraceEvent::TimerFired(time, node, _) => time.ticks() > 10 && *node == N1,
        TraceEvent::Sent(time, message) => time.ticks() > 10 && message.source() == N1,
        _ => false,
    }));
    assert_eq!(
        violations(early.network.trace(), 3)
            .into_iter()
            .filter(|line| line.contains("halted"))
            .collect::<Vec<_>>(),
        strings(&["t=10 n1: halted: Two leaders in term 1: n1 and n3"])
    );
    // Persisting first, or without a disk, the same state fails the run: there it would be a bug.
    for config in [disk_prompt(), config(6, 6, 4)] {
        let mut failing = three(config, two_leaders());
        assert_eq!(
            failing.run_until(20),
            Err(Error::Impossible("Two leaders in term 1: n1 and n3".into()))
        );
        assert!(failing.network.failed());
    }
}

#[test]
fn a_follower_asked_to_truncate_an_applied_entry_halts() {
    // n2, leading term 1, sends a with commit 1 at t=1: n1 appends and applies it at t=2. n3, claiming term 2, sends 2:x
    // at index 1 at t=3: at t=4 n1 adopts term 2 and is asked to truncate the entry it applied. Answering early, n1
    // halts with the check's message.
    let plans = || {
        vec![
            (N2, vec![(1, N1, append(1, 0, 0, entries(&["a"]), 1))]),
            (N3, vec![(3, N1, append(2, 0, 0, vec![e(2, "x")], 0))]),
        ]
    };
    let mut early = three(later(disk_patient()), plans());
    early.run_until(10).unwrap();
    assert!(!early.network.failed());
    assert!(early.subject.borrow().halted());
    assert_eq!(
        early.observed(applied_notes),
        strings(&["t=2 EntryApplied[index=1, term=1, command=a]"])
    );
    assert_eq!(
        early.observed(halted),
        strings(&["t=4 Halted[reason=Refusing to truncate committed entry 1]"])
    );
    assert_eq!(early.state(), state(2, Role::Follower, None, None));
    assert_eq!(
        violations(early.network.trace(), 3)
            .into_iter()
            .filter(|line| line.contains("halted"))
            .collect::<Vec<_>>(),
        strings(&["t=4 n1: halted: Refusing to truncate committed entry 1"])
    );
    // Persisting first, or without a disk, the same state fails the run.
    for config in [disk_patient(), config(50, 50, 4)] {
        let mut failing = three(config, plans());
        assert_eq!(
            failing.run_until(10),
            Err(Error::Impossible(
                "Refusing to truncate committed entry 1".into()
            ))
        );
        assert!(failing.network.failed());
    }
}

#[test]
fn every_other_failure_still_fails_the_run_when_answering_early() {
    // Only the two named checks halt a server answering early. A leader told to time out (n1 leads term 1 at t=8; n3's
    // TimeoutNow of term 1 reaches it at t=10) fails the run, as does a Raft message from n4, which is not a server
    // (at t=2): neither is counted as a halt.
    let mut leader = three(
        later(disk_prompt()),
        vec![
            (N2, vec![(7, N1, vote_reply(1, true))]),
            (N3, vec![(9, N1, RaftBody::TimeoutNow { term: 1 })]),
        ],
    );
    assert!(matches!(leader.run_until(20), Err(Error::State(_))));
    assert!(leader.network.failed());
    assert!(!leader.subject.borrow().halted());
    assert!(leader.observed(halted).is_empty());
    let mut stranger = cluster_of(
        4,
        &THREE,
        later(disk_patient()),
        vec![],
        vec![(N4, vec![(1, N1, append(1, 0, 0, vec![], 0))])],
    );
    assert!(matches!(stranger.run_until(10), Err(Error::Argument(_))));
    assert!(stranger.network.failed());
    assert!(!stranger.subject.borrow().halted());
}

#[test]
fn a_lost_write_can_reach_a_transfer_check_that_fails_the_run() {
    // Answering early: n2, leading term 1, sends a at t=1; at t=2 n1 adopts term 1 (write 1, the sync due at 5), appends
    // a (write 2), and acknowledges at once: n2 hears matchIndex 1 at t=3. n1 crashes at t=3 and recovers at t=4 with
    // term 0 (both writes lost), stands for term 1 at 4 + 6 = 10 and asks n2 for its vote at 11. n2, still leading term
    // 1, sends TimeoutNow of term 1 at t=11: at t=12 n1, a candidate of term 1, is told to time out. That check is not
    // one of the two that halt, so the run fails, though a lost write led there.
    let plans = || {
        vec![(
            N2,
            vec![
                (1, N1, append(1, 0, 0, entries(&["a"]), 0)),
                (11, N1, RaftBody::TimeoutNow { term: 1 }),
            ],
        )]
    };
    let mut early = three(later(disk_prompt()), plans());
    crash_and_recover(&mut early, 3, 4);
    assert_eq!(
        early.run_until(20),
        Err(Error::State(
            "A CANDIDATE of term 1 was told to time out".into()
        ))
    );
    assert!(early.network.failed());
    assert!(!early.subject.borrow().halted());
    assert_eq!(
        early.received(N2),
        strings(&[
            "t=3 AppendReply[term=1, success=true, matchIndex=1]",
            "t=11 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]"
        ])
    );
    assert_eq!(
        early.observed(restored),
        strings(&["t=4 DiskRestored[kept=0, lost=2, term=0, vote=null, lastIndex=0]"])
    );
    // Persisting first, n1's acknowledgement waits for the sync and dies with the crash, and its RequestVotes wait for
    // the sync of t=13: by t=11 n2 has heard nothing from n1.
    let mut first = three(disk_prompt(), plans());
    crash_and_recover(&mut first, 3, 4);
    first.run_until(11).unwrap();
    assert!(first.received(N2).is_empty());
}

fn image(
    term: i64,
    vote: Option<NodeId>,
    snapshot: Option<Rc<Snapshot>>,
    log: Vec<LogEntry>,
) -> Image {
    Image {
        term,
        vote,
        snapshot,
        log,
    }
}

fn snapshot(index: i64, term: i64, values: &[(&str, &str)], executed: i64) -> Rc<Snapshot> {
    let values = values
        .iter()
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect();
    Rc::new(Snapshot::new(index, term, values, BTreeMap::new(), executed, None, 0).unwrap())
}

#[test]
fn the_disk_replays_its_writes_and_refuses_an_unwritten_change() {
    let (a, b, c) = (e(1, "a"), e(1, "b"), e(2, "c"));
    let mut disk = Disk::new(image(0, None, None, vec![]));
    assert!(disk.write(Write::TermAndVote {
        term: 1,
        vote: Some(N2)
    }));
    assert!(!disk.write(Write::Append(a.clone()))); // only the first write since a sync starts one
    disk.write(Write::Append(b.clone()));
    disk.write(Write::Truncate(2));
    disk.write(Write::TermAndVote {
        term: 2,
        vote: None,
    });
    disk.write(Write::Append(c.clone()));
    assert_eq!(disk.pending(), 6);
    // A change made without a write fails the sync, explicitly.
    let wrong = image(2, None, None, vec![a.clone(), b.clone()]);
    assert_eq!(
        disk.sync(&wrong),
        Err(Error::State(
            "Stable storage would hold term 2, vote null, entries 1..2 but the server holds term 2, vote null, \
             entries 1..2: a durable change was made without a write"
                .into()
        ))
    );
    let right = image(2, None, None, vec![a.clone(), c.clone()]);
    disk.sync(&right).unwrap();
    assert!(!disk.dirty());
    assert_eq!(disk.synced(), &right);
    // A snapshot of a prefix the log holds keeps the entries after it; one the log contradicts drops the log.
    let snapshot_a = snapshot(1, 1, &[("a", "1")], 1);
    disk.write(Write::Install(Rc::clone(&snapshot_a)));
    assert_eq!(
        disk.synced()
            .after(&[Write::Install(Rc::clone(&snapshot_a))])
            .unwrap(),
        image(2, None, Some(snapshot_a), vec![c.clone()])
    );
    let other = snapshot(2, 3, &[], 0);
    assert_eq!(
        disk.synced()
            .after(&[Write::Install(Rc::clone(&other))])
            .unwrap(),
        image(2, None, Some(other), vec![])
    );
    // A crash keeping no unsynced write leaves the synced state; keeping one leaves that write applied.
    assert_eq!(disk.restore(0).unwrap(), &right);
    disk.write(Write::Append(e(2, "d")));
    disk.write(Write::TermAndVote {
        term: 3,
        vote: Some(N3),
    });
    assert_eq!(
        disk.restore(1).unwrap(),
        &image(2, None, None, vec![a, c, e(2, "d")])
    );
    assert!(matches!(disk.restore(1), Err(Error::Argument(_))));
    // A truncation beyond the log, or a snapshot behind the one held, is refused.
    assert!(matches!(
        disk.synced().after(&[Write::Truncate(9)]),
        Err(Error::State(_))
    ));
}

fn note(at: u64, node: NodeId, note: RaftNote) -> TraceEvent<Raft> {
    TraceEvent::Observed(SimTime::at(at), node, note)
}

fn raft_state(
    at: u64,
    node: NodeId,
    term: i64,
    role: Role,
    vote: Option<NodeId>,
    leader: Option<NodeId>,
) -> TraceEvent<Raft> {
    note(at, node, RaftNote::State(state(term, role, vote, leader)))
}

#[test]
fn the_monitor_checks_a_restored_server_from_what_its_disk_kept() {
    // n1 leads term 2 with n2's vote, crashes, and its disk had kept term 1 only. It may vote again in term 2, but a
    // second leader of term 2 is a violation, and so is n1 leading term 2 again.
    let trace = || {
        vec![
            raft_state(1, N2, 2, Role::Follower, Some(N1), None),
            raft_state(2, N1, 2, Role::Leader, Some(N1), Some(N1)),
            TraceEvent::Crashed(SimTime::at(3), N1),
            TraceEvent::Recovered(SimTime::at(5), N1),
            note(5, N1, disk_restored(0, 2, 1, None, 0).unwrap()),
            raft_state(5, N1, 1, Role::Follower, None, None),
            raft_state(6, N1, 2, Role::Follower, Some(N3), None),
        ]
    };
    assert!(violations(&trace(), 3).is_empty());
    let mut split = trace();
    split.push(raft_state(7, N3, 2, Role::Leader, Some(N3), Some(N3)));
    assert_eq!(
        violations(&split, 3),
        strings(&["t=7 n3: second leader in term 2 (first: n1)"])
    );
    let mut again = trace();
    again.truncate(6);
    again.push(raft_state(6, N2, 2, Role::Follower, Some(N1), None));
    again.push(raft_state(7, N1, 2, Role::Leader, Some(N1), Some(N1)));
    assert_eq!(
        violations(&again, 3),
        strings(&["t=7 n1: leads term 2 again after its leadership of that term ended"])
    );
    // Without the restore note, the same term going back is a violation, as before ADR-0038.
    let mut no_disk = trace();
    no_disk.remove(4);
    assert!(violations(&no_disk, 3).contains(&"t=5 n1: term decreased from 2 to 1".to_string()));
    // A torn restore that kept n1's term 2 but not its vote for n2 lets it vote n3 in term 2 without a violation.
    let torn = vec![
        raft_state(1, N1, 2, Role::Follower, Some(N2), None),
        TraceEvent::Crashed(SimTime::at(3), N1),
        TraceEvent::Recovered(SimTime::at(5), N1),
        note(5, N1, disk_restored(1, 1, 2, None, 0).unwrap()),
        raft_state(5, N1, 2, Role::Follower, None, None),
        raft_state(6, N1, 2, Role::Follower, Some(N3), None),
    ];
    assert!(violations(&torn, 3).is_empty());
    // A halt is a violation.
    assert_eq!(
        violations(
            &[note(
                1,
                N2,
                RaftNote::Halted("Two leaders in term 1: n1 and n3".into())
            )],
            3
        ),
        strings(&["t=1 n2: halted: Two leaders in term 1: n1 and n3"])
    );
}

#[test]
fn disk_notes_check_their_fields_and_print_as_in_java() {
    assert_eq!(
        disk_restored(0, 0, 1, None, 0),
        Err(Error::Argument(
            "A restore follows at least one unsynced write: kept=0, lost=0".into()
        ))
    );
    assert_eq!(
        disk_restored(-1, 2, 1, None, 0),
        Err(Error::Argument(
            "A restore follows at least one unsynced write: kept=-1, lost=2".into()
        ))
    );
    assert_eq!(
        disk_restored(1, 0, -1, None, 0),
        Err(Error::Argument(
            "A term and an index are non-negative".into()
        ))
    );
    assert_eq!(
        disk_restored(1, 2, 3, Some(N2), 4).unwrap().to_string(),
        "DiskRestored[kept=1, lost=2, term=3, vote=n2, lastIndex=4]"
    );
    assert_eq!(
        RaftNote::Halted("why".into()).to_string(),
        "Halted[reason=why]"
    );
}

#[test]
fn a_disk_needs_a_delay_for_its_options() {
    let plain = config(20, 40, 8);
    for changed in [
        RaftConfig {
            persist_later: true,
            ..plain
        },
        RaftConfig {
            torn_writes: true,
            ..plain
        },
    ] {
        assert_eq!(
            changed.checked(),
            Err(Error::Argument(
                "Answering before a write is synced, and torn writes, need a disk delay (ADR-0038)"
                    .into()
            ))
        );
    }
    assert_eq!(
        RaftConfig {
            disk_delay: -1,
            ..plain
        }
        .checked(),
        Err(Error::Argument(
            "A disk delay is 0 (every write durable at once) or a number of ticks, not -1".into()
        ))
    );
    let disk = torn(later(with_disk(plain, 4)));
    assert_eq!(disk.disk_delay, 4);
    assert!(RaftConfig {
        disk_delay: 0,
        ..disk
    }
    .checked()
    .is_err());
    assert_eq!(with_disk(plain, 0), plain);
}

/// Five servers and an exactly-once writer (n6) on a full mesh of latency 2, seed `seed` with jitter 1.
fn writer_cluster(config: RaftConfig, seed: i64, commands: &[&str]) -> RaftCluster {
    let servers: Vec<NodeId> = (1..=5).map(NodeId::of).collect();
    let policy = ClientPolicy::of(Mode::ExactlyOnce, 40, 20).unwrap();
    let mut clients = BTreeMap::new();
    clients.insert(
        NodeId::of(6),
        RaftClient::new(&servers, commands, policy).unwrap(),
    );
    RaftCluster::with_clients(
        Topology::full_mesh(6, 2).unwrap(),
        config,
        NetworkConditions::new(seed, 1, 0, 0, 0).unwrap(),
        clients,
    )
    .unwrap()
}

const SIX: [&str; 6] = ["x=1", "x=2", "x=3", "x=4", "x=5", "x=6"];

/// Every server loses power at t=63 and gets it back at t=83; the run ends at 300.
fn power_loss(config: RaftConfig, seed: i64) -> RaftCluster {
    let mut cluster = writer_cluster(config, seed, &SIX);
    for server in cluster.members() {
        cluster
            .network_mut()
            .schedule_crash(SimTime::at(63), server)
            .unwrap();
        cluster
            .network_mut()
            .schedule_recover(SimTime::at(83), server)
            .unwrap();
    }
    cluster
        .network_mut()
        .run_until(SimTime::at(300), 100_000)
        .unwrap();
    cluster
}

/// Runs `cluster` to `horizon` tick by tick, crashing a server observed as a candidate, or as a leader new at that tick,
/// at the next tick and recovering it 3 ticks later, `cuts` times at most. With `shrink`, from t=60 the leader is asked
/// every 10 ticks to remove the highest other member of its membership until it is alone in it; then it crashes and
/// recovers 5 ticks later, so that it stands again alone, and only then are crashes aimed. Returns how many of the
/// crashes hit a candidate alone in its membership with unsynced writes.
fn aim_at_elections(cluster: &mut RaftCluster, horizon: u64, cuts: i32, shrink: bool) -> i32 {
    let mut leading: BTreeMap<NodeId, i64> = BTreeMap::new();
    let mut aim_from = if shrink { u64::MAX } else { 0 };
    let mut left = cuts;
    let mut lone = 0;
    for tick in 1..=horizon {
        cluster
            .network_mut()
            .run_until(SimTime::at(tick), 100_000)
            .unwrap();
        let leader = cluster.current_leader();
        if shrink && aim_from == u64::MAX && tick >= 60 && tick % 10 == 0 {
            if let Some(leader) = leader {
                let mut others = cluster.node(leader).unwrap().membership().members();
                others.remove(&leader);
                let network = cluster.network_mut();
                match others.last() {
                    None => {
                        network
                            .schedule_crash(SimTime::at(tick + 1), leader)
                            .unwrap();
                        network
                            .schedule_recover(SimTime::at(tick + 6), leader)
                            .unwrap();
                        aim_from = tick + 6;
                    }
                    Some(&highest) => network
                        .schedule_input(
                            SimTime::at(tick + 1),
                            leader,
                            RaftBody::Change(MembershipChange::RemoveServer(highest)),
                        )
                        .unwrap(),
                }
            }
        }
        for server in cluster.members() {
            let (role, term, alone, unsynced) = {
                let node = cluster.node(server).unwrap();
                let state = node.state();
                (
                    state.role,
                    state.term,
                    node.membership().size() == 1,
                    node.unsynced_writes(),
                )
            };
            let new_leader = role == Role::Leader && leading.get(&server) != Some(&term);
            if role == Role::Leader {
                leading.insert(server, term);
            } else {
                leading.remove(&server);
            }
            if tick < aim_from
                || left == 0
                || cluster.network().is_crashed(server)
                || !(role == Role::Candidate || new_leader)
            {
                continue;
            }
            let network = cluster.network_mut();
            network
                .schedule_crash(SimTime::at(tick + 1), server)
                .unwrap();
            network
                .schedule_recover(SimTime::at(tick + 4), server)
                .unwrap();
            leading.remove(&server);
            left -= 1;
            if role == Role::Candidate && alone && unsynced > 0 {
                lone += 1;
            }
        }
    }
    lone
}

#[test]
fn persisting_first_keeps_every_invariant_when_the_power_fails() {
    // Five servers and a writer on full meshes of latency 2, all servers crashing at once at t=63 and recovering at
    // t=83, disk 4: persisting first, no seed of 1-10 gives a violation, lost or torn; answering early some do.
    let mut unsafe_runs = 0;
    for seed in 1..=10 {
        for tears in [false, true] {
            let base = with_disk(config(20, 40, 8), 4);
            let base = if tears { torn(base) } else { base };
            assert!(power_loss(base, seed).violations().unwrap().is_empty());
            if !power_loss(later(base), seed)
                .violations()
                .unwrap()
                .is_empty()
            {
                unsafe_runs += 1;
            }
        }
    }
    assert!(unsafe_runs > 0);
    // A server alone in its membership: a one-server cluster, and three servers removed down to one member, with crashes
    // aimed at every election. Persisting first, no seed of 1-10 gives a violation, lost or torn, and some of the crashes
    // hit a lone candidate whose vote was not synced yet, in both clusters.
    let (mut lone_single, mut lone_shrunk) = (0, 0);
    for seed in 1..=10 {
        for tears in [false, true] {
            let base = with_disk(config(20, 40, 8), 4);
            let base = if tears { torn(base) } else { base };
            let conditions = NetworkConditions::new(seed, 1, 0, 0, 0).unwrap();
            let mut single =
                RaftCluster::new(Topology::full_mesh(1, 2).unwrap(), base, conditions).unwrap();
            lone_single += aim_at_elections(&mut single, 300, 4, false);
            assert!(single.violations().unwrap().is_empty());
            let policy = ClientPolicy::of(Mode::ExactlyOnce, 40, 20).unwrap();
            let mut clients = BTreeMap::new();
            clients.insert(N4, RaftClient::new(&THREE, &SIX, policy).unwrap());
            let mut shrinking = RaftCluster::with_clients(
                Topology::full_mesh(4, 2).unwrap(),
                base,
                conditions,
                clients,
            )
            .unwrap();
            lone_shrunk += aim_at_elections(&mut shrinking, 400, 4, true);
            assert!(shrinking.violations().unwrap().is_empty());
        }
    }
    assert!(lone_single > 0 && lone_shrunk > 0);
}

#[test]
fn held_messages_leave_in_the_order_they_were_sent() {
    // n2's first AppendEntries reaches n1 at t=2 (three writes, the sync due at 5); its second, with entry c after b, at
    // t=3, while the disk is dirty: one more write, no new sync, a second held reply. Both leave at t=5, in order.
    let mut c = three(
        disk_patient(),
        vec![(
            N2,
            vec![
                (1, N1, append(1, 0, 0, entries(&["a", "b"]), 0)),
                (2, N1, append(1, 2, 1, entries(&["c"]), 0)),
            ],
        )],
    );
    c.run_until(4).unwrap();
    assert_eq!(c.subject.borrow().unsynced_writes(), 4);
    assert_eq!(c.subject.borrow().held_messages(), 2);
    c.run_until(8).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&[
            "t=6 AppendReply[term=1, success=true, matchIndex=2]",
            "t=6 AppendReply[term=1, success=true, matchIndex=3]"
        ])
    );
    let syncs = c
        .network
        .trace()
        .iter()
        .filter(|event| matches!(event, TraceEvent::TimerFired(_, node, timer) if *node == N1 && timer == SYNC_TIMER))
        .count();
    assert_eq!(syncs, 1);
}

#[test]
fn truncations_and_snapshots_are_writes_too() {
    // n1 starts with 1:a, 1:b (durable). n2, leading term 2, sends 2:c after a at t=1: n1 adopts term 2, truncates b,
    // appends c, and, with commit 2 and a threshold of 2, applies a and c and compacts them into a snapshot at 2: four
    // writes, synced at t=5 against what n1 holds (a change without a write would fail there).
    let compacting = with_threshold(disk_patient(), 2);
    let plans = || vec![(N2, vec![(1, N1, append(2, 1, 1, vec![e(2, "c")], 2))])];
    let mut c = cluster_of(3, &THREE, compacting, entries(&["a", "b"]), plans());
    c.run_until(3).unwrap();
    assert_eq!(c.subject.borrow().unsynced_writes(), 4);
    assert_eq!(c.subject.borrow().stored_log(), entries(&["a", "b"]));
    c.run_until(6).unwrap();
    assert!(!c.network.failed());
    assert_eq!(c.subject.borrow().stored_snapshot_index(), 2);
    assert!(c.subject.borrow().stored_log().is_empty());
    assert_eq!(
        c.received(N2),
        strings(&["t=6 AppendReply[term=2, success=true, matchIndex=2]"])
    );
    // A crash before the sync restores a and b in term 0, without the snapshot.
    let mut crashed = cluster_of(3, &THREE, compacting, entries(&["a", "b"]), plans());
    crash_and_recover(&mut crashed, 4, 6);
    crashed.run_until(7).unwrap();
    assert_eq!(
        crashed.observed(restored),
        strings(&["t=6 DiskRestored[kept=0, lost=4, term=0, vote=null, lastIndex=2]"])
    );
    assert_eq!(crashed.log(), entries(&["a", "b"]));
    assert_eq!(crashed.subject.borrow().snapshot_index(), 0);
}

#[test]
fn a_lost_configuration_entry_is_forgotten_on_recovery() {
    // n2, leading term 1, sends a configuration entry {n1, n2} at t=1: n1 adopts it at t=2, crashes at t=4 before its
    // sync, and recovers at t=6 without it: back to its bootstrap {n1, n2, n3}, observed again.
    let pair = Membership::of([N1, N2]);
    let removal = LogEntry::configuration(1, pair.clone()).unwrap();
    let mut c = three(
        disk_patient(),
        vec![(N2, vec![(1, N1, append(1, 0, 0, vec![removal], 0))])],
    );
    crash_and_recover(&mut c, 4, 6);
    c.run_until(3).unwrap();
    assert_eq!(c.subject.borrow().membership(), &pair);
    c.run_until(7).unwrap();
    assert_eq!(c.subject.borrow().membership(), &Membership::of(THREE));
    assert_eq!(
        c.observed(|note| matches!(note, RaftNote::MembershipAdopted { .. })),
        vec![
            format!("t=2 MembershipAdopted[index=1, membership={pair}]"),
            format!(
                "t=6 MembershipAdopted[index=0, membership={}]",
                Membership::of(THREE)
            ),
        ]
    );
}

/// Five servers and a writer (n6) of four commands, seed 1 without jitter; every server crashes at `at` and stays
/// down.
fn powered_off(config: RaftConfig, at: u64) -> RaftCluster {
    let servers: Vec<NodeId> = (1..=5).map(NodeId::of).collect();
    let policy = ClientPolicy::of(Mode::ExactlyOnce, 40, 20).unwrap();
    let mut clients = BTreeMap::new();
    clients.insert(
        NodeId::of(6),
        RaftClient::new(&servers, &SIX[..4], policy).unwrap(),
    );
    let mut cluster = RaftCluster::with_clients(
        Topology::full_mesh(6, 2).unwrap(),
        config,
        NetworkConditions::new(1, 0, 0, 0, 0).unwrap(),
        clients,
    )
    .unwrap();
    for server in cluster.members() {
        cluster
            .network_mut()
            .schedule_crash(SimTime::at(at), server)
            .unwrap();
    }
    cluster
        .network_mut()
        .run_until(SimTime::at(at + 7), 100_000)
        .unwrap();
    cluster
}

#[test]
fn a_crashed_servers_log_is_what_its_disk_holds() {
    // The power fails at t=63 and stays off: the cluster reports each crashed server's log as its disk holds it, and in
    // some server the log in memory had an entry more.
    let early = later(with_disk(config(20, 40, 8), 4));
    let cluster = powered_off(early, 63);
    let mut differs = false;
    for server in cluster.members() {
        let node = cluster.node(server).unwrap();
        assert_eq!(node.stored_log(), cluster.logs()[&server]);
        differs |= node.stored_log() != node.log();
    }
    assert!(differs);
    // So with its snapshot index: compacting after every applied entry, with the power cut at t=65, some server crashes
    // holding a compaction its disk has not synced, and the cluster reports the snapshot index its disk holds.
    let compacting = powered_off(with_threshold(early, 1), 65);
    let mut unsynced = false;
    for server in compacting.members() {
        let node = compacting.node(server).unwrap();
        assert_eq!(
            node.stored_snapshot_index(),
            compacting.snapshot_indexes()[&server]
        );
        assert_eq!(node.stored_log(), compacting.logs()[&server]);
        unsynced |= node.stored_snapshot_index() != node.snapshot_index();
    }
    assert!(unsynced);
}

#[test]
fn a_halted_server_stays_halted_through_a_recovery() {
    // As in a_server_answering_early_halts_where_others_fail; then n1 crashes at t=12 and recovers at t=14: it stays
    // halted and notes nothing.
    let mut c = three(
        later(disk_prompt()),
        vec![
            (N2, vec![(7, N1, vote_reply(1, true))]),
            (N3, vec![(9, N1, append(1, 0, 0, vec![], 0))]),
        ],
    );
    crash_and_recover(&mut c, 12, 14);
    c.run_until(30).unwrap();
    assert!(c.subject.borrow().halted());
    assert!(!c.network.trace().iter().any(
        |event| matches!(event, TraceEvent::Observed(time, node, _) if time.ticks() >= 14 && *node == N1)
    ));
}

#[test]
fn a_leaders_input_waits_for_its_sync_too() {
    // Persisting first, an input is answered through the gate like a message. n1 stands for term 1 at t=6 (its term and
    // vote a write, the sync due at 9, its RequestVotes held until then); n2's grant, sent at 10, makes it leader at 11
    // (its no-op a write, the sync due at 14, its heartbeats held). A client command handed to it as an input at t=12
    // joins that batch: its AppendEntries wait too, so n2 has none at t=13 (two unsynced writes); the sync at 14 releases
    // the heartbeat held at 11 and then the input's AppendEntries, which reach n2 at 15 in that order.
    let mut c = three(
        disk_prompt(),
        vec![(N2, vec![(10, N1, vote_reply(1, true))])],
    );
    c.network
        .schedule_input(SimTime::at(12), N1, command("x=1"))
        .unwrap();
    c.run_until(13).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&["t=10 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]"])
    );
    assert_eq!(c.subject.borrow().unsynced_writes(), 2);
    c.run_until(15).unwrap();
    assert_eq!(
        c.received(N2),
        strings(&[
            "t=10 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]",
            "t=15 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[LogEntry[term=1, command=noop]], \
             leaderCommit=0]",
            "t=15 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[LogEntry[term=1, command=noop], \
             LogEntry[term=1, command=x=1]], leaderCommit=0]"
        ])
    );
    let stored: Vec<(i64, String)> = c
        .subject
        .borrow()
        .stored_log()
        .iter()
        .map(|entry| (entry.term(), entry.command().to_string()))
        .collect();
    assert_eq!(stored, vec![(1, NOOP.to_string()), (1, "x=1".to_string())]);
}

#[test]
fn a_repeated_grant_writes_nothing() {
    // n3 asks for n1's vote in term 1 at t=1 and again at t=7. The first grant (two writes at t=2) leaves with the sync
    // at t=5 (at n3 at 6); the second changes nothing, writes nothing, and leaves at once at t=8 (at n3 at 9).
    let mut c = three(
        disk_patient(),
        vec![(
            N3,
            vec![
                (1, N1, request_vote(1, 0, 0)),
                (7, N1, request_vote(1, 0, 0)),
            ],
        )],
    );
    c.run_until(10).unwrap();
    assert_eq!(
        c.received(N3),
        strings(&[
            "t=6 VoteReply[term=1, granted=true]",
            "t=9 VoteReply[term=1, granted=true]"
        ])
    );
}
