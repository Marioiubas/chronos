//! Joint consensus and catching up ahead (ADR-0032, R17), from Java's `JointConsensusTest`: one real RaftNode (n1)
//! making or following joint changes and catching servers up ahead, against scripted peers. The fault sweep over
//! every configuration is in `app/membership_tests.rs`, over the demo's six variants.

use super::*;

const N5: NodeId = NodeId::of(5);
const FIVE: [NodeId; 5] = [N1, N2, N3, N4, N5];

fn old() -> Membership {
    Membership::of([N1, N2, N3])
}

fn new() -> Membership {
    Membership::of([N1, N4, N5])
}

fn joint() -> Membership {
    old().joint_with(&new()).unwrap()
}

fn joint_change(target: Membership) -> RaftBody {
    RaftBody::Change(MembershipChange::joint(target).unwrap())
}

fn catch_up(server: NodeId) -> RaftBody {
    RaftBody::CatchUp { server }
}

fn ack_in(at: i64, term: i64, match_index: i64) -> Planned {
    (at, N1, append_reply(term, true, match_index))
}

fn appended(note: &RaftNote) -> bool {
    matches!(note, RaftNote::Appended { .. })
}

fn catch_up_started_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::CatchUpStarted { .. })
}

fn catch_up_rejected_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::CatchUpRejected { .. })
}

/// n1 leads term 1 of n1 to n3 (of five servers) from t=7 (n2's vote at t=6), and n2's acknowledgement at t=8
/// commits its no-op at t=9.
fn leading(extra: Vec<(NodeId, Vec<Planned>)>) -> Cluster {
    let mut n2 = vec![(6, N1, vote_reply(1, true)), ack(8, 1)];
    let mut plans = Vec::new();
    for (node, plan) in extra {
        if node == N2 {
            n2.extend(plan);
        } else {
            plans.push((node, plan));
        }
    }
    plans.push((N2, n2));
    cluster_with(5, server(prompt(), &FIVE, old()), plans)
}

/// n2, leading term 1, hands n1 C_old,new at t=2 and falls silent. n1 stands for term 2 at t=8; n2's, n3's, and
/// n4's votes arrive at t=9, 10, and 11. n2 and n4 acknowledge n1's no-op (index 3) at t=13 and t=14, and n4 its
/// C_new (index 4) at t=16.
fn heir_of_a_later_term() -> Cluster {
    cluster_with(
        5,
        server(prompt(), &FIVE, old()),
        vec![
            (
                N2,
                vec![
                    (
                        1,
                        N1,
                        append(1, 0, 0, vec![noop_1(), configuration(1, joint())], 0),
                    ),
                    (8, N1, vote_reply(2, true)),
                    ack_in(12, 2, 3),
                ],
            ),
            (N3, vec![(9, N1, vote_reply(2, true))]),
            (
                N4,
                vec![
                    (10, N1, vote_reply(2, true)),
                    ack_in(13, 2, 3),
                    ack_in(15, 2, 4),
                ],
            ),
        ],
    )
}

fn sent_after(c: &Cluster, peer: NodeId, kind: &str, after: u64) -> bool {
    c.received_of_kind(peer, kind)
        .iter()
        .any(|line| tick(line) > after)
}

