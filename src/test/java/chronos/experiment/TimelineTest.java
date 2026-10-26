package chronos.experiment;

import chronos.consensus.ClientCommand;
import chronos.consensus.ClientPolicy;
import chronos.consensus.EntryApplied;
import chronos.consensus.Membership;
import chronos.consensus.MembershipAdopted;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.RaftMessage;
import chronos.consensus.RaftNode;
import chronos.consensus.RaftState;
import chronos.consensus.RequestId;
import chronos.consensus.Role;
import chronos.consensus.SnapshotInstalled;
import chronos.consensus.SnapshotRestored;
import chronos.consensus.SnapshotTaken;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.OptionalLong;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** Timelines of hand-built traces (ADR-0014): one rule per test. */
public final class TimelineTest {
    private static final List<NodeId> THREE = List.of(n(1), n(2), n(3));
    private static final List<NodeId> FIVE = List.of(n(1), n(2), n(3), n(4), n(5));

    public static List<TestCase> cases() {
        var suite = new TimelineTest();
        return List.of(
                new TestCase("TimelineTest.samplesAreTheStateAtTheEndOfEachTick", suite::samplesAreTheStateAtTheEndOfEachTick),
                new TestCase("TimelineTest.crashesRemoveNodesAndRecoveryResetsTheAppliedIndex", suite::crashesRemoveNodesAndRecoveryResetsTheAppliedIndex),
                new TestCase("TimelineTest.loadingASnapshotMovesTheAppliedIndex", suite::loadingASnapshotMovesTheAppliedIndex),
                new TestCase("TimelineTest.aLeaderCutOffFromTheMajorityIsStale", suite::aLeaderCutOffFromTheMajorityIsStale),
                new TestCase("TimelineTest.crashedNodesDoNotMakeAMajority", suite::crashedNodesDoNotMakeAMajority),
                new TestCase("TimelineTest.aHigherTermOnTheLeadersSideMakesItUnavailable", suite::aHigherTermOnTheLeadersSideMakesItUnavailable),
                new TestCase("TimelineTest.timeMetricsCountFromTheFirstAvailableLeader", suite::timeMetricsCountFromTheFirstAvailableLeader),
                new TestCase("TimelineTest.missingValuesWhenNoLeaderIsAvailable", suite::missingValuesWhenNoLeaderIsAvailable),
                new TestCase("TimelineTest.inconsistentTracesAreRejected", suite::inconsistentTracesAreRejected),
                new TestCase("TimelineTest.availabilityCountsTheLeadersOwnMembership", suite::availabilityCountsTheLeadersOwnMembership),
                new TestCase("TimelineTest.aLeaderIsConfirmedByWhatItHeardWithinTheWindow", suite::aLeaderIsConfirmedByWhatItHeardWithinTheWindow),
                new TestCase("TimelineTest.onlyAcceptingMessagesOfTheLeadersTermConfirm", suite::onlyAcceptingMessagesOfTheLeadersTermConfirm),
                new TestCase("TimelineTest.aConfirmedLeaderIsAvailableToo", suite::aConfirmedLeaderIsAvailableToo),
                new TestCase("TimelineTest.aRunsWindowIsItsMinimumElectionTimeout", suite::aRunsWindowIsItsMinimumElectionTimeout),
                new TestCase("TimelineTest.aLeaderCommitsWhileItAppliedAClientCommandWithinTheWindow", suite::aLeaderCommitsWhileItAppliedAClientCommandWithinTheWindow),
                new TestCase("TimelineTest.onlyClientCommandsOfTheLeadersOwnTermCount", suite::onlyClientCommandsOfTheLeadersOwnTermCount),
                new TestCase("TimelineTest.stallsCountFromTheFirstCommittingTick", suite::stallsCountFromTheFirstCommittingTick),
                new TestCase("TimelineTest.aCommitCanOutlastTheRepliesItRestedOn", suite::aCommitCanOutlastTheRepliesItRestedOn),
                new TestCase("TimelineTest.committingIsNeverAboveAvailableInRunsWithAWriter", suite::committingIsNeverAboveAvailableInRunsWithAWriter),
                new TestCase("TimelineTest.onlyANewTermOrACrashForgetsACommit", suite::onlyANewTermOrACrashForgetsACommit)
        );
    }

    /** Hand-built traces leave the confirmed series aside: a window of 20 ticks, as in the demos. */
    private static Timeline timeline(List<TraceEvent> trace, java.util.Collection<NodeId> members, long end) {
        return Timeline.of(trace, members, end, 20);
    }

