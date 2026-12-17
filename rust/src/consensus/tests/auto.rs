//! Transfers to an automatic target (ADR-0033, R18), from Java's `AutoTransferTest`: one real RaftNode (n1)
//! choosing the target of an automatic transfer, against scripted peers. Every link has latency 1, so a peer's
//! message planned at t arrives at t + 1. `prompt()`: n1 times out exactly 6 ticks after any reset (the minimum
//! election timeout, and so the window for "heard from lately") and heartbeats every 4 ticks as leader. Java's
//! property over faults in sixteen configurations is covered by the handover demo's sweep in
//! `app/handover_tests.rs`.

use super::*;

const N5: NodeId = NodeId::of(5);
const FIVE: [NodeId; 5] = [N1, N2, N3, N4, N5];

fn granted(at: i64, term: i64) -> Planned {
    (at, N1, vote_reply(term, true))
}

fn acked(at: i64, term: i64, match_index: i64) -> Planned {
    (at, N1, append_reply(term, true, match_index))
}

fn auto_rejected_notes(note: &RaftNote) -> bool {
    matches!(note, RaftNote::AutoTransferRejected { .. })
}

/// All five servers are members; n2's and n3's votes at t=6 make n1 leader of term 1 at t=7 (no-op, index 1).
fn five_members(plans: Vec<(NodeId, Vec<Planned>)>, log: Vec<LogEntry>) -> Cluster {
    cluster_with(
        5,
        RaftNode::new(prompt(), &servers(&FIVE), Membership::of(FIVE), log).unwrap(),
        plans,
    )
}

fn three(plans: Vec<(NodeId, Vec<Planned>)>) -> Cluster {
    cluster_with(3, server(prompt(), &[N1, N2, N3], first_three()), plans)
}

#[test]
fn an_automatic_transfer_chooses_the_most_caught_up_member() {
    // n1 leads from t=7 and appends "a" at t=8 (index 2). By t=12 n2 has acknowledged index 1 (heard at 9), n3
    // and n4 index 2 (heard at 11), n5 nothing (its clock counts from t=7: 5 ticks, still within 6). The most
    // caught-up are n3 and n4; n3 comes first after n1, and holds the whole log, so it is told to time out at once.
    let mut c = five_members(
        vec![
            (N2, vec![granted(6, 1), acked(8, 1, 1)]),
            (N3, vec![granted(6, 1), acked(8, 1, 1), acked(10, 1, 2)]),
            (N4, vec![acked(8, 1, 1), acked(10, 1, 2)]),
        ],
        Vec::new(),
    );
    c.input(8, command("a"));
    c.input(12, RaftBody::AutoTransfer);
    c.run(18);
    assert_eq!(
        c.observed(started_notes),
        strings(&["t=12 TransferStarted[term=1, target=n3]"])
    );
    assert_eq!(
        c.received_of_kind(N3, "TimeoutNow"),
        strings(&["t=13 TimeoutNow[term=1]"])
    );
    assert_eq!(c.received_of_kind(N4, "TimeoutNow"), Vec::<String>::new());
    // n3 never stands here, so the transfer aborts after the minimum timeout, as a named one does.
    assert_eq!(
        c.observed(aborted_notes),
        strings(&["t=18 TransferAborted[term=1, target=n3]"])
    );
    assert_eq!(c.observed(auto_rejected_notes), Vec::<String>::new());
    // The match index counts, not the next index: from an inherited log of one entry every next index starts at
    // 2, and only n3 has said it stores index 1, so n3 is chosen, not n2.
    let mut inherited = five_members(
        vec![
            (N2, vec![granted(6, 1)]),
            (N3, vec![granted(6, 1), acked(8, 1, 1)]),
        ],
        vec![e(1, "x")],
    );
    inherited.input(10, RaftBody::AutoTransfer);
    inherited.run(10);
    assert_eq!(
        inherited.observed(started_notes),
        strings(&["t=10 TransferStarted[term=1, target=n3]"])
    );
}

