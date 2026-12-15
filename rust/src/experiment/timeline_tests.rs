//! Ported from Java's `TimelineTest` (R8, ADR-0014, ADR-0025, ADR-0031; R9, ADR-0020): the cases whose notes the
//! port makes. The membership-adoption, configuration, and registration cases come with those milestones (ADR-0041).

use super::{Series, TimeMetric, Timeline};
use crate::consensus::{
    snapshot_note, Raft, RaftBody, RaftNote, RaftState, Role, SnapshotEvent, NOOP,
};
use crate::core::{NodeId, SimTime};
use crate::error::Error;
use crate::network::{Message, TraceEvent};
use std::rc::Rc;

fn n(number: u32) -> NodeId {
    NodeId::of(number)
}

fn three() -> Vec<NodeId> {
    vec![n(1), n(2), n(3)]
}

fn five() -> Vec<NodeId> {
    (1..=5).map(n).collect()
}

/// Hand-built traces use a window of 20 ticks, as the demos do.
fn timeline(trace: &[TraceEvent<Raft>], members: &[NodeId], end: u64) -> Timeline {
    Timeline::of(trace, members, end, 20).unwrap()
}

fn state(tick: u64, node: u32, term: i64, role: Role) -> TraceEvent<Raft> {
    TraceEvent::Observed(
        SimTime::at(tick),
        n(node),
        RaftNote::State(RaftState {
            term,
            role,
            voted_for: None,
            leader: None,
        }),
    )
}

fn applied(tick: u64, node: u32, index: i64, term: i64, command: &str) -> TraceEvent<Raft> {
    TraceEvent::Observed(
        SimTime::at(tick),
        n(node),
        RaftNote::Applied {
            expired: false,
            time: 0,
            index,
            term,
            command: command.to_string(),
            request: None,
            duplicate: false,
            membership: None,
        },
    )
}

fn crashed(tick: u64, node: u32) -> TraceEvent<Raft> {
    TraceEvent::Crashed(SimTime::at(tick), n(node))
}

fn recovered(tick: u64, node: u32) -> TraceEvent<Raft> {
    TraceEvent::Recovered(SimTime::at(tick), n(node))
}

fn partitioned(tick: u64, side: &[u32], rest: &[u32]) -> TraceEvent<Raft> {
    TraceEvent::Partitioned(
        SimTime::at(tick),
        side.iter().copied().map(n).collect(),
        rest.iter().copied().map(n).collect(),
    )
}

/// A message from `from` delivered to `to` at `tick`, sent the tick before.
fn delivered(tick: u64, from: u32, to: u32, body: RaftBody) -> TraceEvent<Raft> {
    let message = Message::new(
        tick as i64,
        n(from),
        n(to),
        SimTime::at(tick - 1),
        Rc::new(body),
    )
    .unwrap();
    TraceEvent::Delivered(SimTime::at(tick), message)
}

fn reply(term: i64, success: bool) -> RaftBody {
    RaftBody::AppendReply {
        term,
        success,
        match_index: 0,
        probe: 0,
    }
}

fn values(timeline: &Timeline, series: Series) -> Vec<i64> {
    (0..=timeline.end())
        .map(|tick| timeline.value(series, tick).unwrap())
        .collect()
}

#[test]
fn samples_are_the_state_at_the_end_of_each_tick() {
    // n1 leads term 1 from t=2. At t=3 n2 briefly leads term 2, then follows in the same tick.
    let timeline = timeline(
        &[
            state(2, 1, 1, Role::Leader),
            state(3, 2, 2, Role::Leader),
            state(3, 2, 2, Role::Follower),
        ],
        &three(),
        4,
    );
    assert_eq!(timeline.end(), 4);
    assert_eq!(values(&timeline, Series::Leaders), vec![0, 0, 1, 1, 1]);
    assert_eq!(values(&timeline, Series::Term), vec![0, 0, 1, 2, 2]);
    // From t=3 n2 holds term 2 on n1's side, so n1 can no longer commit.
    assert_eq!(values(&timeline, Series::Available), vec![0, 0, 1, 0, 0]);
    assert!(matches!(
        timeline.value(Series::Term, 5),
        Err(Error::Argument(_))
    ));
}

