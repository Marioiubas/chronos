package chronos.app;

import chronos.consensus.RaftInvariants;
import chronos.consensus.RaftState;
import chronos.consensus.Role;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class RaftScenarioTest {
    public static List<TestCase> cases() {
        var suite = new RaftScenarioTest();
        return List.of(
                new TestCase("RaftScenarioTest.crashedLeaderIsReplacedInALaterTerm", suite::crashedLeaderIsReplacedInALaterTerm),
                new TestCase("RaftScenarioTest.renderingRepeatsAndReportsInvariants", suite::renderingRepeatsAndReportsInvariants)
        );
    }

    private void crashedLeaderIsReplacedInALaterTerm() {
        var run = RaftScenario.run(NetworkConditions.FIXED);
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

    private void renderingRepeatsAndReportsInvariants() {
        var first = RaftScenario.render(NetworkConditions.FIXED);
        assertEquals(first, RaftScenario.render(NetworkConditions.FIXED));
        assertTrue(first.get(0).startsWith("# chronos-trace/3 scenario=raft-election nodes=5 links=20"));
        String summary = first.get(first.size() - 1);
        assertTrue(summary.startsWith("# raft crash=n"));
        assertTrue(summary.endsWith("invariants=ok"));
        var lossy = RaftScenario.render(new NetworkConditions(5, 2, 150));
        assertTrue(lossy.get(lossy.size() - 1).endsWith("invariants=ok"));
    }
}