#[test]
fn an_automatic_transfer_skips_members_not_heard_from_lately() {
    // n1 leads from t=7; n2, n3 and n4 acknowledge the no-op at t=9, and n3 answers its heartbeat of t=11 with a
    // refusal at t=13. A refusal counts: n3 answered, as CheckQuorum counts it.
    let plans = || {
        vec![
            (N2, vec![granted(6, 1), acked(8, 1, 1)]),
            (
                N3,
                vec![
                    granted(6, 1),
                    acked(8, 1, 1),
                    (12, N1, append_reply(1, false, 0)),
                ],
            ),
            (N4, vec![acked(8, 1, 1)]),
        ]
    };
    // At t=15, 6 ticks after t=9, n2 and n4 are no longer heard from lately, nor is n5: only n3 qualifies.
    let mut late = five_members(plans(), Vec::new());
    late.input(15, RaftBody::AutoTransfer);
    late.run(16);
    assert_eq!(
        late.observed(started_notes),
        strings(&["t=15 TransferStarted[term=1, target=n3]"])
    );
    assert_eq!(
        late.received_of_kind(N3, "TimeoutNow"),
        strings(&["t=16 TimeoutNow[term=1]"])
    );
    // One tick earlier n2 still qualifies (5 ticks), and comes first among the equally caught-up.
    let mut early = five_members(plans(), Vec::new());
    early.input(14, RaftBody::AutoTransfer);
    early.run(14);
    assert_eq!(
        early.observed(started_notes),
        strings(&["t=14 TransferStarted[term=1, target=n2]"])
    );
}

#[test]
fn a_member_not_heard_from_counts_from_the_leaders_election() {
    // Three members; n2's vote makes n1 leader at t=7, and nobody answers it. At t=12 both others still qualify
    // and n2 comes first; at t=13 (6 ticks) neither does.
    let mut young = three(vec![(N2, vec![granted(6, 1)])]);
    young.input(12, RaftBody::AutoTransfer);
    young.run(12);
    assert_eq!(
        young.observed(started_notes),
        strings(&["t=12 TransferStarted[term=1, target=n2]"])
    );
    let mut old = three(vec![(N2, vec![granted(6, 1)])]);
    old.input(13, RaftBody::AutoTransfer);
    old.run(13);
    assert_eq!(
        old.observed(auto_rejected_notes),
        strings(&["t=13 AutoTransferRejected[reason=NO_TARGET]"])
    );
    assert_eq!(old.observed(started_notes), Vec::<String>::new());
    // Each leadership counts afresh: n2 answered n1's first leadership at t=9; n3, leader of term 2, deposes n1
    // at t=11; n2's vote makes n1 leader of term 3 at t=18. At t=19 n2's reply of term 1 is forgotten, and n2
    // qualifies from the election, as n3 does: n2 comes first.
    let deposed = || (N3, vec![(10, N1, append(2, 0, 0, Vec::new(), 0))]);
    let mut again = three(vec![
        (N2, vec![granted(6, 1), acked(8, 1, 1), granted(17, 3)]),
        deposed(),
    ]);
    again.input(19, RaftBody::AutoTransfer);
    again.run(19);
    assert_eq!(again.state(), state(3, Role::Leader, Some(N1), Some(N1)));
    assert_eq!(
        again.observed(started_notes),
        strings(&["t=19 TransferStarted[term=3, target=n2]"])
    );
    // Only replies of the leader's own term count: n2's late reply of term 1, arriving at t=19, does not, so at
    // t=24, 6 ticks into term 3 with no reply of term 3, nobody qualifies.
    let mut stale = three(vec![
        (
            N2,
            vec![
                granted(6, 1),
                acked(8, 1, 1),
                granted(17, 3),
                acked(18, 1, 1),
            ],
        ),
        deposed(),
    ]);
    stale.input(24, RaftBody::AutoTransfer);
    stale.run(24);
    assert_eq!(
        stale.observed(auto_rejected_notes),
        strings(&["t=24 AutoTransferRejected[reason=NO_TARGET]"])
    );
    // A crash ends a leadership without a step-down, and the next one still counts afresh: n1 leads term 1 from
    // t=7 and hears n2 at t=9, crashes at t=10 and recovers at t=11; n2's vote makes it leader of term 2 at t=18.
    let mut recovered = three(vec![(
        N2,
        vec![granted(6, 1), acked(8, 1, 1), granted(17, 2)],
    )]);
    recovered
        .network
        .schedule_crash(SimTime::at(10), N1)
        .unwrap();
    recovered
        .network
        .schedule_recover(SimTime::at(11), N1)
        .unwrap();
    recovered.input(19, RaftBody::AutoTransfer);
    recovered.run(19);
    assert_eq!(
        recovered.state(),
        state(2, Role::Leader, Some(N1), Some(N1))
    );
    assert_eq!(
        recovered.observed(started_notes),
        strings(&["t=19 TransferStarted[term=2, target=n2]"])
    );
}