#[test]
fn joint_majorities_need_both_halves() {
    let joint = joint();
    assert_eq!(joint.to_string(), "n1,n2,n3->n1,n4,n5");
    assert_eq!(joint.members(), Membership::of(FIVE).members());
    assert!(joint.is_joint() && joint.contains(N2) && joint.contains(N5));
    assert!(!joint.is_majority(&[N1, N2, N3]));
    assert!(!joint.is_majority(&[N1, N4, N5]));
    assert!(joint.is_majority(&[N2, N3, N4, N5]));
    assert!(joint.is_majority(&[N1, N2, N4]));
    assert_eq!(joint.leaving().unwrap(), new());
    assert!(old().may_change_to(&joint) && joint.may_change_to(&new()));
    assert!(
        !(old().may_change_to(&new())
            || joint.may_change_to(&old())
            || joint.may_change_to(&joint))
    );
    assert!(matches!(joint.with(N4), Err(Error::State(_))));
    assert!(matches!(old().leaving(), Err(Error::State(_))));
    assert!(matches!(
        MembershipChange::joint(joint.clone()),
        Err(Error::Argument(_))
    ));
    assert!(matches!(
        MembershipChange::joint(Membership::EMPTY),
        Err(Error::Argument(_))
    ));
    assert!(matches!(
        Membership::joint(old().incoming().clone(), old().incoming().clone()),
        Err(Error::Argument(_))
    ));
    assert!(matches!(
        Membership::joint(BTreeSet::new(), old().incoming().clone()),
        Err(Error::Argument(_))
    ));
    assert!(MembershipChange::joint(new()).unwrap().changes(&old()));
    assert!(!MembershipChange::joint(old()).unwrap().changes(&old()));
    assert_eq!(
        MembershipChange::joint(new()).unwrap().to_string(),
        "JointChange[target=n1,n4,n5]"
    );
    assert_eq!(
        MembershipChange::joint(new()).unwrap().named(),
        vec![N1, N4, N5]
    );
    assert_eq!(
        RaftNote::CatchUpStarted {
            term: 2,
            server: N4
        }
        .to_string(),
        "CatchUpStarted[term=2, server=n4]"
    );
    assert_eq!(
        RaftNote::CatchUpRejected {
            server: N4,
            reason: CatchUpRefusal::NotLeader
        }
        .to_string(),
        "CatchUpRejected[server=n4, reason=NOT_LEADER]"
    );
    assert_eq!(catch_up(N4).to_string(), "CatchUp[server=n4]");
}

#[test]
fn a_joint_change_catches_up_then_commits_both_configurations() {
    // At t=10 n1 catches n4 and n5 up from index 1; n4 holds the target (1) at t=12 and n5 at t=13, so round 1
    // ends at t=13 and C_old,new is appended at index 2. n4's acknowledgement (t=15) is a majority of C_new with n1
    // but not of C_old; n2's (t=16) completes both, and C_new follows at once, to n4 and n5 only. n4's
    // acknowledgement at t=18 commits it.
    let mut c = leading(vec![
        (N2, vec![ack(15, 2)]),
        (N4, vec![ack(11, 1), ack(14, 2), ack(17, 3)]),
        (N5, vec![ack(12, 1)]),
    ]);
    c.input(10, joint_change(new()));
    c.run(15);
    assert_eq!(
        c.observed(appended),
        strings(&[
            "t=7 EntryAppended[index=1, term=1, command=noop]",
            "t=13 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3->n1,n4,n5]"
        ])
    );
    assert_eq!(c.commit(), 1);
    c.run(16);
    assert_eq!(c.commit(), 2);
    assert_eq!(
        c.observed(adopted_notes),
        strings(&[
            "t=13 MembershipAdopted[index=2, membership=n1,n2,n3->n1,n4,n5]",
            "t=16 MembershipAdopted[index=3, membership=n1,n4,n5]"
        ])
    );
    c.run(40);
    assert_eq!(
        c.observed(change_committed_notes),
        strings(&[
            "t=18 MembershipChangeCommitted[term=1, change=JointChange[target=n1,n4,n5], index=3]"
        ])
    );
    assert_eq!(c.fired(CATCHUP_TIMER), Vec::<u64>::new());
    // n2 and n3 get nothing sent after C_new is appended.
    assert!(!sent_after(&c, N2, "AppendEntries", 16));
    assert_eq!(c.membership(), new());
}

