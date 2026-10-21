package chronos.app;

import chronos.app.PartitionScenario.Placement;
import chronos.consensus.CommandRejected;
import chronos.consensus.EntryAppended;
import chronos.consensus.LogEntry;
import chronos.consensus.RaftCluster;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** EXP-0002 as checks: over seeds, only the majority side commits, and all nodes converge after healing. */
public final class PartitionScenarioTest {
    public static List<TestCase> cases() {
        var suite = new PartitionScenarioTest();
        return List.of(
                new TestCase("PartitionScenarioTest.minorityLeaderCommandIsNeverApplied", suite::minorityLeaderCommandIsNeverApplied),
                new TestCase("PartitionScenarioTest.majorityLeaderKeepsCommittingAndMinorityRejects", suite::majorityLeaderKeepsCommittingAndMinorityRejects),
                new TestCase("PartitionScenarioTest.placementsParseAndRenderingRepeats", suite::placementsParseAndRenderingRepeats),
                new TestCase("PartitionScenarioTest.scheduleWaitsForTheFirstLeader", suite::scheduleWaitsForTheFirstLeader),
                new TestCase("PartitionScenarioTest.largerClustersKeepATwoNodeSide", suite::largerClustersKeepATwoNodeSide)
        );
    }

    private void minorityLeaderCommandIsNeverApplied() {
        int majorityCommitted = 0;
        for (long seed = 1; seed <= 10; seed++) {
            var run = PartitionScenario.run(Placement.MINORITY_LEADER, RaftScenario.CONFIG, new NetworkConditions(seed, 0, 0));
            var cluster = run.cluster();
            assertTrue(run.minority().contains(run.oldLeader()));
            assertEquals(List.of(), cluster.violations());
            // The old leader accepts a=1 but can never commit it with 2 of 5 members.
            assertTrue(accepted(cluster, "a=1"));
            assertFalse(PartitionScenario.applied(cluster, "a=1"));
            assertFalse(PartitionScenario.applied(cluster, "c=3"));
            // With two members cut off, a majority-side candidate needs all three remaining
            // votes, so that side may still be leaderless at t=150 and reject b=2 visibly.
            assertEquals(accepted(cluster, "b=2"), PartitionScenario.applied(cluster, "b=2"));
            if (PartitionScenario.applied(cluster, "b=2")) {
                majorityCommitted++;
            }
            assertTrue(cluster.converged());
            for (List<LogEntry> log : cluster.logs().values()) {
                assertTrue(log.stream().noneMatch(entry -> entry.command().equals("a=1")));
            }
        }
        assertTrue(majorityCommitted >= 5);
    }

    /** True if some leader appended the command to its log. */
    private static boolean accepted(RaftCluster cluster, String command) {
        return cluster.network().trace().stream().anyMatch(event ->
                event instanceof TraceEvent.Observed(_, _, EntryAppended appended) && appended.command().equals(command));
    }

    private void majorityLeaderKeepsCommittingAndMinorityRejects() {
        for (long seed = 1; seed <= 10; seed++) {
            var run = PartitionScenario.run(Placement.MAJORITY_LEADER, RaftScenario.CONFIG, new NetworkConditions(seed, 0, 0));
            var cluster = run.cluster();
            assertFalse(run.minority().contains(run.oldLeader()));
            assertEquals(List.of(), cluster.violations());
            assertTrue(PartitionScenario.applied(cluster, "a=1"));
            assertTrue(PartitionScenario.applied(cluster, "b=2"));
            assertFalse(PartitionScenario.applied(cluster, "c=3"));
            assertTrue(cluster.converged());
            assertTrue(cluster.network().trace().stream().anyMatch(event ->
                    event instanceof TraceEvent.Observed(_, _, CommandRejected rejected)
                            && rejected.command().equals("c=3")));
        }
    }

