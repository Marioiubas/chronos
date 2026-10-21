package chronos.app;

import chronos.app.PartitionScenario.Placement;
import chronos.consensus.CommandRejected;
import chronos.consensus.EntryAppended;
import chronos.consensus.LogEntry;
import chronos.consensus.RaftCluster;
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
                new TestCase("PartitionScenarioTest.placementsParseAndRenderingRepeats", suite::placementsParseAndRenderingRepeats)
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
}