#[test]
fn the_window_is_the_minimum_election_timeout() {
    // Timeouts 20 to 40, so the window (20 ticks) is not the maximum timeout. On fixed latency 2, n1 leads from
    // t=27 and heartbeats every 8 ticks: n2's last reply reaches n1 at t=55, and n2 crashes at t=60.
    for asked in [75, 90] {
        let mut cluster = RaftCluster::new(
            Topology::full_mesh(5, 2).unwrap(),
            RaftConfig::new(20, 40, 8).unwrap(),
            NetworkConditions::FIXED,
        )
        .unwrap();
        let network = cluster.network_mut();
        network.run_until(SimTime::at(59), 100_000).unwrap();
        network.schedule_crash(SimTime::at(60), N2).unwrap();
        network
            .schedule_input(SimTime::at(asked), N1, RaftBody::AutoTransfer)
            .unwrap();
        network.run_until(SimTime::at(asked), 100_000).unwrap();
        let last_reply = cluster
            .network()
            .trace()
            .iter()
            .filter_map(|event| match event {
                TraceEvent::Delivered(time, message)
                    if message.source() == N2 && message.destination() == N1 =>
                {
                    Some(time.ticks())
                }
                _ => None,
            })
            .max()
            .unwrap();
        assert_eq!(last_reply, 55);
        // Past the minimum timeout, within the maximum: n2, first after n1 among the equally caught-up, is passed
        // over for n3.
        let started: Vec<String> = cluster
            .network()
            .trace()
            .iter()
            .filter_map(|event| match event {
                TraceEvent::Observed(time, _, note @ RaftNote::TransferStarted { .. }) => {
                    Some(format!("t={} {note}", time.ticks()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            started,
            vec![format!("t={asked} TransferStarted[term=1, target=n3]")]
        );
        assert_eq!(cluster.violations().unwrap(), Vec::<String>::new());
    }
}

#[test]
fn an_automatic_transfer_never_chooses_a_learner() {
    // n1 leads n1 to n3 from t=7. At t=10 it catches the spare n4 up ahead (ADR-0032), appends "a" at t=11
    // (index 2), and n4 acknowledges both entries by t=13. At t=14 n4 holds the most, but is no member; n3 was
    // never heard from (7 ticks); n2 is chosen, and caught up first.
    let mut c = cluster_with(
        5,
        server(prompt(), &FIVE, first_three()),
        vec![
            (N2, vec![granted(6, 1), acked(8, 1, 1)]),
            (N4, vec![acked(11, 1, 1), acked(12, 1, 2)]),
        ],
    );
    c.input(10, RaftBody::CatchUp { server: N4 });
    c.input(11, command("a"));
    c.input(14, RaftBody::AutoTransfer);
    c.run(15);
    assert_eq!(
        c.observed(started_notes),
        strings(&["t=14 TransferStarted[term=1, target=n2]"])
    );
    let at_15: Vec<String> = c
        .received_of_kind(N2, "AppendEntries")
        .into_iter()
        .filter(|line| line.starts_with("t=15 "))
        .collect();
    assert_eq!(
        at_15,
        vec![format!(
            "t=15 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=[{}], leaderCommit=1]",
            e(1, "a")
        )]
    );
    assert_eq!(c.received_of_kind(N4, "TimeoutNow"), Vec::<String>::new());
}

#[test]
fn an_automatic_transfer_is_refused_where_a_named_one_would_be() {
    // A follower refuses: it does not lead.
    let mut follower = cluster_with(
        3,
        server(patient(), &[N1, N2, N3], first_three()),
        Vec::new(),
    );
    follower.input(1, RaftBody::AutoTransfer);
    follower.run(1);
    assert_eq!(
        follower.observed(auto_rejected_notes),
        strings(&["t=1 AutoTransferRejected[reason=NOT_LEADER]"])
    );
    // A transferring leader refuses another transfer of either kind.
    let mut transferring = three(vec![(N2, vec![granted(6, 1)])]);
    transferring.input(8, RaftBody::AutoTransfer);
    transferring.input(9, RaftBody::AutoTransfer);
    transferring.input(10, transfer(N3));
    transferring.run(10);
    assert_eq!(
        transferring.observed(started_notes),
        strings(&["t=8 TransferStarted[term=1, target=n2]"])
    );
    assert_eq!(
        transferring.observed(auto_rejected_notes),
        strings(&["t=9 AutoTransferRejected[reason=BUSY]"])
    );
    assert_eq!(
        transferring.observed(transfer_rejected_notes),
        strings(&["t=10 TransferRejected[target=n3, reason=BUSY]"])
    );
    // A leader changing the membership refuses one too.
    let mut changing = cluster_with(
        5,
        server(prompt(), &FIVE, first_three()),
        vec![(N2, vec![granted(6, 1), acked(8, 1, 1)])],
    );
    changing.input(10, add(N4));
    changing.input(11, RaftBody::AutoTransfer);
    changing.run(11);
    assert_eq!(
        changing.observed(auto_rejected_notes),
        strings(&["t=11 AutoTransferRejected[reason=BUSY]"])
    );
    assert_eq!(
        changing.observed(transfer_rejected_notes),
        Vec::<String>::new()
    );
    // A leader that is the only member has no one to choose: n2 is a spare.
    let mut alone = cluster_with(
        2,
        server(prompt(), &[N1, N2], Membership::of([N1])),
        Vec::new(),
    );
    alone.input(7, RaftBody::AutoTransfer);
    alone.run(7);
    assert_eq!(alone.state().role, Role::Leader);
    assert_eq!(
        alone.observed(auto_rejected_notes),
        strings(&["t=7 AutoTransferRejected[reason=NO_TARGET]"])
    );
    assert_eq!(alone.observed(started_notes), Vec::<String>::new());
    assert_eq!(RaftBody::AutoTransfer.to_string(), "AutoTransfer[]");
}

#[test]
fn the_choice_is_made_once_and_runs_as_a_named_transfer() {
    // Every peer acknowledges the no-op at t=9. At t=10 n1 appends "a" (index 2), then is asked to transfer:
    // nobody holds index 2 yet, so n2 is chosen. n3 acknowledges index 2 first (t=12) but is not told to time
    // out: the target stays n2, told once it holds index 2 (t=13, received 14).
    let mut c = five_members(
        vec![
            (N2, vec![granted(6, 1), acked(8, 1, 1), acked(12, 1, 2)]),
            (N3, vec![granted(6, 1), acked(8, 1, 1), acked(11, 1, 2)]),
            (N4, vec![acked(8, 1, 1)]),
            (N5, vec![acked(8, 1, 1)]),
        ],
        Vec::new(),
    );
    c.input(10, command("a"));
    c.input(10, RaftBody::AutoTransfer);
    c.run(16);
    assert_eq!(
        c.observed(started_notes),
        strings(&["t=10 TransferStarted[term=1, target=n2]"])
    );
    assert_eq!(c.received_of_kind(N3, "TimeoutNow"), Vec::<String>::new());
    assert_eq!(
        c.received_of_kind(N2, "TimeoutNow"),
        strings(&["t=14 TimeoutNow[term=1]"])
    );
    assert_eq!(
        c.observed(aborted_notes),
        strings(&["t=16 TransferAborted[term=1, target=n2]"])
    );
    // A refused client operation names the chosen target as hint, as for a named transfer.
    let mut refusing = five_members(
        vec![(N2, vec![granted(6, 1)]), (N3, vec![granted(6, 1)])],
        Vec::new(),
    );
    refusing.input(8, RaftBody::AutoTransfer);
    refusing.input(9, command("b"));
    refusing.run(9);
    assert_eq!(
        refusing.observed(rejected_notes),
        strings(&["t=9 CommandRejected[command=b, leaderHint=n2]"])
    );
}