    private void placementsParseAndRenderingRepeats() {
        assertEquals(Placement.MINORITY_LEADER, Placement.parse("minority-leader"));
        assertEquals(Placement.MAJORITY_LEADER, Placement.parse("majority-leader"));
        assertThrows(IllegalArgumentException.class, () -> Placement.parse("MINORITY_LEADER"));
        for (Placement placement : Placement.values()) {
            var first = PartitionScenario.render(placement, RaftScenario.CONFIG, NetworkConditions.FIXED);
            assertEquals(first, PartitionScenario.render(placement, RaftScenario.CONFIG, NetworkConditions.FIXED));
            assertTrue(first.get(0).contains(" scenario=raft-partition-" + placement.label() + " "));
            String summary = first.get(first.size() - 1);
            assertTrue(summary.startsWith("# partition placement=" + placement.label() + " old-leader=n"));
            assertTrue(summary.endsWith("converged=yes invariants=ok"));
        }
    }

    private void scheduleWaitsForTheFirstLeader() {
        // With PreVote and 50 per mille loss, seed 14 splits its votes until n4 leads term 3 at
        // t=101 (EXP-0013). The schedule starts there: the same intervals, 21 ticks later.
        var conditions = new NetworkConditions(14, 2, 50);
        var run = PartitionScenario.run(Placement.MAJORITY_LEADER, RaftScenario.CONFIG.withPreVote(true), conditions);
        assertEquals(21L, run.delay());
        assertEquals(new NodeId(4), run.oldLeader());
        assertEquals(List.of(new SimTime(111), new SimTime(171), new SimTime(171)),
                run.sent().stream().map(PartitionScenario.Sent::at).toList());
        var faults = run.cluster().network().trace().stream()
                .filter(event -> event instanceof TraceEvent.FaultEvent).map(TraceEvent::time).toList();
        assertEquals(List.of(new SimTime(101), new SimTime(191)), faults);
        assertEquals(new SimTime(321), run.cluster().network().now());
        assertEquals(List.of(), run.cluster().violations());
        assertTrue(PartitionScenario.render(Placement.MAJORITY_LEADER, RaftScenario.CONFIG.withPreVote(true), conditions)
                .getLast().startsWith("# partition placement=majority-leader delay=21 old-leader=n4 "));
        // Every EXP-0002 run had a leader at t=80, so its schedule never moves.
        assertEquals(0L, PartitionScenario.run(Placement.MAJORITY_LEADER, RaftScenario.CONFIG, conditions).delay());
    }

    /** On seven nodes the small side keeps two nodes and the other holds five (ADR-0015); four nodes fail. */
    private void largerClustersKeepATwoNodeSide() {
        for (Placement placement : Placement.values()) {
            assertEquals(PartitionScenario.run(placement, RaftScenario.CONFIG, NetworkConditions.FIXED).cluster().network()
                    .trace(), PartitionScenario.run(placement, RaftScenario.NODES, RaftScenario.LATENCY, RaftScenario.CONFIG, NetworkConditions.FIXED)
                    .cluster().network().trace());
            for (long seed = 1; seed <= 3; seed++) {
                var run = PartitionScenario.run(placement, 7, RaftScenario.LATENCY, RaftScenario.CONFIG, new NetworkConditions(seed, 0, 0));
                var cluster = run.cluster();
                assertEquals(7, cluster.members().size());
                assertEquals(2, run.minority().size());
                assertEquals(placement == Placement.MINORITY_LEADER, run.minority().contains(run.oldLeader()));
                assertTrue(cluster.network().trace().stream().anyMatch(event ->
                        event instanceof TraceEvent.Partitioned(_, List<NodeId> side, List<NodeId> rest)
                                && side.equals(run.minority()) && rest.size() == 5));
                assertEquals(List.of(), cluster.violations());
                // Only the five-node side can commit; c=3 to the small side never applies.
                assertEquals(placement == Placement.MAJORITY_LEADER, PartitionScenario.applied(cluster, "a=1"));
                assertFalse(PartitionScenario.applied(cluster, "c=3"));
                assertTrue(cluster.converged());
            }
        }
        try {
            PartitionScenario.run(Placement.MINORITY_LEADER, 4, RaftScenario.LATENCY, RaftScenario.CONFIG, NetworkConditions.FIXED);
            throw new AssertionError("Expected a rejected size");
        } catch (IllegalArgumentException rejected) {
            assertEquals("raft-partition needs at least 5 nodes, not 4", rejected.getMessage());
        }
    }
}