#[test]
fn crashes_remove_nodes_and_recovery_resets_the_applied_index() {
    let timeline = timeline(
        &[
            state(1, 1, 1, Role::Leader),
            applied(2, 1, 3, 1, "c"),
            applied(2, 2, 1, 1, "c"),
            applied(2, 3, 2, 1, "c"),
            crashed(3, 1),
            recovered(4, 2),
        ],
        &three(),
        5,
    );
    // The crashed n1 held the highest index; only up nodes count, so the spread narrows.
    assert_eq!(
        values(&timeline, Series::AppliedSpread),
        vec![0, 0, 2, 1, 2, 2]
    );
    // The crashed leader no longer counts, and nobody else leads.
    assert_eq!(values(&timeline, Series::Leaders), vec![0, 1, 1, 0, 0, 0]);
    assert_eq!(values(&timeline, Series::Available), vec![0, 1, 1, 0, 0, 0]);
    // With every node down there is no spread to measure.
    let all_down = self::timeline(&[crashed(0, 1)], &[n(1)], 1);
    assert_eq!(values(&all_down, Series::AppliedSpread), vec![0, 0]);
}

#[test]
fn a_leader_cut_off_from_the_majority_is_stale() {
    let timeline = timeline(
        &[
            state(1, 1, 1, Role::Leader),
            partitioned(2, &[1, 2], &[3, 4, 5]),
            state(4, 3, 2, Role::Leader),
            TraceEvent::Healed(SimTime::at(6)),
            state(7, 1, 2, Role::Follower),
        ],
        &five(),
        8,
    );
    assert_eq!(
        values(&timeline, Series::Available),
        vec![0, 1, 0, 0, 1, 1, 1, 1, 1]
    );
    assert_eq!(
        values(&timeline, Series::Leaders),
        vec![0, 1, 1, 1, 2, 2, 2, 1, 1]
    );
    // n1 is stale from the cut until it follows: on the small side, then behind n3's term.
    assert_eq!(timeline.metric(TimeMetric::StaleTicks), Some(5));
    assert_eq!(timeline.metric(TimeMetric::UnavailableTicks), Some(2));
    assert_eq!(timeline.metric(TimeMetric::SettledTick), Some(4));
    // Healed before anyone else stood, the old leader can commit again.
    let healed = self::timeline(
        &[
            state(1, 1, 1, Role::Leader),
            partitioned(2, &[1, 2], &[3, 4, 5]),
            TraceEvent::Healed(SimTime::at(4)),
        ],
        &five(),
        5,
    );
    assert_eq!(values(&healed, Series::Available), vec![0, 1, 0, 0, 1, 1]);
    // The same cut with the leader on the three-node side changes nothing.
    let majority = self::timeline(
        &[
            state(1, 1, 1, Role::Leader),
            partitioned(2, &[4, 5], &[1, 2, 3]),
        ],
        &five(),
        3,
    );
    assert_eq!(values(&majority, Series::Available), vec![0, 1, 1, 1]);
}

#[test]
fn crashed_nodes_do_not_make_a_majority() {
    let timeline = timeline(
        &[
            state(1, 1, 1, Role::Leader),
            crashed(2, 4),
            crashed(2, 5),
            crashed(3, 3),
        ],
        &five(),
        3,
    );
    // Three of five up is a majority; two of five is not.
    assert_eq!(values(&timeline, Series::Available), vec![0, 1, 1, 0]);
    assert_eq!(values(&timeline, Series::Leaders), vec![0, 1, 1, 1]);
    // Two of four is a tie, not a majority.
    let even = self::timeline(
        &[state(1, 1, 1, Role::Leader), crashed(2, 4), crashed(3, 3)],
        &[n(1), n(2), n(3), n(4)],
        3,
    );
    assert_eq!(values(&even, Series::Available), vec![0, 1, 1, 0]);
}

#[test]
fn a_higher_term_on_the_leaders_side_makes_it_unavailable() {
    // A crashed node's higher term does not count; an up candidate's does.
    let timeline = timeline(
        &[
            state(1, 1, 1, Role::Leader),
            crashed(2, 2),
            state(2, 2, 5, Role::Candidate),
            state(3, 3, 2, Role::Candidate),
        ],
        &three(),
        3,
    );
    assert_eq!(values(&timeline, Series::Available), vec![0, 1, 1, 0]);
    assert_eq!(values(&timeline, Series::Term), vec![0, 1, 5, 5]);
}

#[test]
fn time_metrics_count_from_the_first_available_leader() {
    // Leaderless t=0..1 (not counted), n1 leads t=2..4, nobody t=5..6, n2 leads from t=7.
    let timeline = timeline(
        &[
            state(2, 1, 1, Role::Leader),
            state(5, 1, 2, Role::Follower),
            state(5, 2, 2, Role::Candidate),
            state(7, 2, 2, Role::Leader),
        ],
        &three(),
        9,
    );
    assert_eq!(timeline.metric(TimeMetric::UnavailableTicks), Some(2));
    assert_eq!(timeline.metric(TimeMetric::StaleTicks), Some(0));
    assert_eq!(timeline.metric(TimeMetric::SettledTick), Some(7));
    // A new term of the same node is a new leadership.
    let again = self::timeline(
        &[
            state(1, 1, 1, Role::Leader),
            state(3, 1, 2, Role::Candidate),
            state(3, 1, 2, Role::Leader),
        ],
        &three(),
        4,
    );
    assert_eq!(again.metric(TimeMetric::SettledTick), Some(3));
    assert_eq!(again.metric(TimeMetric::UnavailableTicks), Some(0));
}