    private static Timeline timeline(List<TraceEvent> trace, java.util.Map<NodeId, Membership> bootstraps, long end) {
        return Timeline.of(trace, bootstraps, end, 20);
    }

    /** A message from {@code from} delivered to {@code to} at {@code tick}, sent the tick before. */
    private static TraceEvent delivered(long tick, int from, int to, chronos.network.MessageBody body) {
        return new TraceEvent.Delivered(new SimTime(tick), new chronos.network.Message(tick, n(from), n(to),
                new SimTime(tick - 1), body));
    }

    private static NodeId n(int number) {
        return new NodeId(number);
    }

    private static TraceEvent state(long tick, int node, long term, Role role) {
        return new TraceEvent.Observed(new SimTime(tick), n(node), new RaftState(term, role, null, null));
    }

    private static TraceEvent applied(long tick, int node, long index) {
        return new TraceEvent.Observed(new SimTime(tick), n(node), new EntryApplied(index, 1, "c"));
    }

    /** {@code node} applied {@code command}, an entry of {@code term} at {@code index}, at {@code tick} (ADR-0031). */
    private static TraceEvent applied(long tick, int node, long index, long term, String command) {
        return new TraceEvent.Observed(new SimTime(tick), n(node), new EntryApplied(index, term, command));
    }

    private static List<Long> values(Timeline timeline, Series series) {
        var values = new ArrayList<Long>();
        for (long tick = 0; tick <= timeline.end(); tick++) {
            values.add(timeline.value(series, tick));
        }
        return values;
    }

    private void samplesAreTheStateAtTheEndOfEachTick() {
        // n1 leads term 1 from t=2. At t=3 n2 briefly leads term 2, then follows in the same tick.
        var timeline = timeline(List.of(
                state(2, 1, 1, Role.LEADER),
                state(3, 2, 2, Role.LEADER), state(3, 2, 2, Role.FOLLOWER)), THREE, 4);
        assertEquals(4L, timeline.end());
        assertEquals(List.of(0L, 0L, 1L, 1L, 1L), values(timeline, Series.LEADERS));
        assertEquals(List.of(0L, 0L, 1L, 2L, 2L), values(timeline, Series.TERM));
        // From t=3 n2 holds term 2 on n1's side, so n1 can no longer commit.
        assertEquals(List.of(0L, 0L, 1L, 0L, 0L), values(timeline, Series.AVAILABLE));
        assertThrows(IllegalArgumentException.class, () -> timeline.value(Series.TERM, 5));
        assertThrows(IllegalArgumentException.class, () -> timeline.value(Series.TERM, -1));
    }

    private void crashesRemoveNodesAndRecoveryResetsTheAppliedIndex() {
        var timeline = timeline(List.of(
                state(1, 1, 1, Role.LEADER),
                applied(2, 1, 3), applied(2, 2, 1), applied(2, 3, 2),
                new TraceEvent.Crashed(new SimTime(3), n(1)),
                new TraceEvent.Recovered(new SimTime(4), n(2))), THREE, 5);
        // The crashed n1 held the highest index; only up nodes count, so the spread narrows.
        assertEquals(List.of(0L, 0L, 2L, 1L, 2L, 2L), values(timeline, Series.APPLIED_SPREAD));
        // The crashed leader no longer counts, and nobody else leads.
        assertEquals(List.of(0L, 1L, 1L, 0L, 0L, 0L), values(timeline, Series.LEADERS));
        assertEquals(List.of(0L, 1L, 1L, 0L, 0L, 0L), values(timeline, Series.AVAILABLE));
        // With every node down there is no spread to measure.
        var allDown = timeline(List.of(new TraceEvent.Crashed(new SimTime(0), n(1))), List.of(n(1)), 1);
        assertEquals(List.of(0L, 0L), values(allDown, Series.APPLIED_SPREAD));
    }

    private void loadingASnapshotMovesTheAppliedIndex() {
        // ADR-0020: n2 installs a snapshot at 5 while the others applied 5; n1 recovers and restores one at 4.
        var timeline = timeline(List.of(
                applied(1, 1, 5), applied(1, 3, 5),
                new TraceEvent.Observed(new SimTime(2), n(2), new SnapshotInstalled(5, 1)),
                new TraceEvent.Crashed(new SimTime(3), n(1)),
                new TraceEvent.Recovered(new SimTime(4), n(1)),
                new TraceEvent.Observed(new SimTime(4), n(1), new SnapshotRestored(4, 1)),
                new TraceEvent.Observed(new SimTime(5), n(1), new SnapshotTaken(4, 1))), THREE, 5);
        // Taking a snapshot moves nothing: only installing or restoring one does.
        assertEquals(List.of(0L, 5L, 0L, 0L, 1L, 1L), values(timeline, Series.APPLIED_SPREAD));
    }

