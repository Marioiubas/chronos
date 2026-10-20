package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.SimulatedNetwork;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import java.util.List;
import java.util.TreeMap;
import java.util.TreeSet;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** Five real RaftNodes: liveness observations under stated timing, and safety checks. */
public final class RaftClusterTest {
    private static final RaftConfig CONFIG = new RaftConfig(20, 40, 8);

    public static List<TestCase> cases() {
        var suite = new RaftClusterTest();
        return List.of(
                new TestCase("RaftClusterTest.electsOneStableLeaderUnderFixedLatency", suite::electsOneStableLeaderUnderFixedLatency),
                new TestCase("RaftClusterTest.splitVotesOccurForSomeSeedsAndResolve", suite::splitVotesOccurForSomeSeedsAndResolve),
                new TestCase("RaftClusterTest.safetyHoldsUnderLossJitterAndCrashes", suite::safetyHoldsUnderLossJitterAndCrashes)
        );
    }

    private static SimulatedNetwork cluster(RaftConfig config, long latency, NetworkConditions conditions) {
        var topology = Topology.fullMesh(5, latency);
        var network = new SimulatedNetwork(topology, id -> new RaftNode(config, topology.nodes()), conditions);
        network.start();
        return network;
    }

    private void electsOneStableLeaderUnderFixedLatency() {
        // Timing assumption: latency 2 + heartbeat 8 < minimum timeout 20, no loss.
        for (long seed = 1; seed <= 10; seed++) {
            var network = cluster(CONFIG, 2, new NetworkConditions(seed, 0, 0));
            network.runUntil(new SimTime(400), 100_000);
            var trace = network.trace();
            assertEquals(List.of(), RaftInvariants.violations(trace, 5));
            var leaders = RaftInvariants.leaders(trace);
            assertEquals(1, leaders.size());
            long leaderTerm = leaders.firstKey();
            NodeId leader = leaders.firstEntry().getValue();
            // Once elected, nobody starts another election: no observed term exceeds the leader's.
            assertEquals(leaderTerm, maxObservedTerm(trace));
            assertEquals(new TreeSet<>(List.of(leader)), finalLeaders(trace));
        }
    }

    private void splitVotesOccurForSomeSeedsAndResolve() {
        // A narrow timeout window makes simultaneous candidates likely.
        var narrow = new RaftConfig(10, 11, 4);
        int splitRuns = 0;
        for (long seed = 1; seed <= 60; seed++) {
            var network = cluster(narrow, 1, new NetworkConditions(seed, 0, 0));
            network.runUntil(new SimTime(300), 100_000);
            var trace = network.trace();
            assertEquals(List.of(), RaftInvariants.violations(trace, 5));
            var leaders = RaftInvariants.leaders(trace);
            assertFalse(leaders.isEmpty());
            if (hasLeaderlessTermWithSeveralCandidates(trace, leaders)) {
                splitRuns++;
                assertTrue(leaders.lastKey() == maxObservedTerm(trace));
            }
        }
        assertTrue(splitRuns > 0);
    }

    private void safetyHoldsUnderLossJitterAndCrashes() {
        // No liveness promise here: only that the invariants hold and nothing fails.
        for (long seed = 1; seed <= 25; seed++) {
            var network = cluster(CONFIG, 2, new NetworkConditions(seed, 3, 200));
            network.scheduleCrash(new SimTime(90), new NodeId((int) (seed % 5) + 1));
            network.scheduleCrash(new SimTime(150), new NodeId((int) ((seed + 2) % 5) + 1));
            network.runUntil(new SimTime(300), 100_000);
            assertFalse(network.failed());
            assertEquals(List.of(), RaftInvariants.violations(network.trace(), 5));
        }
    }

    private static long maxObservedTerm(List<TraceEvent> trace) {
        long max = 0;
        for (TraceEvent event : trace) {
            if (event instanceof TraceEvent.Observed(_, _, RaftState state)) {
                max = Math.max(max, state.term());
            }
        }
        return max;
    }

    /** The leader each node last reported knowing. */
    private static TreeSet<NodeId> finalLeaders(List<TraceEvent> trace) {
        var latest = new TreeMap<NodeId, NodeId>();
        for (TraceEvent event : trace) {
            if (event instanceof TraceEvent.Observed(_, NodeId node, RaftState state)) {
                latest.put(node, state.leader());
            }
        }
        return new TreeSet<>(latest.values());
    }

    private static boolean hasLeaderlessTermWithSeveralCandidates(List<TraceEvent> trace,
            TreeMap<Long, NodeId> leaders) {
        var candidatesPerTerm = new TreeMap<Long, TreeSet<NodeId>>();
        for (TraceEvent event : trace) {
            if (event instanceof TraceEvent.Observed(_, NodeId node, RaftState state)
                    && state.role() == Role.CANDIDATE) {
                candidatesPerTerm.computeIfAbsent(state.term(), term -> new TreeSet<>()).add(node);
            }
        }
        return candidatesPerTerm.entrySet().stream()
                .anyMatch(entry -> entry.getValue().size() > 1 && !leaders.containsKey(entry.getKey()));
    }
}