#[test]
fn missing_values_when_no_leader_is_available() {
    let never = timeline(&[state(1, 1, 1, Role::Candidate)], &three(), 3);
    assert_eq!(never.metric(TimeMetric::UnavailableTicks), None);
    assert_eq!(never.metric(TimeMetric::SettledTick), None);
    assert_eq!(never.metric(TimeMetric::StaleTicks), Some(0));
    // A leader at first, none at the end: unavailable ticks counted, nothing settled.
    let lost = timeline(&[state(1, 1, 1, Role::Leader), crashed(2, 1)], &three(), 3);
    assert_eq!(lost.metric(TimeMetric::UnavailableTicks), Some(2));
    assert_eq!(lost.metric(TimeMetric::SettledTick), None);
}

#[test]
fn inconsistent_traces_are_rejected() {
    let of = |trace: &[TraceEvent<Raft>], members: &[NodeId], end: u64| {
        Timeline::of(trace, members, end, 20).err()
    };
    assert!(matches!(
        of(&[state(1, 9, 1, Role::Leader)], &three(), 2),
        Some(Error::Argument(_))
    ));
    assert!(matches!(
        of(&[state(3, 1, 1, Role::Leader)], &three(), 2),
        Some(Error::Argument(_))
    ));
    assert!(matches!(
        of(
            &[
                state(2, 1, 1, Role::Follower),
                state(1, 2, 1, Role::Follower)
            ],
            &three(),
            3
        ),
        Some(Error::Argument(_))
    ));
    assert!(matches!(of(&[], &[], 2), Some(Error::Argument(_))));
    assert!(matches!(
        Timeline::of(&[], &three(), 3, 0),
        Err(Error::Argument(_))
    ));
    // Two leaders of one term, both able to commit, would contradict election safety.
    assert!(matches!(
        of(
            &[state(1, 1, 1, Role::Leader), state(1, 2, 1, Role::Leader)],
            &three(),
            1
        ),
        Some(Error::State(_))
    ));
}

#[test]
fn a_leader_is_confirmed_by_what_it_heard_within_the_window() {
    // n1 stands at t=1 and wins n2's vote at t=2. With a window of 5 ticks, n2's vote confirms it at ticks 2 to 6.
    // n3's refusal at t=9 counts too (it accepts the leader): confirmed at 9 to 13.
    let timeline = Timeline::of(
        &[
            state(1, 1, 1, Role::Candidate),
            delivered(
                2,
                2,
                1,
                RaftBody::VoteReply {
                    term: 1,
                    granted: true,
                },
            ),
            state(2, 1, 1, Role::Leader),
            delivered(9, 3, 1, reply(1, false)),
        ],
        &three(),
        14,
        5,
    )
    .unwrap();
    assert_eq!(
        values(&timeline, Series::Confirmed),
        vec![0, 0, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 1, 0]
    );
    assert_eq!(timeline.metric(TimeMetric::UnavailableTicks), Some(0));
    assert_eq!(timeline.metric(TimeMetric::UnconfirmedTicks), Some(3));
    // Never confirmed: the metric is missing.
    let never = Timeline::of(&[state(1, 1, 1, Role::Leader)], &three(), 3, 5).unwrap();
    assert_eq!(never.metric(TimeMetric::UnconfirmedTicks), None);
    assert_eq!(never.metric(TimeMetric::UnavailableTicks), Some(0));
}

#[test]
fn only_accepting_messages_of_the_leaders_term_confirm() {
    // n1 leads term 2 from t=1. A refused vote, a reply of term 1, a reply of term 3 (which deposes, not confirms),
    // a message that is not a reply, and a reply from a server outside the membership leave it unconfirmed.
    let timeline = Timeline::of(
        &[
            state(1, 1, 2, Role::Leader),
            delivered(
                2,
                2,
                1,
                RaftBody::VoteReply {
                    term: 2,
                    granted: false,
                },
            ),
            delivered(3, 2, 1, reply(1, true)),
            delivered(4, 3, 1, reply(3, false)),
            delivered(
                5,
                2,
                1,
                RaftBody::RequestVote {
                    term: 2,
                    last_log_index: 0,
                    last_log_term: 0,
                    transfer: false,
                },
            ),
            delivered(6, 4, 1, reply(2, true)),
        ],
        &three(),
        7,
        5,
    )
    .unwrap();
    assert_eq!(values(&timeline, Series::Confirmed), vec![0; 8]);
    assert_eq!(timeline.metric(TimeMetric::UnconfirmedTicks), None);
    // A crash forgets what the leader heard.
    let crashed = Timeline::of(
        &[
            state(1, 1, 1, Role::Leader),
            delivered(1, 2, 1, reply(1, true)),
            crashed(2, 1),
            recovered(3, 1),
        ],
        &three(),
        3,
        5,
    )
    .unwrap();
    assert_eq!(values(&crashed, Series::Confirmed), vec![0, 1, 0, 0]);
}

