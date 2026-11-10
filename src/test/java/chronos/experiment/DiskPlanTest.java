package chronos.experiment;

import chronos.consensus.DiskRestored;
import chronos.consensus.EntryApplied;
import chronos.consensus.Halted;
import chronos.consensus.LogEntry;
import chronos.consensus.Membership;
import chronos.consensus.RaftConfig;
import chronos.consensus.RaftInvariants;
import chronos.consensus.RaftMessage;
import chronos.consensus.RaftNode;
import chronos.consensus.RaftState;
import chronos.consensus.Role;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.Observation;
import chronos.network.TraceEvent;
import chronos.testing.TestSupport.TestCase;
import java.util.EnumMap;
import java.util.List;
import java.util.Map;
import java.util.OptionalLong;
import java.util.TreeMap;
import static chronos.testing.TestSupport.*;

/** ADR-0038: a disk in cluster lines, the disk metrics from a hand-built trace, and a timeline that allows a split. */
public final class DiskPlanTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);

    public static List<TestCase> cases() {
        var suite = new DiskPlanTest();
        return List.of(
                new TestCase("DiskPlanTest.clusterLinesNameADiskItsRuleAndTears", suite::clusterLinesNameADiskItsRuleAndTears),
                new TestCase("DiskPlanTest.diskMetricsCountWhatTheTraceShows", suite::diskMetricsCountWhatTheTraceShows),
                new TestCase("DiskPlanTest.aTimelineAllowsASplitOnlyAfterLostWrites", suite::aTimelineAllowsASplitOnlyAfterLostWrites)
        );
    }

    private void clusterLinesNameADiskItsRuleAndTears() {
        var shape = ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 disk=4 persist=later torn=on");
        assertEquals("nodes=5 timeout=20-40 heartbeat=8 disk=4 persist=later torn=on", shape.format());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "disk", "persist", "torn"), shape.columns());
        assertEquals(List.of("5", "20", "40", "8", "4", "later", "on"), shape.cells());
        assertEquals("n5-t20-40-h8-disk4-later-torn", shape.tag());
        var plain = ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 disk=2");
        assertEquals("nodes=5 timeout=20-40 heartbeat=8 disk=2", plain.format());
        assertEquals(List.of("5", "20", "40", "8", "2", "first", "off"), plain.cells());
        // Writing persist=first and torn=off is allowed and means the same.
        assertEquals(plain, ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 disk=2 persist=first torn=off"));
        // The disk comes last, after every other field; persist and torn need it; a disk syncs in at least a tick.
        assertEquals("nodes=5 timeout=20-40 heartbeat=8 latency=3 expiry=60 disk=4",
                ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=3 expiry=60 disk=4").format());
        for (String bad : List.of("nodes=5 timeout=20-40 heartbeat=8 persist=later",
                "nodes=5 timeout=20-40 heartbeat=8 persist=first",
                "nodes=5 timeout=20-40 heartbeat=8 torn=on", "nodes=5 timeout=20-40 heartbeat=8 disk=0",
                "nodes=5 timeout=20-40 heartbeat=8 disk=4 latency=3", "nodes=5 timeout=20-40 heartbeat=8 disk=4 persist=now")) {
            assertThrows(IllegalArgumentException.class, () -> ClusterShape.parse(bad));
        }
        // The line's disk replaces the scenario's, with the line's rule; without one the scenario keeps its own.
        var scenario = new RaftConfig(20, 40, 8).withDiskDelay(9).withPersistLater(true).withTornWrites(true);
        assertEquals(new RaftConfig(20, 40, 8).withDiskDelay(2), plain.applyTo(scenario));
        assertEquals(scenario, ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8").applyTo(scenario));
        // Every line names a disk or none does.
        assertThrows(IllegalArgumentException.class, () -> ExperimentPlan.parse(String.join("\n",
                "# chronos-experiment/1 name=p", "scenario raft", "cluster nodes=5 timeout=20-40 heartbeat=8 disk=2",
                "cluster nodes=3 timeout=20-40 heartbeat=8", "seeds 1-2", "conditions jitter=0 loss=0")));
        var plan = ExperimentPlan.parse(String.join("\n", "# chronos-experiment/1 name=p", "scenario raft",
                "cluster nodes=5 timeout=20-40 heartbeat=8 disk=2", "cluster nodes=5 timeout=20-40 heartbeat=8 disk=2 persist=later",
                "seeds 1-2", "conditions jitter=0 loss=0", "metrics disk"));
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "disk", "persist", "torn"),
                plan.clusterColumns());
        assertTrue(plan.measures(Metric.Group.DISK));
    }

    private void diskMetricsCountWhatTheTraceShows() {
        // Votes: n1 grants n2, n3, and n4 in term 1 (two beyond the first), n3 grants n2 twice (one candidate), n2 refuses n1
        // and grants n3 (one grant). Leaderships: n2 then n3 lead term 1 (n2's second note is the same leadership), n1
        // leads term 3, crashes, and leads it again, n2 leads term 4 once: terms 1 and 3 started twice. Applies: index 1
        // twice with 1:a, index 2 with 1:b and then 2:noop twice: one index replaced. Two sync firings and a heartbeat;
        // restores losing 3 and 2; one halt.
        var trace = new java.util.ArrayList<TraceEvent>();
        trace.add(sent(1, N1, N2, new RaftMessage.VoteReply(1, true)));
        trace.add(sent(2, N1, N3, new RaftMessage.VoteReply(1, true)));
        trace.add(sent(2, N1, N4, new RaftMessage.VoteReply(1, true)));
        trace.add(sent(2, N3, N2, new RaftMessage.VoteReply(1, true)));
        trace.add(sent(3, N3, N2, new RaftMessage.VoteReply(1, true)));
        trace.add(sent(3, N2, N1, new RaftMessage.VoteReply(1, false)));
        trace.add(sent(3, N2, N3, new RaftMessage.VoteReply(1, true)));
        trace.add(note(4, N2, new RaftState(1, Role.LEADER, N2, N2)));
        trace.add(note(5, N3, new RaftState(1, Role.LEADER, N3, N3)));
        trace.add(note(5, N2, new RaftState(1, Role.LEADER, N2, N2)));
        trace.add(note(5, N1, new RaftState(3, Role.LEADER, N1, N1)));
        trace.add(new TraceEvent.Crashed(new SimTime(5), N1));
        trace.add(note(6, N1, new RaftState(3, Role.LEADER, N1, N1)));
        trace.add(note(6, N2, new RaftState(4, Role.LEADER, N2, N2)));
        trace.add(note(6, N1, EntryApplied.of(1, new LogEntry(1, "a"), false, false)));
        trace.add(note(6, N1, EntryApplied.of(2, new LogEntry(1, "b"), false, false)));
        trace.add(note(7, N2, EntryApplied.of(1, new LogEntry(1, "a"), false, false)));
        trace.add(note(7, N2, EntryApplied.of(2, new LogEntry(2, RaftNode.NOOP), false, false)));
        trace.add(note(8, N3, EntryApplied.of(2, new LogEntry(2, RaftNode.NOOP), false, false)));
        trace.add(new TraceEvent.TimerFired(new SimTime(8), N1, RaftNode.SYNC_TIMER));
        trace.add(new TraceEvent.TimerFired(new SimTime(9), N1, RaftNode.SYNC_TIMER));
        trace.add(new TraceEvent.TimerFired(new SimTime(9), N2, RaftNode.HEARTBEAT_TIMER));
        trace.add(note(10, N1, new DiskRestored(1, 3, 1, null, 2)));
        trace.add(note(10, N2, new DiskRestored(0, 2, 1, N2, 2)));
        trace.add(note(11, N3, new Halted("Two leaders in term 1: n3 and n2")));
        var values = new EnumMap<Metric, OptionalLong>(Metric.class);
        RunMetrics.disk(trace, values);
        assertEquals(Map.of(Metric.SYNCS, OptionalLong.of(2), Metric.WRITES_LOST, OptionalLong.of(5),
                Metric.DOUBLE_VOTES, OptionalLong.of(2), Metric.SPLIT_TERMS, OptionalLong.of(2),
                Metric.LOST_COMMITS, OptionalLong.of(1), Metric.HALTS, OptionalLong.of(1)), new TreeMap<>(values));
        // One grant, one leadership, and one apply give nothing.
        var none = new EnumMap<Metric, OptionalLong>(Metric.class);
        RunMetrics.disk(List.of(sent(1, N1, N2, new RaftMessage.VoteReply(1, true)),
                note(4, N2, new RaftState(1, Role.LEADER, N2, N2)),
                note(6, N1, EntryApplied.of(1, new LogEntry(1, "a"), false, false))), none);
        assertTrue(none.values().stream().allMatch(value -> value.getAsLong() == 0));
    }

    private static TraceEvent sent(long at, NodeId from, NodeId to, RaftMessage body) {
        return new TraceEvent.Sent(new SimTime(at), new Message(at, from, to, new SimTime(at), body));
    }

    private static TraceEvent note(long at, NodeId node, Observation observation) {
        return new TraceEvent.Observed(new SimTime(at), node, observation);
    }

    private void aTimelineAllowsASplitOnlyAfterLostWrites() {
        // n1 and n2 both lead term 1 from t=2 with every server up: two available leaders, which fail loudly unless a
        // server lost writes in a crash before (a DiskRestored note with a loss, at t=1); then no leader is available.
        var leaders = List.<TraceEvent>of(note(2, N1, new RaftState(1, Role.LEADER, N1, N1)),
                note(2, N2, new RaftState(1, Role.LEADER, N2, N2)), note(2, N3, new RaftState(1, Role.FOLLOWER, N1, N1)));
        var members = new TreeMap<NodeId, Membership>();
        for (NodeId node : List.of(N1, N2, N3)) {
            members.put(node, Membership.of(List.of(N1, N2, N3)));
        }
        assertThrows(IllegalStateException.class, () -> Timeline.of(leaders, members, 3, 20));
        var nothingLost = new java.util.ArrayList<TraceEvent>(List.of(note(1, N3, new DiskRestored(2, 0, 0, null, 0))));
        nothingLost.addAll(leaders);
        assertThrows(IllegalStateException.class, () -> Timeline.of(nothingLost, members, 3, 20));
        // A loss, then a restore that kept everything: the loss still counts (plan audit m9, X6).
        var lost = new java.util.ArrayList<TraceEvent>(List.of(note(1, N3, new DiskRestored(0, 2, 0, null, 0)),
                note(1, N2, new DiskRestored(2, 0, 0, null, 0))));
        lost.addAll(leaders);
        var split = Timeline.of(lost, members, 3, 20);
        assertEquals(List.of(0L, 0L), List.of(split.value(Series.AVAILABLE, 2), split.value(Series.AVAILABLE, 3)));
        assertEquals(2L, split.value(Series.LEADERS, 2));
        // The timeline leaves election safety to the monitor, which reports the split (plan audit m3); this hand-built
        // trace has no votes, so the monitor reports those missing too.
        assertTrue(RaftInvariants.violations(lost, 3).contains("t=2 n2: second leader in term 1 (first: n1)"));
    }
}