#[test]
fn a_joint_change_waits_on_its_slowest_learner() {
    // n4 holds the round's target (index 1) at t=15 and n5 never does: the round's timer runs from t=10 on n5's
    // progress, not n4's, so the change is given up at t=16.
    let mut c = leading(vec![(N4, vec![ack(14, 1)])]);
    c.input(10, joint_change(new()));
    c.run(30);
    assert_eq!(
        c.observed(change_aborted_notes),
        strings(&["t=16 MembershipChangeAborted[term=1, change=JointChange[target=n1,n4,n5], reason=TIMEOUT]"])
    );
    assert_eq!(c.fired(CATCHUP_TIMER), vec![16]);
}

#[test]
fn a_joint_change_adding_no_server_is_ready_at_once() {
    // A joint change to n1, n2 adds no server: C_old,new is appended on the request's tick, with no catch-up.
    let mut c = leading(Vec::new());
    c.input(10, joint_change(Membership::of([N1, N2])));
    c.run(30);
    assert_eq!(
        c.observed(appended).last().unwrap(),
        "t=10 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3->n1,n2]"
    );
    assert_eq!(c.fired(CATCHUP_TIMER), Vec::<u64>::new());
}

#[test]
fn a_joint_candidate_needs_both_majorities_and_completes_the_change() {
    // n1 asks all four others. n2's and n3's votes (t=9, t=10) are a majority of C_old only; n4's (t=11) completes
    // C_new's.
    let mut c = heir_of_a_later_term();
    // At t=12 n1 leads term 2 with C_old,new of term 1 uncommitted: a removal and a transfer are refused for the
    // joint configuration alone.
    c.input(12, remove(N5));
    c.input(12, transfer(N4));
    c.run(10);
    assert_eq!(c.state(), state(2, Role::Candidate, Some(N1), None));
    for peer in [N2, N3, N4, N5] {
        assert_eq!(
            c.received_of_kind(peer, "RequestVote"),
            strings(&["t=9 RequestVote[term=2, lastLogIndex=2, lastLogTerm=1]"])
        );
    }
    c.run(11);
    assert_eq!(c.state(), state(2, Role::Leader, Some(N1), Some(N1)));
    c.run(12);
    assert_eq!(
        c.observed(change_rejected_notes),
        strings(&["t=12 MembershipChangeRejected[change=RemoveServer[server=n5], reason=BUSY]"])
    );
    assert_eq!(
        c.observed(transfer_rejected_notes),
        strings(&["t=12 TransferRejected[target=n4, reason=BUSY]"])
    );
    // Its no-op (index 3) commits with n2 and n4 at t=14, and C_old,new under it: n1 appends C_new for the change
    // it inherited, though no change of its own ends.
    c.run(14);
    assert_eq!(
        c.observed(appended),
        strings(&[
            "t=11 EntryAppended[index=3, term=2, command=noop]",
            "t=14 EntryAppended[index=4, term=2, command=config, membership=n1,n4,n5]"
        ])
    );
    c.run(30);
    assert_eq!(c.commit(), 4);
    assert_eq!(c.observed(change_started_notes), Vec::<String>::new());
    assert_eq!(c.observed(change_committed_notes), Vec::<String>::new());
    assert_eq!(c.observed(started_notes), Vec::<String>::new());
    assert_eq!(c.membership(), new());
}

#[test]
fn a_joint_candidate_with_only_the_new_majority_loses() {
    // Only n4 votes (t=10): with its own vote n1 holds a majority of C_new and not of C_old, so it is still a
    // candidate of term 2 when its timer fires again at t=14.
    let mut c = cluster_with(
        5,
        server(prompt(), &FIVE, old()),
        vec![
            (
                N2,
                vec![(
                    1,
                    N1,
                    append(1, 0, 0, vec![noop_1(), configuration(1, joint())], 0),
                )],
            ),
            (N4, vec![(9, N1, vote_reply(2, true))]),
        ],
    );
    c.run(13);
    assert_eq!(c.state(), state(2, Role::Candidate, Some(N1), None));
    assert_eq!(c.fired(ELECTION_TIMER), vec![8]);
}