    private void aLeaderCutOffFromTheMajorityIsStale() {
        var timeline = timeline(List.of(
                state(1, 1, 1, Role.LEADER),
                new TraceEvent.Partitioned(new SimTime(2), List.of(n(1), n(2)), List.of(n(3), n(4), n(5))),
                state(4, 3, 2, Role.LEADER),
                new TraceEvent.Healed(new SimTime(6)),
                state(7, 1, 2, Role.FOLLOWER)), FIVE, 8);
        assertEquals(List.of(0L, 1L, 0L, 0L, 1L, 1L, 1L, 1L, 1L), values(timeline, Series.AVAILABLE));
        assertEquals(List.of(0L, 1L, 1L, 1L, 2L, 2L, 2L, 1L, 1L), values(timeline, Series.LEADERS));
        // n1 is stale from the cut until it follows: on the small side, then behind n3's term.
        assertEquals(OptionalLong.of(5), timeline.metric(TimeMetric.STALE_TICKS));
        assertEquals(OptionalLong.of(2), timeline.metric(TimeMetric.UNAVAILABLE_TICKS));
        assertEquals(OptionalLong.of(4), timeline.metric(TimeMetric.SETTLED_TICK));
        // Healed before anyone else stood, the old leader can commit again.
        var healed = timeline(List.of(
                state(1, 1, 1, Role.LEADER),
                new TraceEvent.Partitioned(new SimTime(2), List.of(n(1), n(2)), List.of(n(3), n(4), n(5))),
                new TraceEvent.Healed(new SimTime(4))), FIVE, 5);
        assertEquals(List.of(0L, 1L, 0L, 0L, 1L, 1L), values(healed, Series.AVAILABLE));
        // The same cut with the leader on the three-node side changes nothing.
        var majority = timeline(List.of(
                state(1, 1, 1, Role.LEADER),
                new TraceEvent.Partitioned(new SimTime(2), List.of(n(4), n(5)), List.of(n(1), n(2), n(3)))), FIVE, 3);
        assertEquals(List.of(0L, 1L, 1L, 1L), values(majority, Series.AVAILABLE));
    }

    private void crashedNodesDoNotMakeAMajority() {
        var timeline = timeline(List.of(
                state(1, 1, 1, Role.LEADER),
                new TraceEvent.Crashed(new SimTime(2), n(4)), new TraceEvent.Crashed(new SimTime(2), n(5)),
                new TraceEvent.Crashed(new SimTime(3), n(3))), FIVE, 3);
        // Three of five up is a majority; two of five is not.
        assertEquals(List.of(0L, 1L, 1L, 0L), values(timeline, Series.AVAILABLE));
        assertEquals(List.of(0L, 1L, 1L, 1L), values(timeline, Series.LEADERS));
        // Two of four is a tie, not a majority.
        var even = timeline(List.of(
                state(1, 1, 1, Role.LEADER), new TraceEvent.Crashed(new SimTime(2), n(4)),
                new TraceEvent.Crashed(new SimTime(3), n(3))), List.of(n(1), n(2), n(3), n(4)), 3);
        assertEquals(List.of(0L, 1L, 1L, 0L), values(even, Series.AVAILABLE));
    }

    private void aHigherTermOnTheLeadersSideMakesItUnavailable() {
        // A crashed node's higher term does not count; an up candidate's does.
        var timeline = timeline(List.of(
                state(1, 1, 1, Role.LEADER),
                new TraceEvent.Crashed(new SimTime(2), n(2)),
                state(2, 2, 5, Role.CANDIDATE),
                state(3, 3, 2, Role.CANDIDATE)), THREE, 3);
        assertEquals(List.of(0L, 1L, 1L, 0L), values(timeline, Series.AVAILABLE));
        assertEquals(List.of(0L, 1L, 5L, 5L), values(timeline, Series.TERM));
    }

    private void timeMetricsCountFromTheFirstAvailableLeader() {
        // Leaderless t=0..1 (not counted), n1 leads t=2..4, nobody t=5..6, n2 leads from t=7.
        var timeline = timeline(List.of(
                state(2, 1, 1, Role.LEADER),
                state(5, 1, 2, Role.FOLLOWER), state(5, 2, 2, Role.CANDIDATE),
                state(7, 2, 2, Role.LEADER)), THREE, 9);
        assertEquals(OptionalLong.of(2), timeline.metric(TimeMetric.UNAVAILABLE_TICKS));
        assertEquals(OptionalLong.of(0), timeline.metric(TimeMetric.STALE_TICKS));
        assertEquals(OptionalLong.of(7), timeline.metric(TimeMetric.SETTLED_TICK));
        // A new term of the same node is a new leadership.
        var again = timeline(List.of(
                state(1, 1, 1, Role.LEADER), state(3, 1, 2, Role.CANDIDATE), state(3, 1, 2, Role.LEADER)), THREE, 4);
        assertEquals(OptionalLong.of(3), again.metric(TimeMetric.SETTLED_TICK));
        assertEquals(OptionalLong.of(0), again.metric(TimeMetric.UNAVAILABLE_TICKS));
    }

