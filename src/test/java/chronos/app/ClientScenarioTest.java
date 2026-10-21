package chronos.app;

import chronos.consensus.EntryApplied;
import chronos.consensus.RaftClient.Mode;
import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The client demo (ADR-0016): a leader commits the third command and crashes before answering. */
public final class ClientScenarioTest {
    private static final List<String> COMMANDS = ClientScenario.COMMANDS;
    private static final List<RaftConfig> ALL = List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true),
            RaftScenario.CONFIG.withCheckQuorum(true), RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true));

    public static List<TestCase> cases() {
        var suite = new ClientScenarioTest();
        return List.of(
                new TestCase("ClientScenarioTest.theLeaderCrashesBeforeItLearnsOfTheMajority", suite::theLeaderCrashesBeforeItLearnsOfTheMajority),
                new TestCase("ClientScenarioTest.exactlyOnceExecutesEveryCommandOnce", suite::exactlyOnceExecutesEveryCommandOnce),
                new TestCase("ClientScenarioTest.atLeastOnceExecutesTheUnansweredCommandTwice", suite::atLeastOnceExecutesTheUnansweredCommandTwice),
                new TestCase("ClientScenarioTest.atMostOnceAbandonsWhatItCannotConfirm", suite::atMostOnceAbandonsWhatItCannotConfirm),
                new TestCase("ClientScenarioTest.runsOnOtherClusterSizes", suite::runsOnOtherClusterSizes),
                new TestCase("ClientScenarioTest.renderingRepeatsAndSummarizes", suite::renderingRepeatsAndSummarizes),
                new TestCase("ClientScenarioTest.clientMetricsOfTheHandCheckedRuns", suite::clientMetricsOfTheHandCheckedRuns),
                new TestCase("ClientScenarioTest.halfOfAnEvenClusterIsNoMajority", suite::halfOfAnEvenClusterIsNoMajority),
                new TestCase("ClientScenarioTest.theCrashRuleNeedsTwoTicksOfLatency", suite::theCrashRuleNeedsTwoTicksOfLatency),
                new TestCase("ClientScenarioTest.aSnapshotCoveringTheCommandCountsAsStoringIt", suite::aSnapshotCoveringTheCommandCountsAsStoringIt)
        );
    }

    private static List<Integer> executions(ClientScenario.Run run) {
        return COMMANDS.stream().map(command -> ClientScenario.executions(run.cluster(), command)).toList();
    }

    private static List<String> outcomes(ClientScenario.Run run) {
        return COMMANDS.stream().map(command -> ClientScenario.outcome(run.cluster(), command)).toList();
    }

    private static boolean ignoredCopyOfTheThirdCommand(ClientScenario.Run run) {
        return run.cluster().network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Observed(_, _,
                EntryApplied applied) && applied.duplicate() && applied.command().equals(COMMANDS.get(2)));
    }

    private void theLeaderCrashesBeforeItLearnsOfTheMajority() {
        for (Mode mode : Mode.values()) {
            for (long seed = 0; seed <= 4; seed++) {
                var run = ClientScenario.run(mode, RaftScenario.CONFIG, new NetworkConditions(seed, 0, 0));
                NodeId crashed = run.crashed().orElseThrow();
                assertTrue(run.cluster().network().isCrashed(crashed));
                // It held x=3 and never committed it.
                assertEquals(new NodeId(6), run.client());
                var log = run.cluster().node(crashed).log();
                long index = 1 + log.stream().map(entry -> entry.command()).toList().indexOf(COMMANDS.get(2));
                assertTrue(index >= 1);
                assertTrue(run.cluster().node(crashed).commitIndex() < index);
                assertEquals(List.of(), run.cluster().violations());
            }
        }
        // The default seed, checked by hand: x=3 reaches n1 at t=58 and the followers at t=60.
        var run = ClientScenario.run(Mode.EXACTLY_ONCE, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(new NodeId(1), run.crashed().orElseThrow());
        assertEquals(61L, run.crashAt().ticks());
    }

    private void exactlyOnceExecutesEveryCommandOnce() {
        for (RaftConfig config : ALL) {
            for (long seed = 0; seed <= 4; seed++) {
                var run = ClientScenario.run(Mode.EXACTLY_ONCE, config, new NetworkConditions(seed, 0, 0));
                assertEquals(List.of(1, 1, 1, 1, 1, 1), executions(run));
                assertEquals(List.of("completed", "completed", "completed", "completed", "completed", "completed"),
                        outcomes(run));
                // The retry reached the new leader and was ignored there.
                assertTrue(ignoredCopyOfTheThirdCommand(run));
                assertEquals(List.of(), run.cluster().violations());
            }
        }
    }

    private void atLeastOnceExecutesTheUnansweredCommandTwice() {
        for (RaftConfig config : ALL) {
            for (long seed = 0; seed <= 4; seed++) {
                var run = ClientScenario.run(Mode.AT_LEAST_ONCE, config, new NetworkConditions(seed, 0, 0));
                assertEquals(List.of(1, 1, 2, 1, 1, 1), executions(run));
                assertEquals(List.of("completed", "completed", "completed", "completed", "completed", "completed"),
                        outcomes(run));
                assertFalse(ignoredCopyOfTheThirdCommand(run));
                assertEquals(List.of(), run.cluster().violations());
            }
        }
    }

    private void atMostOnceAbandonsWhatItCannotConfirm() {
        for (RaftConfig config : ALL) {
            for (long seed = 0; seed <= 4; seed++) {
                var run = ClientScenario.run(Mode.AT_MOST_ONCE, config, new NetworkConditions(seed, 0, 0));
                // x=3 was executed, but the client gave up on it; nothing ran twice.
                assertEquals("abandoned", outcomes(run).get(2));
                assertEquals(1L, (long) executions(run).get(2));
                assertTrue(executions(run).stream().allMatch(count -> count <= 1));
                assertEquals(List.of(), run.cluster().violations());
            }
        }
        var run = ClientScenario.run(Mode.AT_MOST_ONCE, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(List.of("completed", "completed", "abandoned", "abandoned", "abandoned", "completed"), outcomes(run));
        assertEquals(List.of(1, 1, 1, 0, 0, 1), executions(run));
    }

    private void runsOnOtherClusterSizes() {
        assertEquals(ClientScenario.run(Mode.EXACTLY_ONCE, RaftScenario.CONFIG, NetworkConditions.FIXED).cluster().network()
                .trace(), ClientScenario.run(Mode.EXACTLY_ONCE, RaftScenario.NODES, RaftScenario.LATENCY, RaftScenario.CONFIG,
                NetworkConditions.FIXED).cluster().network().trace());
        for (int nodes : List.of(3, 7)) {
            var run = ClientScenario.run(Mode.AT_LEAST_ONCE, nodes, RaftScenario.LATENCY, RaftScenario.CONFIG, new NetworkConditions(1, 0, 0));
            assertEquals(nodes, run.cluster().members().size());
            assertEquals(new NodeId(nodes + 1), run.client());
            assertEquals(List.of(1, 1, 2, 1, 1, 1), executions(run));
            assertEquals(List.of(), run.cluster().violations());
        }
        try {
            ClientScenario.run(Mode.EXACTLY_ONCE, 2, RaftScenario.LATENCY, RaftScenario.CONFIG, NetworkConditions.FIXED);
            throw new AssertionError("Expected a rejected size");
        } catch (IllegalArgumentException rejected) {
            assertEquals("raft-client needs at least 3 nodes, not 2", rejected.getMessage());
        }
    }

    /**
     * The crash rule counts more than half of the members. On odd sizes "half or more" would give the
     * same answer, and with fixed latency all followers store an entry in the same tick, so only an
     * even cluster with logs set up by hand shows the difference.
     */
    private void halfOfAnEvenClusterIsNoMajority() {
        var stored = List.of(new chronos.consensus.LogEntry(1, "x=3"));
        var half = new chronos.consensus.RaftCluster(chronos.network.Topology.fullMesh(4, 2), RaftScenario.CONFIG,
                NetworkConditions.FIXED, java.util.Map.of(new NodeId(1), stored, new NodeId(2), stored));
        assertFalse(ClientScenario.storedOnMajority(half, "x=3"));
        var three = new chronos.consensus.RaftCluster(chronos.network.Topology.fullMesh(4, 2), RaftScenario.CONFIG,
                NetworkConditions.FIXED, java.util.Map.of(new NodeId(1), stored, new NodeId(2), stored, new NodeId(3), stored));
        assertTrue(ClientScenario.storedOnMajority(three, "x=3"));
        assertFalse(ClientScenario.storedOnMajority(three, "x=4"));
    }

    /** ADR-0020: compaction removes applied commands from the logs, but the snapshots still store them. */
    private void aSnapshotCoveringTheCommandCountsAsStoringIt() {
        for (Mode mode : Mode.values()) {
            var compacting = ClientScenario.run(mode, RaftScenario.CONFIG.withSnapshotThreshold(1), NetworkConditions.FIXED);
            var cluster = compacting.cluster();
            assertTrue(cluster.logs().values().stream()
                    .noneMatch(log -> log.stream().anyMatch(entry -> entry.command().equals("x=1"))));
            assertTrue(ClientScenario.storedOnMajority(cluster, "x=1"));
            assertFalse(ClientScenario.storedOnMajority(cluster, "x=9"));
            // The rule keeps its meaning: the leader is crashed at the same tick as without snapshots.
            assertEquals(ClientScenario.run(mode, RaftScenario.CONFIG, NetworkConditions.FIXED).crashAt(), compacting.crashAt());
            assertEquals(List.of(), cluster.violations());
        }
        // A snapshot that ends exactly at the command's index stores it too.
        var exact = new chronos.consensus.RaftCluster(chronos.network.Topology.fullMesh(3, 2),
                RaftScenario.CONFIG.withSnapshotThreshold(1), NetworkConditions.FIXED);
        exact.network().runUntil(new chronos.core.SimTime(60), 100_000);
        NodeId leader = exact.currentLeader().orElseThrow();
        exact.network().scheduleInput(new chronos.core.SimTime(61), leader, new chronos.consensus.ClientCommand("x=1"));
        exact.network().runUntil(new chronos.core.SimTime(120), 100_000);
        for (NodeId member : exact.members()) {
            assertEquals(2L, exact.node(member).snapshotIndex());
            assertEquals(List.of(), exact.node(member).log());
        }
        assertTrue(ClientScenario.storedOnMajority(exact, "x=1"));
    }

    /** Commands, requests, completed, executed, and duplicates of the default-seed run in each mode. */
    private void clientMetricsOfTheHandCheckedRuns() {
        var expected = java.util.Map.of(
                // x=3 abandoned at t=76, x=4 refused (hint n1), x=5 lost to the crashed n1; x=3 still ran.
                Mode.AT_MOST_ONCE, List.of(6L, 6L, 3L, 4L, 0L),
                // x=3 took four requests (n1, n2, n1, n2); the fourth ran it again.
                Mode.AT_LEAST_ONCE, List.of(6L, 9L, 6L, 6L, 1L),
                // The same four requests; the fourth was ignored.
                Mode.EXACTLY_ONCE, List.of(6L, 9L, 6L, 6L, 0L));
        for (Mode mode : Mode.values()) {
            var run = ClientScenario.run(mode, RaftScenario.CONFIG, NetworkConditions.FIXED);
            var metrics = chronos.experiment.RunMetrics.of(new chronos.experiment.ScenarioRun(run.cluster(), run.events()));
            var values = java.util.stream.Stream.of(chronos.experiment.Metric.CLIENT_COMMANDS,
                    chronos.experiment.Metric.CLIENT_REQUESTS, chronos.experiment.Metric.CLIENT_COMPLETED,
                    chronos.experiment.Metric.CLIENT_EXECUTED, chronos.experiment.Metric.CLIENT_DUPLICATES)
                    .map(metric -> metrics.get(metric).orElseThrow()).toList();
            assertEquals(expected.get(mode), values);
        }
    }

    private void renderingRepeatsAndSummarizes() {
        var first = ClientScenario.render(Mode.AT_LEAST_ONCE, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(first, ClientScenario.render(Mode.AT_LEAST_ONCE, RaftScenario.CONFIG, NetworkConditions.FIXED));
        assertTrue(first.getFirst().startsWith("# chronos-trace/"));
        assertTrue(first.getFirst().contains(" scenario=raft-client-at-least-once nodes=6 "));
        assertEquals("# client n6 mode=at-least-once crash=n1@61 commands=x=1:completed:executed=1,"
                + "x=2:completed:executed=1,x=3:completed:executed=2,x=4:completed:executed=1,x=5:completed:executed=1,"
                + "x=6:completed:executed=1 leaders=term1:n1,term2:n2 converged=no invariants=ok", first.getLast());
        var options = ClientScenario.render(Mode.EXACTLY_ONCE, RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true),
                NetworkConditions.FIXED);
        assertTrue(options.getFirst().contains(" scenario=raft-client-exactly-once-prevote-checkquorum "));
        // Only members get a node line; the client has its own summary.
        assertEquals(5L, first.stream().filter(line -> line.startsWith("# node ")).count());
    }

    /**
     * ADR-0017: the crash comes one tick after a majority stores the third command. With one tick
     * of latency the followers' acknowledgements arrive at that tick and are delivered first (they
     * were scheduled earlier), so the leader commits and answers before it crashes and nothing is
     * retried twice. From two ticks up the crash wins, as the demo intends.
     */
    private void theCrashRuleNeedsTwoTicksOfLatency() {
        for (long seed = 1; seed <= 6; seed++) {
            var conditions = new NetworkConditions(seed, 0, 0);
            var fast = ClientScenario.run(Mode.AT_LEAST_ONCE, RaftScenario.NODES, 1, RaftScenario.CONFIG, conditions);
            assertEquals(1, ClientScenario.executions(fast.cluster(), "x=3"));
            assertEquals("completed", ClientScenario.outcome(fast.cluster(), "x=3"));
            assertTrue(fast.crashed().isPresent());
            for (long latency : List.of(2L, 3L)) {
                var slow = ClientScenario.run(Mode.AT_LEAST_ONCE, RaftScenario.NODES, latency, RaftScenario.CONFIG, conditions);
                assertEquals(2, ClientScenario.executions(slow.cluster(), "x=3"));
                assertEquals(List.of(), slow.cluster().violations());
            }
        }
    }
}