#[test]
fn a_leader_outside_the_new_membership_steps_down_once_it_commits() {
    // A joint change to n2, n4, n5 without n1. C_old,new at index 2 commits at t=14 (n2 and n4); C_new (index 3)
    // then needs two of n2, n4, n5, n1 not counting: n4's acknowledgement (t=16) is not enough, n5's (t=17) is,
    // and n1 steps down for good.
    let without = Membership::of([N2, N4, N5]);
    let mut c = leading(vec![
        (N2, vec![ack(13, 2)]),
        (N4, vec![ack(11, 1), ack(13, 2), ack(15, 3)]),
        (N5, vec![ack(11, 1), ack(16, 3)]),
    ]);
    c.input(10, joint_change(without));
    c.run(16);
    assert_eq!(
        c.observed(adopted_notes),
        strings(&[
            "t=12 MembershipAdopted[index=2, membership=n1,n2,n3->n2,n4,n5]",
            "t=14 MembershipAdopted[index=3, membership=n2,n4,n5]"
        ])
    );
    assert_eq!(c.state().role, Role::Leader);
    assert_eq!(c.commit(), 2);
    c.run(17);
    assert_eq!(c.commit(), 3);
    assert_eq!(c.state(), state(1, Role::Follower, Some(N1), None));
    c.run(60);
    assert_eq!(c.fired(ELECTION_TIMER), vec![6]);
}

#[test]
fn nothing_else_starts_during_the_joint_phase() {
    // C_old,new is appended at t=12 and never commits (n2 and n3 stay silent): every change, a transfer, and a
    // second joint change are refused BUSY meanwhile.
    let mut c = leading(vec![
        (N4, vec![ack(11, 1), ack(13, 2)]),
        (N5, vec![ack(11, 1)]),
    ]);
    c.input(9, joint_change(old()));
    c.input(10, joint_change(new()));
    c.input(20, add(N4));
    c.input(20, joint_change(old()));
    c.input(20, transfer(N2));
    c.run(25);
    assert_eq!(
        c.observed(change_rejected_notes),
        strings(&[
            "t=9 MembershipChangeRejected[change=JointChange[target=n1,n2,n3], reason=NO_CHANGE]",
            "t=20 MembershipChangeRejected[change=AddServer[server=n4], reason=BUSY]",
            "t=20 MembershipChangeRejected[change=JointChange[target=n1,n2,n3], reason=BUSY]"
        ])
    );
    assert_eq!(
        c.observed(transfer_rejected_notes),
        strings(&["t=20 TransferRejected[target=n2, reason=BUSY]"])
    );
    // An inherited joint configuration keeps a leader just as busy, with no change of its own in progress: n1
    // starts from a log holding C_old,new and leads term 1 from t=7 with n2's and n4's votes.
    let log = vec![noop_1(), configuration(1, joint())];
    let mut heir = cluster_with(
        5,
        RaftNode::new(prompt(), &servers(&FIVE), old(), log).unwrap(),
        vec![
            (N2, vec![(6, N1, vote_reply(1, true))]),
            (N4, vec![(6, N1, vote_reply(1, true))]),
        ],
    );
    heir.input(9, remove(N3));
    heir.input(9, transfer(N4));
    heir.run(10);
    assert_eq!(heir.state().role, Role::Leader);
    assert_eq!(
        heir.observed(change_rejected_notes),
        strings(&["t=9 MembershipChangeRejected[change=RemoveServer[server=n3], reason=BUSY]"])
    );
    assert_eq!(
        heir.observed(transfer_rejected_notes),
        strings(&["t=9 TransferRejected[target=n4, reason=BUSY]"])
    );
}

