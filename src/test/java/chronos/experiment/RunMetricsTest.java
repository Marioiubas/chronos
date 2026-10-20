package chronos.experiment;

import chronos.consensus.ClientCommand;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceFormat;
import java.util.List;
import java.util.OptionalLong;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** Metrics of hand-checked runs of the default cluster (n1 leads term 1 from t=27). */
public final class RunMetricsTest {
    static final RaftConfig CONFIG = new RaftConfig(20, 40, 8);
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);

    public static List<TestCase> cases() {
        var suite = new RunMetricsTest();
        return List.of(
                new TestCase("RunMetricsTest.countsMatchTheTraceAndTheRun", suite::countsMatchTheTraceAndTheRun),
                new TestCase("RunMetricsTest.missingLeaderAndUncommittedEntriesAreVisible", suite::missingLeaderAndUncommittedEntriesAreVisible),
                new TestCase("RunMetricsTest.everyMetricHasAValueSlot", suite::everyMetricHasAValueSlot),
                new TestCase("RunMetricsTest.finalTermIsTheHighestNotTheLastObserved", suite::finalTermIsTheHighestNotTheLastObserved),
                new TestCase("RunMetricsTest.equalCommandsAtDifferentIndexesAreDistinctEntries", suite::equalCommandsAtDifferentIndexesAreDistinctEntries)
        );
    }

    static RaftCluster cluster(NetworkConditions conditions) {
        return new RaftCluster(Topology.fullMesh(5, 2), CONFIG, conditions);
    }

    private static long value(RunMetrics metrics, Metric metric) {
        return metrics.get(metric).orElseThrow();
    }

    private void countsMatchTheTraceAndTheRun() {
        var cluster = cluster(NetworkConditions.FIXED);
        var network = cluster.network();
        long events = network.runUntil(new SimTime(40), 100_000);
        network.scheduleInput(new SimTime(40), N1, new ClientCommand("x=1"));
        network.scheduleInput(new SimTime(40), N2, new ClientCommand("y=2"));
        events += network.runUntil(new SimTime(60), 100_000);
        var metrics = RunMetrics.of(new ScenarioRun(cluster, events));
        // The footer counts the same trace with independent code.
        String footer = TraceFormat.footer(network, "horizon", events);
        assertTrue(footer.contains(" events=" + value(metrics, Metric.EVENTS) + " sent=" + value(metrics, Metric.SENT)
                + " delivered=" + value(metrics, Metric.DELIVERED) + " dropped=" + value(metrics, Metric.DROPPED) + " "));
        assertEquals(27L, value(metrics, Metric.FIRST_LEADER_TICK));
        assertEquals(1L, value(metrics, Metric.LEADER_TERMS));
        assertEquals(1L, value(metrics, Metric.FINAL_TERM));
        assertEquals(2L, value(metrics, Metric.COMMANDS));
        assertEquals(1L, value(metrics, Metric.REJECTED));
        assertEquals(1L, value(metrics, Metric.ACCEPTED));
        assertEquals(1L, value(metrics, Metric.APPLIED));
        assertEquals(0L, value(metrics, Metric.ACCEPTED_NOT_APPLIED));
        // x=1 commits at t=44; the t=51 heartbeat tells the followers, who apply it by t=53.
        assertEquals(1L, value(metrics, Metric.CONVERGED));
        assertEquals(0L, value(metrics, Metric.VIOLATIONS));
    }

    private void missingLeaderAndUncommittedEntriesAreVisible() {
        var early = cluster(NetworkConditions.FIXED);
        long events = early.network().runUntil(new SimTime(10), 100_000);
        var before = RunMetrics.of(new ScenarioRun(early, events));
        assertEquals(OptionalLong.empty(), before.get(Metric.FIRST_LEADER_TICK));
        assertEquals(0L, value(before, Metric.LEADER_TERMS));
        assertEquals(0L, value(before, Metric.FINAL_TERM));
        assertEquals(1L, value(before, Metric.CONVERGED));

        // The leader n1 is cut off with n2 and accepts a command it can never commit. On the
        // other side n3 and n5 both stand for term 2 at t=62 and split the vote (each needs
        // all three remaining votes); n5 wins term 3 at t=86. Leaders: term 1 and term 3.
        var split = cluster(NetworkConditions.FIXED);
        var network = split.network();
        events = network.runUntil(new SimTime(40), 100_000);
        network.schedulePartition(new SimTime(40), List.of(N1, N2));
        network.scheduleInput(new SimTime(41), N1, new ClientCommand("lost=1"));
        events += network.runUntil(new SimTime(120), 100_000);
        var metrics = RunMetrics.of(new ScenarioRun(split, events));
        // The first leader, not the latest (n5 at t=86).
        assertEquals(27L, value(metrics, Metric.FIRST_LEADER_TICK));
        assertEquals(1L, value(metrics, Metric.ACCEPTED));
        assertEquals(0L, value(metrics, Metric.APPLIED));
        assertEquals(1L, value(metrics, Metric.ACCEPTED_NOT_APPLIED));
        assertEquals(2L, value(metrics, Metric.LEADER_TERMS));
        assertEquals(3L, value(metrics, Metric.FINAL_TERM));
        assertEquals(0L, value(metrics, Metric.CONVERGED));
        assertEquals(0L, value(metrics, Metric.VIOLATIONS));
    }

    private void everyMetricHasAValueSlot() {
        var metrics = RunMetrics.of(new ScenarioRun(cluster(NetworkConditions.FIXED), 0));
        assertEquals(Metric.values().length, metrics.values().size());
        assertEquals(List.of(Metric.values()), List.copyOf(metrics.values().keySet()));
        // Not empty (EnumMap's own copy rejects an empty map) but incomplete.
        assertThrows(IllegalArgumentException.class,
                () -> new RunMetrics(java.util.Map.of(Metric.EVENTS, OptionalLong.of(1))));
        assertThrows(IllegalArgumentException.class, () -> new ScenarioRun(cluster(NetworkConditions.FIXED), -1));
        assertEquals(Metric.FIRST_LEADER_TICK, Metric.parse("first_leader_tick"));
        assertThrows(IllegalArgumentException.class, () -> Metric.parse("FIRST_LEADER_TICK"));
    }

    private void finalTermIsTheHighestNotTheLastObserved() {
        // n1 leads term 1 and crashes at t=40; n5 wins term 3 at t=86 (after a split vote in
        // term 2). n1 recovers at t=100 with its durable term 1, the trace's last observation.
        var cluster = cluster(NetworkConditions.FIXED);
        var network = cluster.network();
        network.scheduleCrash(new SimTime(40), N1);
        network.scheduleRecover(new SimTime(100), N1);
        long events = network.runUntil(new SimTime(100), 100_000);
        var last = network.trace().getLast();
        assertEquals("Observed[time=SimTime[ticks=100], node=n1, observation=RaftState[term=1, role=FOLLOWER, "
                + "votedFor=n1, leader=null]]", last.toString());
        var metrics = RunMetrics.of(new ScenarioRun(cluster, events));
        assertEquals(3L, value(metrics, Metric.FINAL_TERM));
        assertEquals(2L, value(metrics, Metric.LEADER_TERMS));
    }

    private void equalCommandsAtDifferentIndexesAreDistinctEntries() {
        var cluster = cluster(NetworkConditions.FIXED);
        var network = cluster.network();
        long events = network.runUntil(new SimTime(40), 100_000);
        network.scheduleInput(new SimTime(40), N1, new ClientCommand("x=1"));
        network.scheduleInput(new SimTime(41), N1, new ClientCommand("x=1"));
        events += network.runUntil(new SimTime(80), 100_000);
        var metrics = RunMetrics.of(new ScenarioRun(cluster, events));
        assertEquals(2L, value(metrics, Metric.ACCEPTED));
        assertEquals(2L, value(metrics, Metric.APPLIED));
        assertEquals(0L, value(metrics, Metric.ACCEPTED_NOT_APPLIED));
    }
}
