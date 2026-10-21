package chronos.app;

import chronos.consensus.EntryApplied;
import chronos.consensus.RaftConfig;
import chronos.consensus.SnapshotInstalled;
import chronos.consensus.SnapshotTaken;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.List;
import java.util.stream.Stream;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The catch-up demo (ADR-0020): a server recovers far behind, with or without snapshots. */
public final class CatchUpScenarioTest {
    private static final List<RaftConfig> ALL = List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true),
            RaftScenario.CONFIG.withCheckQuorum(true), RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true));
    private static final NodeId N2 = new NodeId(2);
    private static final RaftConfig COMPACTING = RaftScenario.CONFIG.withSnapshotThreshold(8);

    public static List<TestCase> cases() {
        var suite = new CatchUpScenarioTest();
        return List.of(
                new TestCase("CatchUpScenarioTest.withoutSnapshotsTheMissedEntriesAreResent", suite::withoutSnapshotsTheMissedEntriesAreResent),
                new TestCase("CatchUpScenarioTest.withSnapshotsOneInstallReplacesThem", suite::withSnapshotsOneInstallReplacesThem),
                new TestCase("CatchUpScenarioTest.everyThresholdOverSeedsAndConfigurations", suite::everyThresholdOverSeedsAndConfigurations),
                new TestCase("CatchUpScenarioTest.runsOnOtherClusterSizesAndTimings", suite::runsOnOtherClusterSizesAndTimings),
                new TestCase("CatchUpScenarioTest.renderingRepeatsAndSummarizes", suite::renderingRepeatsAndSummarizes)
        );
    }

    /** Indexes {@code node} applied from {@code from} on, in trace order. */
    private static List<Long> appliedBy(CatchUpScenario.Run run, NodeId node, long from) {
        return run.cluster().network().trace().stream()
                .filter(event -> event.time().ticks() >= from
                        && event instanceof TraceEvent.Observed(_, NodeId at, EntryApplied _) && at.equals(node))
                .map(event -> ((EntryApplied) ((TraceEvent.Observed) event).observation()).index()).toList();
    }

    private static List<Long> metrics(CatchUpScenario.Run run) {
        var metrics = RunMetrics.of(new ScenarioRun(run.cluster(), run.events()));
        return Stream.of(Metric.SNAPSHOTS_TAKEN, Metric.SNAPSHOTS_SENT, Metric.SNAPSHOTS_INSTALLED, Metric.ENTRIES_SENT,
                Metric.MAX_LOG).map(metric -> metrics.get(metric).orElseThrow()).toList();
    }

    private void withoutSnapshotsTheMissedEntriesAreResent() {
        var run = CatchUpScenario.run(RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(new NodeId(1), run.leader());
        assertEquals(N2, run.crashed());
        assertEquals(new SimTime(60), run.crashAt());
        // n2 stored three entries before its crash and applies all 37 again after recovering at t=300.
        var applied = appliedBy(run, N2, 300);
        assertEquals(37, applied.size());
        assertEquals(1L, (long) applied.getFirst());
        assertTrue(run.cluster().converged());
        assertEquals(List.of(), run.cluster().violations());
        assertEquals(36L, HandoverScenario.completed(run.cluster()));
        // Hand-checked: no snapshot, 881 entries carried (most to n2 while it was down), and full logs.
        assertEquals(List.of(0L, 0L, 0L, 881L, 37L), metrics(run));
    }

    private void withSnapshotsOneInstallReplacesThem() {
        var run = CatchUpScenario.run(COMPACTING, NetworkConditions.FIXED);
        // The same schedule: n2 recovers at t=300, and the snapshot the leader sent at t=299 arrives at t=301.
        assertEquals(N2, run.crashed());
        var installs = run.cluster().network().trace().stream()
                .filter(event -> event instanceof TraceEvent.Observed(_, _, SnapshotInstalled _)).toList();
        assertEquals(List.of(new TraceEvent.Observed(new SimTime(301), N2, new SnapshotInstalled(24, 1))), installs);
        // It never applies what the snapshot covers.
        var applied = appliedBy(run, N2, 300);
        assertEquals(25L, (long) applied.getFirst());
        assertEquals(13, applied.size());
        // Every server keeps the same four keys, from its own snapshot at 32 and the five entries after it.
        for (NodeId member : run.cluster().members()) {
            var node = run.cluster().node(member);
            assertEquals(32L, node.snapshotIndex());
            assertEquals(5, node.log().size());
            assertEquals(37L, node.executedCount());
        }
        assertEquals(4, run.cluster().node(N2).snapshot().orElseThrow().values().size());
        assertTrue(run.cluster().converged());
        assertEquals(List.of(), run.cluster().violations());
        assertEquals(36L, HandoverScenario.completed(run.cluster()));
        // Hand-checked: four snapshots on each server but n2, which took one; 45 InstallSnapshots, all to n2 from
        // t=107 to t=302 (one per heartbeat or new write while it lagged); 282 entries carried; logs of five.
        assertEquals(17L, run.cluster().network().trace().stream()
                .filter(event -> event instanceof TraceEvent.Observed(_, _, SnapshotTaken _)).count());
        assertEquals(List.of(17L, 45L, 1L, 282L, 5L), metrics(run));
    }

    private void everyThresholdOverSeedsAndConfigurations() {
        for (RaftConfig config : ALL) {
            for (int threshold : List.of(0, 1, 8)) {
                for (long seed = 1; seed <= 6; seed++) {
                    for (var conditions : List.of(new NetworkConditions(seed, 0, 0), new NetworkConditions(seed, 2, 100))) {
                        var run = CatchUpScenario.run(config.withSnapshotThreshold(threshold), conditions);
                        assertEquals(List.of(), run.cluster().violations());
                        if (conditions.lossPerMille() == 0) {
                            assertTrue(run.cluster().converged());
                            assertEquals(36L, HandoverScenario.completed(run.cluster()));
                        }
                    }
                }
            }
        }
    }

    private void runsOnOtherClusterSizesAndTimings() {
        var timing = new RaftConfig(30, 50, 10);
        var three = CatchUpScenario.run(3, 3, timing.withSnapshotThreshold(4), NetworkConditions.FIXED);
        assertEquals(3, three.cluster().members().size());
        assertEquals(new NodeId(4), three.client());
        assertEquals(List.of(), three.cluster().violations());
        // At latency 3 a write takes longer than the ten ticks between writes, so the writer is still behind at the
        // end, with or without snapshots; compaction changes where the logs start, not how far they reach.
        var uncompacted = CatchUpScenario.run(3, 3, timing, NetworkConditions.FIXED);
        for (NodeId member : three.cluster().members()) {
            assertEquals(uncompacted.cluster().node(member).lastIndex(), three.cluster().node(member).lastIndex());
            assertEquals(uncompacted.cluster().node(member).appliedIndex(), three.cluster().node(member).appliedIndex());
        }
        assertEquals(32L, three.cluster().node(three.crashed()).snapshotIndex());
        var seven = CatchUpScenario.run(7, 2, RaftScenario.CONFIG.withSnapshotThreshold(4), NetworkConditions.FIXED);
        assertEquals(7, seven.cluster().members().size());
        assertTrue(seven.cluster().converged());
        // Two servers cannot lose one and keep a majority.
        assertEquals("raft-catch-up needs at least 3 nodes, not 2", assertThrows(IllegalArgumentException.class,
                () -> CatchUpScenario.run(2, 2, RaftScenario.CONFIG, NetworkConditions.FIXED)).getMessage());
    }

    private void renderingRepeatsAndSummarizes() {
        assertEquals(List.of("a=1", "b=2", "c=3", "d=4", "a=5"),
                Stream.of(0, 1, 2, 3, 4).map(CatchUpScenario::command).toList());
        var first = CatchUpScenario.render(COMPACTING, NetworkConditions.FIXED);
        assertEquals(first, CatchUpScenario.render(COMPACTING, NetworkConditions.FIXED));
        assertTrue(first.getFirst().contains(" scenario=raft-catch-up-snapshot8 nodes=6 "));
        assertEquals("# catch-up leader=n1 crash=n2@60 recover=n2@300 snapshots-taken=17 installed=n2@301:24"
                + " entries-sent=282 max-log=5 writes=36/36 leaders=term1:n1 converged=yes invariants=ok", first.getLast());
        assertTrue(first.contains("# node n2 up term=1 role=FOLLOWER commit=37 applied=37 snapshot=Snapshot[index=32, term=1,"
                + " values={a=29, b=30, c=31, d=28}, sessions={n6:1-31}, executed=32] log=1:d=32,1:a=33,1:b=34,1:c=35,1:d=36"));
        var plain = CatchUpScenario.render(RaftScenario.CONFIG.withPreVote(true), NetworkConditions.FIXED);
        assertTrue(plain.getFirst().contains(" scenario=raft-catch-up-prevote nodes=6 "));
        assertTrue(plain.getLast().contains(" snapshots-taken=0 installed=none "));
        assertFalse(plain.stream().anyMatch(line -> line.startsWith("# node") && line.contains("snapshot=")));
    }
}