#[test]
fn an_heir_refuses_changes_until_its_own_c_new_commits() {
    // n1 inherits C_old,new and appends C_new (index 4, term 2) at t=14, committed at t=16. A removal at t=15 is
    // refused; at t=17 it starts and, ready at once, appends its entry.
    let mut c = heir_of_a_later_term();
    c.input(15, remove(N5));
    c.input(17, remove(N5));
    c.run(20);
    assert_eq!(
        c.observed(change_rejected_notes),
        strings(&["t=15 MembershipChangeRejected[change=RemoveServer[server=n5], reason=BUSY]"])
    );
    assert_eq!(
        c.observed(change_started_notes),
        strings(&["t=17 MembershipChangeStarted[term=2, change=RemoveServer[server=n5]]"])
    );
    assert_eq!(
        c.observed(appended).last().unwrap(),
        "t=17 EntryAppended[index=5, term=2, command=config, membership=n1,n4]"
    );
    // A transfer waits for the same commit: refused at t=15, it starts at t=17, to n4, which holds C_new.
    let mut transferring = heir_of_a_later_term();
    transferring.input(15, transfer(N4));
    transferring.input(17, transfer(N4));
    transferring.run(18);
    assert_eq!(
        transferring.observed(transfer_rejected_notes),
        strings(&["t=15 TransferRejected[target=n4, reason=BUSY]"])
    );
    assert_eq!(
        transferring.observed(started_notes),
        strings(&["t=17 TransferStarted[term=2, target=n4]"])
    );
}

#[test]
fn an_inherited_uncommitted_entry_still_makes_a_change_wait() {
    // n2, leading term 1, hands n1 an uncommitted entry adding n4 (index 2) at t=2. n1 leads term 2 from t=9. A
    // removal at t=10 is not refused: the entry is not n1's own, so the change waits until n1's no-op commits at
    // t=12, and then appends its entry (index 4).
    let mut c = cluster_with(
        5,
        server(prompt(), &FIVE, old()),
        vec![
            (
                N2,
                vec![
                    (
                        1,
                        N1,
                        append(1, 0, 0, vec![noop_1(), configuration(1, all_four())], 1),
                    ),
                    (8, N1, vote_reply(2, true)),
                    ack_in(10, 2, 3),
                ],
            ),
            (N3, vec![(8, N1, vote_reply(2, true)), ack_in(11, 2, 3)]),
        ],
    );
    c.input(10, remove(N4));
    c.run(13);
    assert_eq!(c.observed(change_rejected_notes), Vec::<String>::new());
    assert_eq!(
        c.observed(change_started_notes),
        strings(&["t=10 MembershipChangeStarted[term=2, change=RemoveServer[server=n4]]"])
    );
    assert_eq!(
        c.observed(appended).last().unwrap(),
        "t=12 EntryAppended[index=4, term=2, command=config, membership=n1,n2,n3]"
    );
}

#[test]
fn a_server_caught_up_ahead_is_ready_at_once() {
    // n4 is caught up ahead from t=10: it holds index 1 at t=12, with no catch-up timer. Asked to add it at t=20,
    // n1 finds round 1's target held already and appends the configuration entry at once.
    let mut c = leading(vec![
        (N2, vec![ack(20, 2), ack(24, 3)]),
        (N4, vec![ack(11, 1), ack(21, 2)]),
    ]);
    c.input(10, catch_up(N4));
    c.input(20, add(N4));
    c.run(22);
    assert_eq!(
        c.observed(catch_up_started_notes),
        strings(&["t=10 CatchUpStarted[term=1, server=n4]"])
    );
    // The first entries go on the request's tick (received at t=11), not with the next heartbeat.
    assert_eq!(
        c.received_of_kind(N4, "AppendEntries")[0],
        format!(
            "t=11 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[{}], leaderCommit=1]",
            noop_1()
        )
    );
    assert!(c.observed(appended).contains(
        &"t=20 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3,n4]".to_string()
    ));
    assert_eq!(
        c.observed(change_committed_notes),
        strings(&["t=22 MembershipChangeCommitted[term=1, change=AddServer[server=n4], index=2]"])
    );
    assert_eq!(c.fired(CATCHUP_TIMER), Vec::<u64>::new());
    // Removed again (t=23, committed with n2 at t=25), n4 is no longer caught up ahead: added at t=27, it starts
    // from index 1 (received at t=28).
    c.input(23, remove(N4));
    c.input(27, add(N4));
    c.run(29);
    assert!(c.observed(change_committed_notes).contains(
        &"t=25 MembershipChangeCommitted[term=1, change=RemoveServer[server=n4], index=3]"
            .to_string()
    ));
    assert!(c
        .received_of_kind(N4, "AppendEntries")
        .iter()
        .any(|line| line.starts_with("t=28 ") && line.contains("prevLogIndex=0")));
}

