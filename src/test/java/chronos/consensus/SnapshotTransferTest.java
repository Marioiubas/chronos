package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.testing.TestSupport.TestCase;
import java.util.List;
import java.util.Map;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0034: snapshots sent in chunks, and AppendEntries anchored at the snapshot for a follower one reply behind; one
 * real RaftNode (n1) against scripted peers, every link of latency 1, and clusters under faults.
 */
public final class SnapshotTransferTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);

    public static List<TestCase> cases() {
        var suite = new SnapshotTransferTest();
        return List.of(
                new TestCase("SnapshotTransferTest.theMonitorComparesFinalStates", suite::theMonitorComparesFinalStates)
        );
    }

    private void theMonitorComparesFinalStates() {
        // An impossible start: n3 holds x=2 where the others hold x=1, all at index 1 of term 1. Whoever leads, its
        // no-op at 2 passes every consistency check, so the servers apply different states through the same index.
        var logs = Map.of(N1, List.of(new LogEntry(1, "x=1")), N2, List.of(new LogEntry(1, "x=1")),
                N3, List.of(new LogEntry(1, "x=2")));
        var cluster = new RaftCluster(Topology.fullMesh(3, 1), new RaftConfig(10, 20, 3), NetworkConditions.FIXED, logs);
        cluster.network().runUntil(new SimTime(80), 10_000);
        assertTrue(cluster.violations().stream().anyMatch(violation -> violation.contains(" but holds the state ")));
    }
}
