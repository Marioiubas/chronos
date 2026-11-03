package chronos.app;

import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.SimulatedNetwork;
import chronos.network.Topology;
import java.util.List;
import java.util.Optional;

/**
 * v0.3 demonstration: five Raft nodes on a full mesh elect a leader; at {@link #CRASH_AT}
 * the current leader crashes and the rest elect a new one before {@link #HORIZON}.
 * Experiments can run it, and the other Raft demos, on other cluster sizes (ADR-0015).
 */
public final class RaftScenario {
    public static final String NAME = "raft-election";
    /** The demos' cluster size; experiments may use others. */
    public static final int NODES = 5;
    /** The survivors of the crashed leader must still be a majority. */
    static final int MINIMUM_NODES = 3;
    public static final RaftConfig CONFIG = new RaftConfig(20, 40, 8);
    /** The demos' link latency in ticks; experiments may use others (ADR-0017). */
    static final long LATENCY = 2;
    public static final SimTime CRASH_AT = new SimTime(80);
    public static final SimTime HORIZON = new SimTime(160);
    static final long EVENT_BUDGET = 100_000;

    private RaftScenario() {}

    public static Topology topology() {
        return Topology.fullMesh(NODES, LATENCY);
    }

    /**
     * A started cluster of {@code nodes} on a full mesh with {@code latency} ticks per link, for a
     * scenario that needs at least {@code minimum}; fewer fail explicitly rather than run a
     * schedule that means nothing.
     */
    static RaftCluster cluster(String scenario, int nodes, int minimum, long latency, RaftConfig config,
            NetworkConditions conditions) {
        return cluster(scenario, nodes, minimum, Mesh.uniform(latency), config, conditions);
    }

    /** Like the other, on {@code mesh}: one latency for every link, or regions for the servers (ADR-0035). */
    static RaftCluster cluster(String scenario, int nodes, int minimum, Mesh mesh, RaftConfig config,
            NetworkConditions conditions) {
        if (nodes < minimum) {
            throw new IllegalArgumentException(scenario + " needs at least " + minimum + " nodes, not " + nodes);
        }
        return new RaftCluster(topology(mesh, nodes, 0), config, conditions);
    }

    /**
     * The demos' full mesh of {@code servers} servers and then {@code clients} clients (ADR-0035): without regions
     * every link takes the mesh's latency, as {@link Topology#fullMesh} builds it; with regions, which must name
     * every server, client {@code i} (from 1) sits in the region of server ((i - 1) mod servers) + 1, the server a
     * follower-reading client of the readers demo reads at.
     */
    static Topology topology(Mesh mesh, int servers, int clients) {
        if (mesh.isPlaced() && mesh.regions().length() != servers) {
            throw new IllegalArgumentException("regions=" + mesh.regions() + " places " + mesh.regions().length()
                    + " servers, not " + servers);
        }
        return mesh.topology(servers + clients, servers);
    }

    /** A finished run: the cluster, its scheduler event count, and the crashed leader if any. */
    record Run(RaftCluster cluster, long events, Optional<NodeId> crashedLeader) {
        SimulatedNetwork network() {
            return cluster.network();
        }
    }

    /** Runs on the demos' {@link #NODES} nodes and {@link #LATENCY}. */
    static Run run(RaftConfig config, NetworkConditions conditions) {
        return run(NODES, LATENCY, config, conditions);
    }

    /** Runs to {@link #CRASH_AT}, crashes whichever node then leads, and continues to {@link #HORIZON}. */
    static Run run(int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        return run(nodes, Mesh.uniform(latency), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    static Run run(int nodes, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        var cluster = cluster(NAME, nodes, MINIMUM_NODES, mesh, config, conditions);
        long events = cluster.network().runUntil(CRASH_AT, EVENT_BUDGET);
        Optional<NodeId> leader = cluster.currentLeader();
        leader.ifPresent(id -> cluster.network().scheduleCrash(CRASH_AT, id));
        events += cluster.network().runUntil(HORIZON, EVENT_BUDGET);
        return new Run(cluster, events, leader);
    }

    /** The trace, per-node states, and a Raft summary with the invariant result. */
    public static List<String> render(RaftConfig config, NetworkConditions conditions) {
        return render(Mesh.uniform(LATENCY), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    public static List<String> render(Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        Run run = run(NODES, mesh, config, conditions);
        var lines = RaftReport.body(RaftReport.name(NAME, config, mesh), run.cluster(), run.events());
        lines.add("# raft crash=" + run.crashedLeader().map(id -> id + "@" + CRASH_AT.ticks()).orElse("none")
                + " leaders=" + RaftReport.leaders(run.cluster()) + " " + RaftReport.invariants(run.cluster()));
        return List.copyOf(lines);
    }
}