    private void missingValuesWhenNoLeaderIsAvailable() {
        var never = timeline(List.of(state(1, 1, 1, Role.CANDIDATE)), THREE, 3);
        assertEquals(OptionalLong.empty(), never.metric(TimeMetric.UNAVAILABLE_TICKS));
        assertEquals(OptionalLong.empty(), never.metric(TimeMetric.SETTLED_TICK));
        assertEquals(OptionalLong.of(0), never.metric(TimeMetric.STALE_TICKS));
        // A leader at first, none at the end: unavailable ticks counted, nothing settled.
        var lost = timeline(List.of(state(1, 1, 1, Role.LEADER), new TraceEvent.Crashed(new SimTime(2), n(1))),
                THREE, 3);
        assertEquals(OptionalLong.of(2), lost.metric(TimeMetric.UNAVAILABLE_TICKS));
        assertEquals(OptionalLong.empty(), lost.metric(TimeMetric.SETTLED_TICK));
    }

    private void inconsistentTracesAreRejected() {
        assertThrows(IllegalArgumentException.class, () -> timeline(List.of(state(1, 9, 1, Role.LEADER)), THREE, 2));
        assertThrows(IllegalArgumentException.class, () -> timeline(List.of(state(3, 1, 1, Role.LEADER)), THREE, 2));
        assertThrows(IllegalArgumentException.class, () -> timeline(
                List.of(state(2, 1, 1, Role.FOLLOWER), state(1, 2, 1, Role.FOLLOWER)), THREE, 3));
        assertThrows(IllegalArgumentException.class, () -> timeline(List.of(), List.of(), 2));
        assertThrows(IllegalArgumentException.class, () -> timeline(List.of(), THREE, -1));
        // Two leaders of one term, both able to commit, would contradict election safety.
        assertThrows(IllegalStateException.class, () -> timeline(
                List.of(state(1, 1, 1, Role.LEADER), state(1, 2, 1, Role.LEADER)), THREE, 1));
    }

    private static TraceEvent adopted(long tick, int node, long index, int... members) {
        var nodes = new ArrayList<NodeId>();
        for (int member : members) {
            nodes.add(n(member));
        }
        return new TraceEvent.Observed(new SimTime(tick), n(node), new MembershipAdopted(index, Membership.of(nodes)));
    }

