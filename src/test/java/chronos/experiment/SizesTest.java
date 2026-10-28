package chronos.experiment;

import chronos.consensus.ClientCommand;
import chronos.consensus.EntryApplied;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.RaftMessage;
import chronos.consensus.RaftState;
import chronos.consensus.Role;
import chronos.consensus.SnapshotInstalled;
import chronos.consensus.SnapshotRestored;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import chronos.testing.TestSupport.TestCase;
import java.util.ArrayList;
import java.util.List;
import java.util.OptionalInt;
import java.util.OptionalLong;
import static chronos.testing.TestSupport.*;

/** ADR-0034 in plans: bandwidth and chunk in cluster lines, metrics sizes, and chunk replies in the timeline. */
public final class SizesTest {
    public static List<TestCase> cases() {
        var suite = new SizesTest();
        return List.of(
                new TestCase("SizesTest.clusterLinesNameABandwidthAndAChunkInOrder", suite::clusterLinesNameABandwidthAndAChunkInOrder),
                new TestCase("SizesTest.aClustersBandwidthJoinsEachRunsConditions", suite::aClustersBandwidthJoinsEachRunsConditions),
                new TestCase("SizesTest.catchUpTicksFollowEachRecovery", suite::catchUpTicksFollowEachRecovery),
                new TestCase("SizesTest.catchUpEndsAtTheIndexAppliedWhenTheServerRecovered",
                        suite::catchUpEndsAtTheIndexAppliedWhenTheServerRecovered),
                new TestCase("SizesTest.aChunkReplyIsHearingForTheConfirmedSeries", suite::aChunkReplyIsHearingForTheConfirmedSeries)
        );
    }