#[test]
fn a_recovered_leader_forgets_its_learners() {
    // n1 catches n4 up from t=10, crashes at t=12 and recovers at t=13; n2's term-2 vote makes it leader at t=20.
    // Asked at t=22 to add n4, it starts from index 1 (received at t=23) and, n4 silent, aborts at t=28.
    let mut c = leading(vec![(N2, vec![(19, N1, vote_reply(2, true))])]);
    c.input(10, catch_up(N4));
    c.network.schedule_crash(SimTime::at(12), N1).unwrap();
    c.network.schedule_recover(SimTime::at(13), N1).unwrap();
    c.input(22, add(N4));
    c.run(30);
    assert_eq!(c.state(), state(2, Role::Leader, Some(N1), Some(N1)));
    assert!(c
        .received_of_kind(N4, "AppendEntries")
        .iter()
        .any(|line| line.starts_with("t=23 ") && line.contains("prevLogIndex=0")));
    assert_eq!(
        c.observed(change_aborted_notes),
        strings(&[
            "t=28 MembershipChangeAborted[term=2, change=AddServer[server=n4], reason=TIMEOUT]"
        ])
    );
}

#[test]
fn a_catch_up_ahead_has_no_deadline_and_ends_with_the_leadership() {
    // A silent n4 caught up ahead keeps getting heartbeats; an addition of it times out (t=26) but leaves it a
    // learner. Refusals: a server already caught up, a member, n1 itself, and a non-leader.
    let mut c = leading(vec![
        (N2, vec![(47, N1, vote_reply(3, true))]),
        (N3, vec![(40, N1, append(2, 0, 0, Vec::new(), 0))]),
    ]);
    c.input(10, catch_up(N4));
    c.input(11, catch_up(N4));
    c.input(11, catch_up(N2));
    c.input(11, catch_up(N1));
    c.input(20, add(N4));
    c.run(40);
    assert_eq!(
        c.observed(catch_up_rejected_notes),
        strings(&[
            "t=11 CatchUpRejected[server=n4, reason=NO_CHANGE]",
            "t=11 CatchUpRejected[server=n2, reason=NO_CHANGE]",
            "t=11 CatchUpRejected[server=n1, reason=NO_CHANGE]"
        ])
    );
    assert_eq!(
        c.observed(change_aborted_notes),
        strings(&[
            "t=26 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=TIMEOUT]"
        ])
    );
    let to_n4 = c.append_ticks(N4);
    assert!(to_n4.contains(&32) && to_n4.contains(&36) && to_n4.contains(&40));
    // n3 leads term 2 from t=41: n1 follows and sends n4 nothing more; it refuses to catch anyone up.
    c.input(45, catch_up(N5));
    c.run(47);
    assert!(!sent_after(&c, N4, "AppendEntries", 41));
    assert_eq!(
        c.observed(catch_up_rejected_notes).last().unwrap(),
        "t=45 CatchUpRejected[server=n5, reason=NOT_LEADER]"
    );
    // Leading again from t=48 (term 3), n1 has forgotten n4: asked to add it, it starts from index 1 and gives up
    // at t=56.
    c.input(50, add(N4));
    c.run(60);
    assert_eq!(c.state(), state(3, Role::Leader, Some(N1), Some(N1)));
    assert_eq!(
        c.observed(change_aborted_notes).last().unwrap(),
        "t=56 MembershipChangeAborted[term=3, change=AddServer[server=n4], reason=TIMEOUT]"
    );
    let at_51 = c
        .received_of_kind(N4, "AppendEntries")
        .into_iter()
        .find(|line| line.starts_with("t=51"))
        .unwrap();
    assert_eq!(
        at_51,
        format!(
            "t=51 AppendEntries[term=3, prevLogIndex=0, prevLogTerm=0, entries=[{}, {}], leaderCommit=1]",
            noop_1(),
            e(3, NOOP)
        )
    );
}

