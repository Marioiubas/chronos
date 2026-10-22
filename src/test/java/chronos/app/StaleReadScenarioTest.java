package chronos.app;

import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.consensus.Reads;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The stale-read demo (ADR-0018): a reader cut off with the old leader while a writer writes elsewhere. */
public final class StaleReadScenarioTest {
    private static final List<RaftConfig> ALL = List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true),
            RaftScenario.CONFIG.withCheckQuorum(true), RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true));

    public static List<TestCase> cases() {
        var suite = new StaleReadScenarioTest();
        return List.of(
                new TestCase("StaleReadScenarioTest.theCutOffLeaderServesAStaleLocalRead", suite::theCutOffLeaderServesAStaleLocalRead),
                new TestCase("StaleReadScenarioTest.aReadIndexReadWaitsForTheHealAndSeesTheWrite", suite::aReadIndexReadWaitsForTheHealAndSeesTheWrite),
                new TestCase("StaleReadScenarioTest.readIndexIsNeverStaleOverSeedsAndConfigurations", suite::readIndexIsNeverStaleOverSeedsAndConfigurations),
                new TestCase("StaleReadScenarioTest.theDeadlineSendsTheSecondReadAnyway", suite::theDeadlineSendsTheSecondReadAnyway),
                new TestCase("StaleReadScenarioTest.theDeadlineMovesWithALateLeader", suite::theDeadlineMovesWithALateLeader),
                new TestCase("StaleReadScenarioTest.runsOnOtherClusterSizes", suite::runsOnOtherClusterSizes),
                new TestCase("StaleReadScenarioTest.renderingRepeatsAndSummarizes", suite::renderingRepeatsAndSummarizes),
                new TestCase("StaleReadScenarioTest.readMetricsOfTheHandCheckedRuns", suite::readMetricsOfTheHandCheckedRuns)
        );
    }

    private static List<Reads.Outcome> reads(StaleReadScenario.Run run) {
        return Reads.of(run.cluster().network().trace());
    }

    private void theCutOffLeaderServesAStaleLocalRead() {
        var run = StaleReadScenario.run(ReadMode.LOCAL, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(new NodeId(1), run.oldLeader());
        assertEquals(new NodeId(6), run.writer());
        assertEquals(new NodeId(7), run.reader());
        assertEquals(0L, run.delay());
        // x=2 was acknowledged at t=133; the reader asked the old leader at t=134 and heard x=1, at index 2.
        assertTrue(StaleReadScenario.completed(run.cluster(), StaleReadScenario.SECOND));
        assertEquals(new SimTime(134), run.secondReadAt());
        var reads = reads(run);
        assertEquals(List.of("1", "1"), reads.stream().map(outcome -> outcome.read().value()).toList());
        assertEquals(List.of(false, true), reads.stream().map(Reads.Outcome::stale).toList());
        assertEquals(4L, reads.getLast().acknowledgedIndex());
        // A stale LOCAL read breaks linearizability but no Raft invariant.
        assertEquals(List.of(), run.cluster().violations());
        // Without loss the story is the same for every seed tried.
        for (long seed = 1; seed <= 20; seed++) {
            var other = StaleReadScenario.run(ReadMode.LOCAL, RaftScenario.CONFIG, new NetworkConditions(seed, 0, 0));
            assertTrue(reads(other).getLast().stale());
        }
    }

    private void aReadIndexReadWaitsForTheHealAndSeesTheWrite() {
        var run = StaleReadScenario.run(ReadMode.READ_INDEX, RaftScenario.CONFIG, NetworkConditions.FIXED);
        var reads = reads(run);
        assertEquals(2, reads.size());
        var second = reads.getLast();
        assertEquals("2", second.read().value());
        assertFalse(second.stale());
        // It was first sent at the second-read tick and answered only after the heal, by the new leader.
        assertEquals(run.secondReadAt().ticks(), second.read().invokedAt());
        assertTrue(second.answeredAt().compareTo(StaleReadScenario.HEAL_AT) > 0);
        assertEquals(List.of(), run.cluster().violations());
        // With CheckQuorum the old leader has stepped down before the second read, so even a LOCAL read is refused.
        var checked = StaleReadScenario.run(ReadMode.LOCAL, RaftScenario.CONFIG.withCheckQuorum(true), NetworkConditions.FIXED);
        assertFalse(reads(checked).getLast().stale());
        assertEquals("2", reads(checked).getLast().read().value());
    }

    private void readIndexIsNeverStaleOverSeedsAndConfigurations() {
        for (RaftConfig config : ALL) {
            for (int loss : List.of(0, 100, 300)) {
                for (long seed = 1; seed <= 10; seed++) {
                    var conditions = new NetworkConditions(seed, 1, loss);
                    var linearizable = StaleReadScenario.run(ReadMode.READ_INDEX, config, conditions);
                    assertFalse(reads(linearizable).stream().anyMatch(Reads.Outcome::stale));
                    assertEquals(List.of(), linearizable.cluster().violations());
                    // LOCAL reads may be stale, but every value still matches the log.
                    var local = StaleReadScenario.run(ReadMode.LOCAL, config, conditions);
                    assertTrue(reads(local).stream().allMatch(Reads.Outcome::valueMatches));
                    assertEquals(List.of(), local.cluster().violations());
                }
            }
        }
    }

    private void theDeadlineSendsTheSecondReadAnyway() {
        // At 300 per mille, seed 1: x=2 has not completed by t=200, so the reader reads at t=201.
        var run = StaleReadScenario.run(ReadMode.READ_INDEX, RaftScenario.CONFIG, new NetworkConditions(1, 0, 300));
        assertEquals(0L, run.delay());
        assertEquals(StaleReadScenario.DEADLINE.plus(1), run.secondReadAt());
        assertFalse(run.cluster().network().trace().stream().anyMatch(event -> event instanceof chronos.network.TraceEvent.Observed(
                SimTime time, NodeId node, chronos.consensus.CommandCompleted done) && node.equals(run.writer())
                && done.command().equals(StaleReadScenario.SECOND) && time.compareTo(StaleReadScenario.DEADLINE) <= 0));
        assertEquals(List.of(), run.cluster().violations());
    }

    /**
     * The second read comes one tick after x=2 completes or after the deadline, whichever is
     * first, and the deadline moves with a late first leader. Some of these runs need the moved
     * deadline: the leader was late and x=2 had not completed by the unmoved one.
     */
    private void theDeadlineMovesWithALateLeader() {
        int moved = 0;
        for (long seed = 1; seed <= 30; seed++) {
            var run = StaleReadScenario.run(ReadMode.READ_INDEX, RaftScenario.CONFIG, new NetworkConditions(seed, 0, 300));
            long deadline = StaleReadScenario.DEADLINE.ticks() + run.delay();
            long completedAt = run.cluster().network().trace().stream()
                    .filter(event -> event instanceof chronos.network.TraceEvent.Observed(_, _,
                            chronos.consensus.CommandCompleted done) && done.command().equals(StaleReadScenario.SECOND))
                    .mapToLong(event -> event.time().ticks()).findFirst().orElse(Long.MAX_VALUE);
            assertEquals(Math.min(completedAt, deadline) + 1, run.secondReadAt().ticks());
            if (run.delay() > 0 && completedAt > StaleReadScenario.DEADLINE.ticks()) {
                moved++;
            }
        }
        assertTrue(moved > 0);
    }

    private void runsOnOtherClusterSizes() {
        assertEquals(StaleReadScenario.run(ReadMode.LOCAL, RaftScenario.CONFIG, NetworkConditions.FIXED).cluster().network()
                .trace(), StaleReadScenario.run(ReadMode.LOCAL, RaftScenario.NODES, RaftScenario.LATENCY, RaftScenario.CONFIG,
                NetworkConditions.FIXED).cluster().network().trace());
        for (int nodes : List.of(3, 7)) {
            for (ReadMode mode : StaleReadScenario.MODES) {
                var run = StaleReadScenario.run(mode, nodes, RaftScenario.LATENCY, RaftScenario.CONFIG, new NetworkConditions(1, 0, 0));
                assertEquals(nodes, run.cluster().members().size());
                assertEquals(new NodeId(nodes + 1), run.writer());
                assertEquals(new NodeId(nodes + 2), run.reader());
                assertEquals(mode == ReadMode.LOCAL, reads(run).getLast().stale());
                assertEquals(List.of(), run.cluster().violations());
            }
        }
        try {
            StaleReadScenario.run(ReadMode.LOCAL, 2, RaftScenario.LATENCY, RaftScenario.CONFIG, NetworkConditions.FIXED);
            throw new AssertionError("Expected a rejected size");
        } catch (IllegalArgumentException rejected) {
            assertEquals("raft-stale-read needs at least 3 nodes, not 2", rejected.getMessage());
        }
    }

    private void renderingRepeatsAndSummarizes() {
        var lines = StaleReadScenario.render(ReadMode.LOCAL, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(lines, StaleReadScenario.render(ReadMode.LOCAL, RaftScenario.CONFIG, NetworkConditions.FIXED));
        assertEquals("# stale-read mode=local cut=n1,n7@80 second-read=134 reads=x=1@2:60-64,x=1@2:134-138:stale"
                + " leaders=term1:n1,term2:n2 converged=yes invariants=ok", lines.getLast());
        assertTrue(lines.getFirst().contains("raft-stale-read-local"));
    }

    private void readMetricsOfTheHandCheckedRuns() {
        var expected = java.util.Map.of(
                // Reads answered in 4 ticks each (60-64, 134-138); the second missed x=2.
                ReadMode.LOCAL, List.of(2L, 1L, 8L, 2L),
                // 60-68 (a confirmed round adds a round trip) and 114-286 (across the cut, until after the heal).
                ReadMode.READ_INDEX, List.of(2L, 0L, 180L, 2L));
        for (ReadMode mode : StaleReadScenario.MODES) {
            var run = StaleReadScenario.run(mode, RaftScenario.CONFIG, NetworkConditions.FIXED);
            var metrics = chronos.experiment.RunMetrics.of(new chronos.experiment.ScenarioRun(run.cluster(), run.events()));
            var values = java.util.stream.Stream.of(chronos.experiment.Metric.CLIENT_READS, chronos.experiment.Metric.STALE_READS,
                    chronos.experiment.Metric.READ_TICKS, chronos.experiment.Metric.CLIENT_COMPLETED)
                    .map(metric -> metrics.get(metric).orElseThrow()).toList();
            assertEquals(expected.get(mode), values);
        }
    }
}