#[test]
fn a_leader_commits_while_it_applied_a_client_command_within_the_window() {
    // ADR-0031, window 5. n1 applies its no-op at t=2, which is no client command; x=1 at t=3 (committing 3 to 7);
    // n2, a follower, applies x=1 at t=9, which is not the leader's commit; n1 applies x=2 at t=10 (10 to 14).
    let timeline = Timeline::of(
        &[
            state(1, 1, 1, Role::Leader),
            state(1, 2, 1, Role::Follower),
            applied(2, 1, 1, 1, NOOP),
            applied(3, 1, 2, 1, "x=1"),
            applied(9, 2, 2, 1, "x=1"),
            applied(10, 1, 3, 1, "x=2"),
        ],
        &three(),
        14,
        5,
    )
    .unwrap();
    assert_eq!(
        values(&timeline, Series::Committing),
        vec![0, 0, 0, 1, 1, 1, 1, 1, 0, 0, 1, 1, 1, 1, 1]
    );
    assert_eq!(values(&timeline, Series::Confirmed), vec![0; 15]);
    assert_eq!(timeline.metric(TimeMetric::StalledTicks), Some(2));
    assert_eq!(timeline.metric(TimeMetric::LongestStall), Some(2));
    // A new term forgets the last commit: n1 commits x=1 at t=2 in term 1 and leads term 2 from t=3.
    let new_term = Timeline::of(
        &[
            state(1, 1, 1, Role::Leader),
            applied(2, 1, 2, 1, "x=1"),
            state(3, 1, 2, Role::Leader),
        ],
        &three(),
        3,
        5,
    )
    .unwrap();
    assert_eq!(values(&new_term, Series::Committing), vec![0, 0, 1, 0]);
    // A leader cut off alone from t=3 is not available, so not committing, though its commit is in the window.
    let cut = Timeline::of(
        &[
            state(1, 1, 1, Role::Leader),
            applied(2, 1, 2, 1, "x=1"),
            partitioned(3, &[1], &[2, 3]),
        ],
        &three(),
        4,
        5,
    )
    .unwrap();
    assert_eq!(values(&cut, Series::Committing), vec![0, 0, 1, 0, 0]);
}

#[test]
fn stalls_count_from_the_first_committing_tick() {
    // Window 3. n1 leads from t=1 and commits at t=4, 10, and 12: committing at 4 to 6 and 10 to 14. The ticks before
    // the first commit are not stalls; 7 to 9 (three) and 15 to 16 (two) are: five, the longest three.
    let timeline = Timeline::of(
        &[
            state(1, 1, 1, Role::Leader),
            applied(4, 1, 1, 1, "a"),
            applied(10, 1, 2, 1, "b"),
            applied(12, 1, 3, 1, "c"),
        ],
        &three(),
        16,
        3,
    )
    .unwrap();
    assert_eq!(
        values(&timeline, Series::Committing),
        vec![0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 1, 1, 1, 0, 0]
    );
    assert_eq!(timeline.metric(TimeMetric::StalledTicks), Some(5));
    assert_eq!(timeline.metric(TimeMetric::LongestStall), Some(3));
}

#[test]
fn loading_a_snapshot_moves_the_applied_index() {
    // ADR-0020: n2 installs a snapshot at 5 while the others applied 5; n1 recovers and restores one at 4.
    let note = |tick, node, event, index| {
        TraceEvent::Observed(
            SimTime::at(tick),
            n(node),
            snapshot_note(event, index, 1).unwrap(),
        )
    };
    let timeline = timeline(
        &[
            applied(1, 1, 5, 1, "x=1"),
            applied(1, 3, 5, 1, "x=1"),
            note(2, 2, SnapshotEvent::Installed, 5),
            crashed(3, 1),
            recovered(4, 1),
            note(4, 1, SnapshotEvent::Restored, 4),
            note(5, 1, SnapshotEvent::Taken, 4),
        ],
        &three(),
        5,
    );
    // Taking a snapshot moves nothing: only installing or restoring one does.
    assert_eq!(
        values(&timeline, Series::AppliedSpread),
        vec![0, 5, 0, 0, 1, 1]
    );
}