#[test]
fn a_server_of_the_old_half_stands_during_the_joint_phase() {
    // n1 is only in C_old of a committed C_old,new to n2, n4, n5 (t=2): it is still a member, so it stands at t=8
    // and asks all four others.
    let joint = old().joint_with(&Membership::of([N2, N4, N5])).unwrap();
    let mut c = cluster_with(
        5,
        server(prompt(), &FIVE, old()),
        vec![(
            N2,
            vec![(
                1,
                N1,
                append(1, 0, 0, vec![noop_1(), configuration(1, joint)], 2),
            )],
        )],
    );
    c.run(9);
    assert_eq!(c.commit(), 2);
    assert_eq!(c.fired(ELECTION_TIMER), vec![8]);
    for peer in [N2, N3, N4, N5] {
        assert_eq!(
            c.received_of_kind(peer, "RequestVote"),
            strings(&["t=9 RequestVote[term=2, lastLogIndex=2, lastLogTerm=1]"])
        );
    }
}

#[test]
fn snapshots_and_truncations_keep_the_joint_configuration() {
    // With a threshold of 2, n1 compacts C_old,new into its snapshot at t=2 and restores it after a crash.
    let mut compacting = cluster_with(
        5,
        server(
            RaftConfig {
                snapshot_threshold: 2,
                ..prompt()
            },
            &FIVE,
            old(),
        ),
        vec![(
            N2,
            vec![(
                1,
                N1,
                append(1, 0, 0, vec![noop_1(), configuration(1, joint())], 2),
            )],
        )],
    );
    compacting.run(3);
    assert_eq!(
        compacting.subject.borrow().snapshot().unwrap().membership(),
        Some(&joint())
    );
    compacting
        .network
        .schedule_crash(SimTime::at(3), N1)
        .unwrap();
    compacting
        .network
        .schedule_recover(SimTime::at(4), N1)
        .unwrap();
    compacting.run(5);
    assert_eq!(compacting.membership(), joint());
    // n1 holds C_new uncommitted from t=2; term 2's leader n3 replaces it at t=4, so n1 falls back to C_old,new;
    // term 3's leader n4 replaces that at t=6, so n1 falls back to its bootstrap membership.
    let mut truncating = cluster_with(
        5,
        server(prompt(), &FIVE, old()),
        vec![
            (
                N2,
                vec![(
                    1,
                    N1,
                    append(
                        1,
                        0,
                        0,
                        vec![noop_1(), configuration(1, joint()), configuration(1, new())],
                        1,
                    ),
                )],
            ),
            (N3, vec![(3, N1, append(2, 2, 1, vec![e(2, NOOP)], 1))]),
            (N4, vec![(5, N1, append(3, 1, 1, vec![e(3, NOOP)], 1))]),
        ],
    );
    truncating.run(7);
    assert_eq!(
        truncating.observed(adopted_notes),
        strings(&[
            "t=2 MembershipAdopted[index=3, membership=n1,n4,n5]",
            "t=4 MembershipAdopted[index=2, membership=n1,n2,n3->n1,n4,n5]",
            "t=6 MembershipAdopted[index=0, membership=n1,n2,n3]"
        ])
    );
}