    private void clusterLinesNameABandwidthAndAChunkInOrder() {
        var shape = ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 bandwidth=2 snapshot=8 chunk=4 expiry=60");
        assertEquals(OptionalInt.of(2), shape.bandwidth());
        assertEquals(OptionalInt.of(4), shape.chunk());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "latency", "bandwidth", "snapshot", "chunk",
                "expiry"), shape.columns());
        assertEquals(List.of("5", "20", "40", "8", "2", "2", "8", "4", "60"), shape.cells());
        assertEquals("nodes=5 timeout=20-40 heartbeat=8 latency=2 bandwidth=2 snapshot=8 chunk=4 expiry=60", shape.format());
        assertEquals("n5-t20-40-h8-lat2-bw2-snap8-chunk4-exp60", shape.tag());
        assertEquals(shape, ClusterShape.parse(shape.format()));
        // The chunk reaches the configuration, keeping the anchor; the bandwidth reaches the conditions.
        RaftConfig applied = shape.applyTo(new RaftConfig(10, 20, 4).withSnapshotAnchor(true));
        assertEquals(4, applied.snapshotChunk());
        assertTrue(applied.snapshotAnchor());
        assertEquals(8, applied.snapshotThreshold());
        assertEquals(2, shape.applyTo(new NetworkConditions(7, 1, 50)).bandwidth());
        var plain = new ClusterShape(5, 20, 40, 8);
        assertEquals(new NetworkConditions(7, 1, 50), plain.applyTo(new NetworkConditions(7, 1, 50)));
        assertEquals(3, plain.applyTo(new RaftConfig(20, 40, 8).withSnapshotChunk(3)).snapshotChunk());
        // Out of order, or invalid, they are refused.
        assertThrows(IllegalArgumentException.class, () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 chunk=4 snapshot=8"));
        assertThrows(IllegalArgumentException.class, () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 bandwidth=-1"));
        assertThrows(IllegalArgumentException.class, () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 chunk=-1"));
    }

    private void aClustersBandwidthJoinsEachRunsConditions() {
        String base = "# chronos-experiment/1 name=x\nscenario a\nseeds 3\nconditions jitter=1 loss=50\n";
        var plan = ExperimentPlan.parse(base + "cluster nodes=3 timeout=20-40 heartbeat=8 bandwidth=2 chunk=4\n"
                + "cluster nodes=3 timeout=20-40 heartbeat=8 bandwidth=0 chunk=0\n");
        assertEquals(new NetworkConditions(3, 1, 50, 0, 2), plan.runs().get(0).conditions());
        assertEquals(new NetworkConditions(3, 1, 50, 0, 0), plan.runs().get(1).conditions());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "bandwidth", "chunk"), plan.clusterColumns());
        assertTrue(plan.format().contains("cluster nodes=3 timeout=20-40 heartbeat=8 bandwidth=2 chunk=4\n"));
        assertThrows(IllegalArgumentException.class, () -> ExperimentPlan.parse(base
                + "cluster nodes=3 timeout=20-40 heartbeat=8 bandwidth=2\ncluster nodes=5 timeout=20-40 heartbeat=8\n"));
        assertThrows(IllegalArgumentException.class, () -> ExperimentPlan.parse(base
                + "cluster nodes=3 timeout=20-40 heartbeat=8 chunk=2\ncluster nodes=5 timeout=20-40 heartbeat=8\n"));
        var measuring = ExperimentPlan.parse(base + "metrics sizes\nchart records_sent\n");
        assertTrue(measuring.measures(Metric.Group.SIZES));
        assertEquals(List.of(Metric.RECORDS_SENT, Metric.SNAPSHOT_RECORDS, Metric.CATCH_UP_TICKS),
                java.util.Arrays.stream(Metric.values()).filter(metric -> metric.group() == Metric.Group.SIZES).toList());
    }

    private void catchUpTicksFollowEachRecovery() {
        // Three servers, latency 1, seed 0. With no recovery the metric is 0, and without snapshots every record is
        // an entry. A server crashed again in the tick after its recovery cannot have caught up: the crash, scheduled
        // first, comes before any delivery of that tick, so the metric is missing. (CatchUpSizesTest pins its value.)
        var config = new RaftConfig(10, 20, 3);
        var quiet = new RaftCluster(Topology.fullMesh(3, 1), config, NetworkConditions.FIXED);
        var network = quiet.network();
        long events = network.runUntil(new SimTime(40), 10_000);
        NodeId leader = quiet.currentLeader().orElseThrow();
        network.scheduleInput(new SimTime(41), leader, new ClientCommand("x=1"));
        events += network.runUntil(new SimTime(50), 10_000);
        var metrics = RunMetrics.of(new ScenarioRun(quiet, events));
        assertEquals(OptionalLong.of(0), metrics.get(Metric.CATCH_UP_TICKS));
        assertEquals(metrics.get(Metric.ENTRIES_SENT), metrics.get(Metric.RECORDS_SENT));
        assertEquals(OptionalLong.of(0), metrics.get(Metric.SNAPSHOT_RECORDS));
        NodeId other = quiet.members().stream().filter(id -> !id.equals(leader)).findFirst().orElseThrow();
        network.scheduleCrash(new SimTime(52), other);
        network.scheduleRecover(new SimTime(60), other);
        network.scheduleCrash(new SimTime(61), other);
        events += network.runUntil(new SimTime(80), 10_000);
        assertEquals(OptionalLong.empty(), RunMetrics.of(new ScenarioRun(quiet, events)).get(Metric.CATCH_UP_TICKS));
    }

    private void catchUpEndsAtTheIndexAppliedWhenTheServerRecovered() {
        // A hand-built trace (the plan audit's m8): n1 applies 1, 2, and 3 by t=3; n3 recovers at t=5, when 3 is the
        // highest index applied, so its catch-up ends when it applies 3 (t=9), not 2 (t=7): 9 - 5 = 4 ticks. An
        // installed snapshot counts as applying its index. A recovery after which the run ends before the server gets
        // there, or a crash before it does, makes the metric missing.
        var members = List.of(new NodeId(1), new NodeId(2), new NodeId(3));
        var trace = new ArrayList<TraceEvent>();
        for (long index = 1; index <= 3; index++) {
            trace.add(applied(index, 1, index));
        }
        trace.add(new TraceEvent.Recovered(new SimTime(5), new NodeId(3)));
        trace.add(applied(7, 3, 2));
        trace.add(applied(9, 3, 3));
        assertEquals(OptionalLong.of(4), RunMetrics.catchUpTicks(trace, members));
        // n2 recovers at t=10 and installs a snapshot at 3 at t=12: 2 more ticks, 6 in all.
        trace.add(new TraceEvent.Recovered(new SimTime(10), new NodeId(2)));
        trace.add(new TraceEvent.Observed(new SimTime(12), new NodeId(2), new SnapshotInstalled(3, 1)));
        assertEquals(OptionalLong.of(6), RunMetrics.catchUpTicks(trace, members));
        var unfinished = new ArrayList<>(trace);
        unfinished.add(new TraceEvent.Recovered(new SimTime(15), new NodeId(1)));
        assertEquals(OptionalLong.empty(), RunMetrics.catchUpTicks(unfinished, members));
        var crashed = new ArrayList<>(unfinished);
        crashed.add(new TraceEvent.Crashed(new SimTime(16), new NodeId(1)));
        assertEquals(OptionalLong.empty(), RunMetrics.catchUpTicks(crashed, members));
        // A recovery of a server that is not a member (here n4) does not count.
        var other = new ArrayList<>(trace);
        other.add(new TraceEvent.Recovered(new SimTime(15), new NodeId(4)));
        assertEquals(OptionalLong.of(6), RunMetrics.catchUpTicks(other, members));
        // A server whose own snapshot holds the target has caught up when it restores it (the build audit's BA5): n1,
        // which applied 3, crashes at t=20 and restores its snapshot at 3 when it recovers at t=21: 0 more ticks.
        var restored = new ArrayList<>(trace);
        restored.add(new TraceEvent.Crashed(new SimTime(20), new NodeId(1)));
        restored.add(new TraceEvent.Recovered(new SimTime(21), new NodeId(1)));
        restored.add(new TraceEvent.Observed(new SimTime(21), new NodeId(1), new SnapshotRestored(3, 1)));
        assertEquals(OptionalLong.of(6), RunMetrics.catchUpTicks(restored, members));
    }

    private static TraceEvent applied(long tick, int node, long index) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(node),
                new EntryApplied(index, 1, "x=" + index, null, false, null));
    }

    private void aChunkReplyIsHearingForTheConfirmedSeries() {
        // n1 leads term 1 of three from t=1 and hears only n2's answers to chunks, at t=2 and t=4: with a window of 3
        // ticks it is confirmed at ticks 2-4 and 4-6, as with an AppendReply. An answer of another term (t=5) is not
        // hearing, so tick 7 is not confirmed.
        var trace = new ArrayList<TraceEvent>();
        trace.add(new TraceEvent.Observed(new SimTime(1), new NodeId(1), new RaftState(1, Role.LEADER, null, null)));
        trace.add(delivered(2, 2, 1, new RaftMessage.SnapshotReply(1, 6, 2)));
        trace.add(delivered(4, 2, 1, new RaftMessage.SnapshotReply(1, 6, 4)));
        trace.add(delivered(5, 2, 1, new RaftMessage.SnapshotReply(0, 6, 4))); // another term: not hearing
        var members = List.of(new NodeId(1), new NodeId(2), new NodeId(3));
        var timeline = Timeline.of(trace, members, 9, 3);
        var confirmed = new ArrayList<Long>();
        for (long tick = 0; tick <= 9; tick++) {
            confirmed.add(timeline.value(Series.CONFIRMED, tick));
        }
        assertEquals(List.of(0L, 0L, 1L, 1L, 1L, 1L, 1L, 0L, 0L, 0L), confirmed);
    }

    private static TraceEvent delivered(long tick, int from, int to, MessageBody body) {
        return new TraceEvent.Delivered(new SimTime(tick), new Message(tick, new NodeId(from), new NodeId(to),
                new SimTime(tick - 1), body));
    }
}
