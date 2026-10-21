package chronos.visualization;

import chronos.consensus.RaftConfig;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import java.util.Objects;

/**
 * The cluster a lab session runs: {@code nodes} Raft members on a full mesh whose links
 * all have {@code latency} ticks, with the given Raft timing and network conditions.
 */
public record LabSetup(int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
    /** Five nodes, latency 2, timeouts 20-40, heartbeat 8, fixed latency: the Raft demos' setup. */
    public static final LabSetup DEFAULT = new LabSetup(5, 2, new RaftConfig(20, 40, 8), NetworkConditions.FIXED);

    public LabSetup {
        if (nodes < 1 || latency < 1) {
            throw new IllegalArgumentException("A lab needs at least one node and latency >= 1");
        }
        Objects.requireNonNull(config, "config");
        Objects.requireNonNull(conditions, "conditions");
    }

    public Topology topology() {
        return Topology.fullMesh(nodes, latency);
    }

    /** The same setup with other network conditions. */
    public LabSetup with(NetworkConditions newConditions) {
        return new LabSetup(nodes, latency, config, newConditions);
    }

    /** The same setup with PreVote switched on or off (ADR-0012). */
    public LabSetup withPreVote(boolean enabled) {
        return new LabSetup(nodes, latency, config.withPreVote(enabled), conditions);
    }

    /** The same setup with CheckQuorum switched on or off (ADR-0013). */
    public LabSetup withCheckQuorum(boolean enabled) {
        return new LabSetup(nodes, latency, config.withCheckQuorum(enabled), conditions);
    }

    /** The same setup with the vote lease switched on or off (ADR-0021). */
    public LabSetup withVoteLease(boolean enabled) {
        return new LabSetup(nodes, latency, config.withVoteLease(enabled), conditions);
    }

    /** The same setup with another snapshot threshold (ADR-0020); 0 never compacts. */
    public LabSetup withSnapshotThreshold(int entries) {
        return new LabSetup(nodes, latency, config.withSnapshotThreshold(entries), conditions);
    }
}