    private void availabilityCountsTheLeadersOwnMembership() {
        // n1 to n3 are members and n4 a spare. With n3 down, n1 and n2 are two of three (t=2). Once n1's membership
        // has n4 too, n4 counts (t=3), and its crash leaves two of four (t=4). Removing n3 makes two of three again
        // (t=5), and n3's higher term no longer counts against n1 once n3 is not a member (t=6).
        var three = Membership.of(THREE);
        var bootstraps = new java.util.TreeMap<NodeId, Membership>(java.util.Map.of(n(1), three, n(2), three, n(3), three,
                n(4), Membership.EMPTY));
        var trace = List.of(
                state(1, 1, 1, Role.LEADER),
                new TraceEvent.Crashed(new SimTime(2), n(3)),
                adopted(3, 1, 2, 1, 2, 3, 4),
                new TraceEvent.Crashed(new SimTime(4), n(4)),
                adopted(5, 1, 3, 1, 2, 4),
                new TraceEvent.Recovered(new SimTime(6), n(3)),
                state(6, 3, 9, Role.CANDIDATE));
        var timeline = timeline(trace, bootstraps, 6);
        assertEquals(List.of(0L, 1L, 1L, 1L, 0L, 1L, 1L), values(timeline, Series.AVAILABLE));
        assertThrows(IllegalArgumentException.class, () -> timeline(trace, java.util.Map.of(), 6));
        // Confirmation counts the leader's own membership too (ADR-0025). With a window of one tick, the spare
        // n4's reply at t=1 confirms nothing, and n2's at t=2 makes two of the three members, though only two of
        // the four servers.
        var spare = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER),
                delivered(1, 4, 1, new RaftMessage.AppendReply(1, true, 0, 0)),
                delivered(2, 2, 1, new RaftMessage.AppendReply(1, true, 0, 0))), bootstraps, 2, 1);
        assertEquals(List.of(0L, 0L, 1L), values(spare, Series.CONFIRMED));
    }

    private void aLeaderIsConfirmedByWhatItHeardWithinTheWindow() {
        // n1 stands at t=1 and wins n2's vote at t=2. With a window of 5 ticks, n2's vote confirms it at ticks 2 to 6.
        // n3's refusal at t=9 counts too (it accepts the leader): confirmed at 9 to 13.
        var timeline = Timeline.of(List.of(
                state(1, 1, 1, Role.CANDIDATE),
                delivered(2, 2, 1, new RaftMessage.VoteReply(1, true)),
                state(2, 1, 1, Role.LEADER),
                delivered(9, 3, 1, new RaftMessage.AppendReply(1, false, 0, 0))), THREE, 14, 5);
        assertEquals(List.of(0L, 0L, 1L, 1L, 1L, 1L, 1L, 0L, 0L, 1L, 1L, 1L, 1L, 1L, 0L), values(timeline, Series.CONFIRMED));
        assertEquals(OptionalLong.of(0), timeline.metric(TimeMetric.UNAVAILABLE_TICKS));
        assertEquals(OptionalLong.of(3), timeline.metric(TimeMetric.UNCONFIRMED_TICKS));
        // With a window of one tick only the tick of each delivery is confirmed.
        var narrow = Timeline.of(List.of(
                state(1, 1, 1, Role.CANDIDATE),
                delivered(2, 2, 1, new RaftMessage.VoteReply(1, true)),
                state(2, 1, 1, Role.LEADER)), THREE, 3, 1);
        assertEquals(List.of(0L, 0L, 1L, 0L), values(narrow, Series.CONFIRMED));
        assertThrows(IllegalArgumentException.class, () -> Timeline.of(List.of(), THREE, 3, 0));
        // Never confirmed: the metric is missing.
        var never = Timeline.of(List.of(state(1, 1, 1, Role.LEADER)), THREE, 3, 5);
        assertEquals(OptionalLong.empty(), never.metric(TimeMetric.UNCONFIRMED_TICKS));
        assertEquals(OptionalLong.of(0), never.metric(TimeMetric.UNAVAILABLE_TICKS));
    }

    private void onlyAcceptingMessagesOfTheLeadersTermConfirm() {
        // n1 leads term 2 from t=1. A refused vote, a reply of term 1, a reply of term 3 (which deposes, not
        // confirms), a message that is not a reply, and a reply from a server outside the membership leave it
        // unconfirmed; so does a reply heard in an earlier term.
        var timeline = Timeline.of(List.of(
                state(1, 1, 2, Role.LEADER),
                delivered(2, 2, 1, new RaftMessage.VoteReply(2, false)),
                delivered(3, 2, 1, new RaftMessage.AppendReply(1, true, 0, 0)),
                delivered(4, 3, 1, new RaftMessage.AppendReply(3, false, 0, 0)),
                delivered(5, 2, 1, new RaftMessage.RequestVote(2, 0, 0)),
                delivered(6, 4, 1, new RaftMessage.AppendReply(2, true, 0, 0))), THREE, 7, 5);
        assertEquals(List.of(0L, 0L, 0L, 0L, 0L, 0L, 0L, 0L), values(timeline, Series.CONFIRMED));
        assertEquals(OptionalLong.empty(), timeline.metric(TimeMetric.UNCONFIRMED_TICKS));
        // Heard in term 1, then leading term 3: what it heard before does not carry over.
        var later = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER),
                delivered(1, 2, 1, new RaftMessage.AppendReply(1, true, 0, 0)),
                state(2, 1, 3, Role.LEADER)), THREE, 3, 5);
        assertEquals(List.of(0L, 1L, 0L, 0L), values(later, Series.CONFIRMED));
        // A crash forgets what the leader heard.
        var crashed = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER),
                delivered(1, 2, 1, new RaftMessage.AppendReply(1, true, 0, 0)),
                new TraceEvent.Crashed(new SimTime(2), n(1)),
                new TraceEvent.Recovered(new SimTime(3), n(1))), THREE, 3, 5);
        assertEquals(List.of(0L, 1L, 0L, 0L), values(crashed, Series.CONFIRMED));
    }

    private void aConfirmedLeaderIsAvailableToo() {
        // n1 hears from n2 at t=1, then is cut off with n2 from n3, n4, n5: not available, so not confirmed,
        // although it heard within the window. A reply from n4 confirms nothing while n1 is on the small side.
        var timeline = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER),
                delivered(1, 2, 1, new RaftMessage.AppendReply(1, true, 0, 0)),
                delivered(1, 3, 1, new RaftMessage.AppendReply(1, true, 0, 0)),
                new TraceEvent.Partitioned(new SimTime(2), List.of(n(1), n(2)), List.of(n(3), n(4), n(5)))), FIVE, 3, 5);
        assertEquals(List.of(0L, 1L, 0L, 0L), values(timeline, Series.AVAILABLE));
        assertEquals(List.of(0L, 1L, 0L, 0L), values(timeline, Series.CONFIRMED));
        // Of five, the leader and one reply are two: not a majority.
        var two = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER),
                delivered(1, 2, 1, new RaftMessage.AppendReply(1, true, 0, 0))), FIVE, 1, 5);
        assertEquals(List.of(0L, 0L), values(two, Series.CONFIRMED));
        assertEquals(List.of(0L, 1L), values(two, Series.AVAILABLE));
    }

    private void aRunsWindowIsItsMinimumElectionTimeout() {
        // A five-server cluster with timeouts 20 to 40 under 300 per mille loss: the run's timeline confirms by
        // what its leader heard in the last 20 ticks, which here differs from a window of 40.
        var config = new chronos.consensus.RaftConfig(20, 40, 8);
        var cluster = new chronos.consensus.RaftCluster(chronos.network.Topology.fullMesh(5, 2), config,
                new chronos.network.NetworkConditions(2, 0, 300));
        long events = cluster.network().runUntil(new SimTime(300), 1_000_000);
        var trace = cluster.network().trace();
        long end = cluster.network().now().ticks();
        var fromRun = Timeline.of(new ScenarioRun(cluster, events));
        var minimum = Timeline.of(trace, cluster.members(), end, 20);
        var maximum = Timeline.of(trace, cluster.members(), end, 40);
        assertEquals(minimum.metric(TimeMetric.UNCONFIRMED_TICKS), fromRun.metric(TimeMetric.UNCONFIRMED_TICKS));
        assertEquals(values(minimum, Series.CONFIRMED), values(fromRun, Series.CONFIRMED));
        assertTrue(!values(maximum, Series.CONFIRMED).equals(values(minimum, Series.CONFIRMED)));
    }

    private void aLeaderCommitsWhileItAppliedAClientCommandWithinTheWindow() {
        // ADR-0031, window 5. n1 leads term 1 from t=1 and applies its no-op at t=2, which is no client command.
        // It applies x=1 at t=3: committing at 3 to 7 (3 > t - 5). n2, a follower, applies x=1 at t=9, which is not
        // the leader's commit. n1 applies x=2 at t=10: committing at 10 to 14. Stalled at t=8 and 9.
        var timeline = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER), state(1, 2, 1, Role.FOLLOWER),
                applied(2, 1, 1, 1, RaftNode.NOOP),
                applied(3, 1, 2, 1, "x=1"),
                applied(9, 2, 2, 1, "x=1"),
                applied(10, 1, 3, 1, "x=2")), THREE, 14, 5);
        assertEquals(List.of(0L, 0L, 0L, 1L, 1L, 1L, 1L, 1L, 0L, 0L, 1L, 1L, 1L, 1L, 1L), values(timeline, Series.COMMITTING));
        // Nothing was delivered, so the leader is never confirmed: committing is not derived from confirmed.
        assertEquals(Collections.nCopies(15, 0L), values(timeline, Series.CONFIRMED));
        assertEquals(OptionalLong.of(2), timeline.metric(TimeMetric.STALLED_TICKS));
        assertEquals(OptionalLong.of(2), timeline.metric(TimeMetric.LONGEST_STALL));
        // With a window of one tick only the tick of the leader's apply counts.
        var narrow = Timeline.of(List.of(state(1, 1, 1, Role.LEADER), applied(3, 1, 2, 1, "x=1")), THREE, 4, 1);
        assertEquals(List.of(0L, 0L, 0L, 1L, 0L), values(narrow, Series.COMMITTING));
    }

    private void onlyClientCommandsOfTheLeadersOwnTermCount() {
        // n1 leads term 2 from t=1, window 2. A configuration entry (t=2), a registration (t=3), and a keep-alive
        // (t=4) are no client commands; x=1 of term 1, applied underneath at t=5, is not of n1's own term. So no
        // tick is committing, and both stall metrics are missing.
        var config = new TraceEvent.Observed(new SimTime(2), n(1),
                new EntryApplied(2, 2, RaftNode.CONFIG, null, false, Membership.of(THREE)));
        var timeline = Timeline.of(List.of(
                state(1, 1, 2, Role.LEADER), config,
                applied(3, 1, 3, 2, RaftNode.REGISTER),
                applied(4, 1, 4, 2, RaftNode.KEEPALIVE),
                applied(5, 1, 1, 1, "x=1")), THREE, 6, 2);
        assertEquals(Collections.nCopies(7, 0L), values(timeline, Series.COMMITTING));
        assertEquals(OptionalLong.empty(), timeline.metric(TimeMetric.STALLED_TICKS));
        assertEquals(OptionalLong.empty(), timeline.metric(TimeMetric.LONGEST_STALL));
        // A new term forgets the last commit: n1 commits x=1 at t=2 in term 1 and leads term 2 from t=3.
        var newTerm = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER), applied(2, 1, 2, 1, "x=1"), state(3, 1, 2, Role.LEADER)), THREE, 3, 5);
        assertEquals(List.of(0L, 0L, 1L, 0L), values(newTerm, Series.COMMITTING));
        // So does a crash. Recovered at t=4 with no new observation, n1 still counts as an available leader
        // (the replay saw nothing else), but its commit of t=2 was forgotten at the crash.
        var crashed = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER), applied(2, 1, 2, 1, "x=1"),
                new TraceEvent.Crashed(new SimTime(3), n(1)), new TraceEvent.Recovered(new SimTime(4), n(1))), THREE, 4, 5);
        assertEquals(List.of(0L, 1L, 1L, 0L, 1L), values(crashed, Series.AVAILABLE));
        assertEquals(List.of(0L, 0L, 1L, 0L, 0L), values(crashed, Series.COMMITTING));
        // A leader cut off alone from t=3 is not available, so not committing, though its commit is in the window.
        var cut = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER), applied(2, 1, 2, 1, "x=1"),
                new TraceEvent.Partitioned(new SimTime(3), List.of(n(1)), List.of(n(2), n(3)))), THREE, 4, 5);
        assertEquals(List.of(0L, 0L, 1L, 0L, 0L), values(cut, Series.COMMITTING));
    }

    private void stallsCountFromTheFirstCommittingTick() {
        // Window 3. n1 leads from t=1 and commits at t=4, 10, and 12: committing at 4 to 6 and 10 to 14. The ticks
        // before the first commit are not stalls; 7 to 9 (three) and 15 to 16 (two) are: five, the longest three.
        var timeline = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER),
                applied(4, 1, 1, 1, "a"), applied(10, 1, 2, 1, "b"), applied(12, 1, 3, 1, "c")), THREE, 16, 3);
        assertEquals(List.of(0L, 0L, 0L, 0L, 1L, 1L, 1L, 0L, 0L, 0L, 1L, 1L, 1L, 1L, 1L, 0L, 0L),
                values(timeline, Series.COMMITTING));
        assertEquals(OptionalLong.of(5), timeline.metric(TimeMetric.STALLED_TICKS));
        assertEquals(OptionalLong.of(3), timeline.metric(TimeMetric.LONGEST_STALL));
        // Committing from t=2 to the end (window 5, end 3): no stall at all.
        var steady = Timeline.of(List.of(state(1, 1, 1, Role.LEADER), applied(2, 1, 1, 1, "a")), THREE, 3, 5);
        assertEquals(OptionalLong.of(0), steady.metric(TimeMetric.STALLED_TICKS));
        assertEquals(OptionalLong.of(0), steady.metric(TimeMetric.LONGEST_STALL));
    }

    private void aCommitCanOutlastTheRepliesItRestedOn() {
        // ADR-0031: committing does not imply confirmed. Five servers, window 10; n1 leads term 1 from t=1. n2's
        // reply storing index 2 arrives at t=10 and n3's at t=18, when n1 commits x=1 at index 2 (n1, n2, n3 are a
        // majority). Confirmed at t=18 and 19 only: from t=20 n2's reply is outside the window, and n1 and n3 are
        // two of five. The commit counts to t=27, so the leader is committing but unconfirmed at t=20 to 27.
        var timeline = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER),
                delivered(10, 2, 1, new RaftMessage.AppendReply(1, true, 2, 0)),
                delivered(18, 3, 1, new RaftMessage.AppendReply(1, true, 2, 0)),
                applied(18, 1, 2, 1, "x=1")), FIVE, 28, 10);
        var confirmed = values(timeline, Series.CONFIRMED);
        var committing = values(timeline, Series.COMMITTING);
        for (int tick = 0; tick <= 28; tick++) {
            assertEquals(tick == 18 || tick == 19 ? 1L : 0L, (long) confirmed.get(tick));
            assertEquals(tick >= 18 && tick <= 27 ? 1L : 0L, (long) committing.get(tick));
        }
        assertEquals(OptionalLong.of(1), timeline.metric(TimeMetric.STALLED_TICKS));
        assertEquals(OptionalLong.of(9), timeline.metric(TimeMetric.UNCONFIRMED_TICKS));
    }

    private void committingIsNeverAboveAvailableInRunsWithAWriter() {
        // Five servers (timeouts 20-40, heartbeat 8, latency 2) and a client n6 handed x=i at t=10i for i = 1 to 39,
        // with a window of 39 that never binds; seeds 1 to 3 at 0 and 300 per mille, to t=400. At every tick
        // committing and confirmed are at most available. Without loss the leader commits every 10 ticks from its
        // first client command, so nothing stalls and the last tick is committing. This is the writer scripts'
        // policy, but here the inputs come before the timers of their tick, so under loss these runs differ from
        // the scripts' (ADR-0031).
        var config = new RaftConfig(20, 40, 8);
        var servers = List.of(n(1), n(2), n(3), n(4), n(5));
        for (int loss : List.of(0, 300)) {
            for (long seed = 1; seed <= 3; seed++) {
                var client = new RaftClient(servers, List.of(),
                        ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 40).withWindow(39));
                var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), config,
                        new NetworkConditions(seed, 0, loss), Map.of(n(6), client));
                for (int write = 1; write <= 39; write++) {
                    cluster.network().scheduleInput(new SimTime(10L * write), n(6), new ClientCommand("x=" + write));
                }
                long events = cluster.network().runUntil(new SimTime(400), 2_000_000);
                var timeline = Timeline.of(new ScenarioRun(cluster, events));
                assertEquals(400L, timeline.end());
                for (long tick = 0; tick <= timeline.end(); tick++) {
                    long available = timeline.value(Series.AVAILABLE, tick);
                    assertTrue(timeline.value(Series.COMMITTING, tick) <= available);
                    assertTrue(timeline.value(Series.CONFIRMED, tick) <= available);
                }
                if (loss == 0) {
                    assertEquals(OptionalLong.of(0), timeline.metric(TimeMetric.STALLED_TICKS));
                    assertEquals(1L, timeline.value(Series.COMMITTING, 400));
                }
            }
        }
    }

    private void onlyANewTermOrACrashForgetsACommit() {
        // ADR-0031 item 1: a new term or a crash forgets a leader's commit, nothing else does. Five servers, window 10.
        // n1 leads term 1 from t=1 and commits x=1 at t=2: committing at 2 to 11, through a partition that leaves it
        // with the majority (t=4), the heal (t=6), and its adoption of a membership without n5 (t=8). n5, outside that
        // membership, stands for term 2 at t=9: n1 stays available, and its later commits are still of its own term
        // (term 1), whatever the highest term is. A copy of x=1 that the session ignores (t=12) and a request of an
        // expired session (t=22) committed, so they count: committing at 12 to 31. The stall from t=32 to the end
        // (t=34) also counts the ticks after n1 crashes at t=33, when no leader is available: 3 ticks, all one stall.
        var timeline = Timeline.of(List.of(
                state(1, 1, 1, Role.LEADER),
                applied(2, 1, 2, 1, "x=1"),
                new TraceEvent.Partitioned(new SimTime(4), List.of(n(4), n(5)), List.of(n(1), n(2), n(3))),
                new TraceEvent.Healed(new SimTime(6)),
                new TraceEvent.Observed(new SimTime(8), n(1), new MembershipAdopted(3, Membership.of(List.of(n(1), n(2),
                        n(3), n(4))))),
                state(9, 5, 2, Role.CANDIDATE),
                new TraceEvent.Observed(new SimTime(12), n(1), new EntryApplied(4, 1, "x=1", new RequestId(n(6), 1), true)),
                new TraceEvent.Observed(new SimTime(22), n(1), new EntryApplied(5, 1, "y=2", new RequestId(n(6), 2), false,
                        null, true, 0)),
                new TraceEvent.Crashed(new SimTime(33), n(1))), FIVE, 34, 10);
        for (long tick = 0; tick <= 34; tick++) {
            assertEquals(tick >= 2 && tick <= 31 ? 1L : 0L, timeline.value(Series.COMMITTING, tick));
            assertEquals(tick >= 1 && tick <= 32 ? 1L : 0L, timeline.value(Series.AVAILABLE, tick));
        }
        assertEquals(OptionalLong.of(3), timeline.metric(TimeMetric.STALLED_TICKS));
        assertEquals(OptionalLong.of(3), timeline.metric(TimeMetric.LONGEST_STALL));
    }
}
