package chronos.app;

import chronos.consensus.EntryApplied;
import chronos.consensus.RaftNode;
import chronos.core.NodeId;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class ReplicationScenarioTest {
    public static List<TestCase> cases() {
        var suite = new ReplicationScenarioTest();
        return List.of(
                new TestCase("ReplicationScenarioTest.everyNodeAppliesEveryCommandInOrder", suite::everyNodeAppliesEveryCommandInOrder),
                new TestCase("ReplicationScenarioTest.commitsContinueWhileTheFollowerIsDown", suite::commitsContinueWhileTheFollowerIsDown),
                new TestCase("ReplicationScenarioTest.renderingRepeatsAndSummarizes", suite::renderingRepeatsAndSummarizes),
                new TestCase("ReplicationScenarioTest.runsOnOtherClusterSizes", suite::runsOnOtherClusterSizes)
        );
    }

    private void everyNodeAppliesEveryCommandInOrder() {
        // Seeds 0-2 elect n1, n4, and n2: commands must follow whichever node leads.
        for (long seed = 0; seed <= 2; seed++) {
            var run = ReplicationScenario.run(RaftScenario.CONFIG, new NetworkConditions(seed, 0, 0));
            var cluster = run.cluster();
            NodeId leader = cluster.currentLeader().orElseThrow();
            assertEquals(List.of(leader, leader, leader), run.targets());
            assertFalse(leader.equals(run.follower()));
            assertFalse(cluster.network().isCrashed(run.follower()));
            assertEquals(List.of(), cluster.violations());
            assertTrue(cluster.converged());
            for (NodeId id : cluster.members()) {
                assertEquals(List.of(RaftNode.NOOP, "x=1", "y=2", "x=3"), cluster.node(id).appliedCommands());
            }
        }
    }

    private void commitsContinueWhileTheFollowerIsDown() {
        var run = ReplicationScenario.run(RaftScenario.CONFIG, NetworkConditions.FIXED);
        long appliedWhileDown = 0;
        for (TraceEvent event : run.cluster().network().trace()) {
            if (event instanceof TraceEvent.Observed(var time, var node, EntryApplied entry)
                    && time.compareTo(ReplicationScenario.CRASH_AT) > 0
                    && time.compareTo(ReplicationScenario.RECOVER_AT) < 0
                    && node.equals(run.targets().get(0))) {
                appliedWhileDown++;
            }
        }
        // The leader applies y=2 and x=3 with four of five members up.
        assertEquals(2L, appliedWhileDown);
    }

    private void renderingRepeatsAndSummarizes() {
        var first = ReplicationScenario.render(RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(first, ReplicationScenario.render(RaftScenario.CONFIG, NetworkConditions.FIXED));
        String summary = first.get(first.size() - 1);
        assertTrue(summary.startsWith("# replicate commands=x=1@n"));
        assertTrue(summary.endsWith("converged=yes invariants=ok"));
        assertTrue(first.contains("# node n2 up term=1 role=FOLLOWER commit=4 applied=4 log=1:noop,1:x=1,1:y=2,1:x=3"));
        var lossy = ReplicationScenario.render(RaftScenario.CONFIG, new NetworkConditions(3, 2, 100));
        assertTrue(lossy.get(lossy.size() - 1).endsWith("invariants=ok"));
    }

    /** On three nodes the leader commits with the one follower left up; on seven, with five of seven (ADR-0015). */
    private void runsOnOtherClusterSizes() {
        assertEquals(ReplicationScenario.run(RaftScenario.CONFIG, NetworkConditions.FIXED).cluster().network().trace(),
                ReplicationScenario.run(RaftScenario.NODES, RaftScenario.LATENCY, RaftScenario.CONFIG, NetworkConditions.FIXED).cluster().network()
                        .trace());
        for (int nodes : List.of(3, 7)) {
            for (long seed = 0; seed <= 2; seed++) {
                var run = ReplicationScenario.run(nodes, RaftScenario.LATENCY, RaftScenario.CONFIG, new NetworkConditions(seed, 0, 0));
                var cluster = run.cluster();
                assertEquals(nodes, cluster.members().size());
                NodeId leader = cluster.currentLeader().orElseThrow();
                assertEquals(List.of(leader, leader, leader), run.targets());
                assertFalse(leader.equals(run.follower()));
                assertEquals(List.of(), cluster.violations());
                assertTrue(cluster.converged());
                for (NodeId id : cluster.members()) {
                    assertEquals(List.of(RaftNode.NOOP, "x=1", "y=2", "x=3"), cluster.node(id).appliedCommands());
                }
            }
        }
        assertThrows(IllegalArgumentException.class,
                () -> ReplicationScenario.run(2, RaftScenario.LATENCY, RaftScenario.CONFIG, NetworkConditions.FIXED));
    }
}
