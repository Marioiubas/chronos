package chronos.app;

import chronos.consensus.RaftInvariants;
import chronos.consensus.RaftState;
import chronos.consensus.Role;
import chronos.core.NodeId;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import chronos.network.TraceFormat;
import java.util.List;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class RaftScenarioTest {
    public static List<TestCase> cases() {
        var suite = new RaftScenarioTest();
        return List.of(
                new TestCase("RaftScenarioTest.crashedLeaderIsReplacedInALaterTerm", suite::crashedLeaderIsReplacedInALaterTerm),
                new TestCase("RaftScenarioTest.renderingRepeatsAndReportsInvariants", suite::renderingRepeatsAndReportsInvariants),
                new TestCase("RaftScenarioTest.everyObservationReportsAChange", suite::everyObservationReportsAChange),
                new TestCase("RaftScenarioTest.runsOnOtherClusterSizes", suite::runsOnOtherClusterSizes)
        );
    }

    private void crashedLeaderIsReplacedInALaterTerm() {
        var run = RaftScenario.run(RaftScenario.CONFIG, NetworkConditions.FIXED);
        var trace = run.network().trace();
        assertTrue(run.crashedLeader().isPresent());
        var crashed = run.crashedLeader().get();
        assertTrue(run.network().isCrashed(crashed));
        assertEquals(List.of(), RaftInvariants.violations(trace, 5));
        var leaders = RaftInvariants.leaders(trace);
        assertTrue(leaders.size() >= 2);
        assertEquals(crashed, leaders.firstEntry().getValue());
        var newLeader = leaders.lastEntry().getValue();
        assertFalse(newLeader.equals(crashed));
        // Every surviving node's last observed state follows the new leader in the new term.
        for (var node : run.network().topology().nodes()) {
            if (node.equals(crashed)) {
                continue;
            }
            RaftState last = null;
            for (TraceEvent event : trace) {
                if (event instanceof TraceEvent.Observed(_, var who, RaftState state) && who.equals(node)) {
                    last = state;
                }
            }
            assertEquals(leaders.lastKey().longValue(), last.term());
            assertEquals(newLeader, last.leader());
            assertEquals(node.equals(newLeader) ? Role.LEADER : Role.FOLLOWER, last.role());
        }
    }

    private void everyObservationReportsAChange() {
        var lastSeen = new TreeMap<NodeId, RaftState>();
        for (TraceEvent event : RaftScenario.run(RaftScenario.CONFIG, NetworkConditions.FIXED).network().trace()) {
            if (event instanceof TraceEvent.Observed(_, var node, RaftState state)) {
                assertFalse(state.equals(lastSeen.put(node, state)));
            }
        }
        assertEquals(5, lastSeen.size());
    }

    private void renderingRepeatsAndReportsInvariants() {
        var first = RaftScenario.render(RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(first, RaftScenario.render(RaftScenario.CONFIG, NetworkConditions.FIXED));
        assertTrue(first.get(0).startsWith("# " + TraceFormat.SCHEMA + " scenario=raft-election nodes=5 links=20"));
        String summary = first.get(first.size() - 1);
        assertTrue(summary.startsWith("# raft crash=n"));
        assertTrue(summary.endsWith("invariants=ok"));
        var lossy = RaftScenario.render(RaftScenario.CONFIG, new NetworkConditions(5, 2, 150));
        assertTrue(lossy.get(lossy.size() - 1).endsWith("invariants=ok"));
    }

    /** Experiments may run the demo on other sizes (ADR-0015); the survivors must still be a majority. */
    private void runsOnOtherClusterSizes() {
        assertEquals(RaftScenario.run(RaftScenario.CONFIG, NetworkConditions.FIXED).network().trace(),
                RaftScenario.run(RaftScenario.NODES, RaftScenario.LATENCY, RaftScenario.CONFIG, NetworkConditions.FIXED).network().trace());
        for (int nodes : List.of(3, 7)) {
            for (long seed = 1; seed <= 3; seed++) {
                var run = RaftScenario.run(nodes, RaftScenario.LATENCY, RaftScenario.CONFIG, new NetworkConditions(seed, 0, 0));
                assertEquals(nodes, run.network().topology().nodes().size());
                var trace = run.network().trace();
                assertEquals(List.of(), RaftInvariants.violations(trace, nodes));
                // The leader at the crash is replaced by another node in a later term.
                var crashed = run.crashedLeader().orElseThrow();
                var leaders = RaftInvariants.leaders(trace);
                assertEquals(crashed, leaders.firstEntry().getValue());
                assertFalse(leaders.lastEntry().getValue().equals(crashed));
            }
        }
        try {
            RaftScenario.run(2, RaftScenario.LATENCY, RaftScenario.CONFIG, NetworkConditions.FIXED);
            throw new AssertionError("Expected a rejected size");
        } catch (IllegalArgumentException rejected) {
            assertEquals("raft-election needs at least 3 nodes, not 2", rejected.getMessage());
        }
    }
}
