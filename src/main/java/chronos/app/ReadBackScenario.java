package chronos.app;

import chronos.consensus.ClientPolicy;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import java.util.ArrayList;
import java.util.List;
import java.util.TreeMap;

/**
 * v1.25 demonstration (ADR-0036) of reads that follow a client's own writes (Ongaro 2014, §6.4.1, p. 75): the
 * servers and {@link #CLIENTS} exactly-once clients on the nodes after them, each with its own key ({@link #KEYS}) and
 * one operation at a time, which from {@link #START} write the key and read it back, {@link #WRITES} times:
 * {@code a=1}, {@code ?a}, {@code a=2}, {@code ?a}, and so on. Client {@code i} (from 1) reads at server
 * {@code ((i - 1) mod servers) + 1}, the server it sits with on a mesh with regions (ADR-0035), in
 * {@link ReadMode#FOLLOWER} and {@link ReadMode#SERIALIZABLE} modes, and at its guess of the leader in
 * {@link ReadMode#READ_INDEX} mode. With {@code seen} every client tracks the highest index it has seen and sends it
 * with every request, so a server answers its read only once it has applied the client's write. The run ends at
 * {@link #HORIZON}.
 */
public final class ReadBackScenario {
    public static final String NAME = "raft-read-back";
    /** The read modes the demo compares: at the leader, at a follower through a read index, and serializable. */
    static final List<ReadMode> MODES = List.of(ReadMode.READ_INDEX, ReadMode.FOLLOWER, ReadMode.SERIALIZABLE);
    static final int CLIENTS = 4;
    static final List<String> KEYS = List.of("a", "b", "c", "d");
    static final int WRITES = 6;
    public static final SimTime START = new SimTime(40);
    /** Long enough for every read at a leader in the smaller region to finish at far 8 without faults (ADR-0035). */
    public static final SimTime HORIZON = new SimTime(500);
    /** The readers demo's timeout (ADR-0022): the maximum election timeout. */
    static final long TIMEOUT = 40;
    static final int MINIMUM_NODES = 3;

    private ReadBackScenario() {}

    /** A finished run: the cluster, its event count, and the clients. */
    record Run(RaftCluster cluster, long events, List<NodeId> clients) {}

    /** One of {@link #MODES} by its label. */
    static ReadMode mode(String label) {
        ReadMode mode = ReadMode.parse(label);
        if (!MODES.contains(mode)) {
            throw new IllegalArgumentException("The read-back demo compares read-index, follower, and serializable, not "
                    + label);
        }
        return mode;
    }

    /** A client's operations: {@code key=1}, {@code ?key}, ... {@code key=6}, {@code ?key}. */
    static List<String> operations(String key) {
        var operations = new ArrayList<String>();
        for (int write = 1; write <= WRITES; write++) {
            operations.add(key + "=" + write);
            operations.add(RaftClient.READ_PREFIX + key);
        }
        return List.copyOf(operations);
    }

    /** The scenario's name: {@code read-back-MODE}, then {@code -seen} when the clients track what they have seen. */
    static String label(ReadMode mode, boolean seen) {
        return "read-back-" + mode.label() + (seen ? "-seen" : "");
    }

    /** Runs on {@code nodes} servers linked by {@code mesh}: one latency for every link, or regions (ADR-0035). */
    static Run run(ReadMode mode, boolean seen, int nodes, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + " needs at least " + MINIMUM_NODES + " nodes, not " + nodes);
        }
        if (!MODES.contains(mode)) {
            throw new IllegalArgumentException(NAME + " compares read-index, follower, and serializable, not "
                    + mode.label());
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        var clients = new TreeMap<NodeId, RaftClient>();
        for (int client = 1; client <= CLIENTS; client++) {
            var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, START.ticks(), TIMEOUT).withSeen(seen);
            if (mode.readsAtHome()) {
                policy = policy.readingAt(servers.get((client - 1) % nodes), mode);
            }
            clients.put(new NodeId(nodes + client), new RaftClient(servers, operations(KEYS.get(client - 1)), policy));
        }
        var cluster = RaftCluster.withClients(RaftScenario.topology(mesh, nodes, CLIENTS), config, conditions, clients);
        long events = cluster.network().runUntil(HORIZON, RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, List.copyOf(clients.keySet()));
    }

    /** The trace, per-node states, and a summary: writes, reads, what they missed, latency, and the busiest server. */
    public static List<String> render(ReadMode mode, boolean seen, Mesh mesh, RaftConfig config,
            NetworkConditions conditions) {
        Run run = run(mode, seen, RaftScenario.NODES, mesh, config, conditions);
        RaftCluster cluster = run.cluster();
        var lines = RaftReport.body(RaftReport.name("raft-" + label(mode, seen), config, mesh), cluster, run.events());
        var metrics = RunMetrics.of(new ScenarioRun(cluster, run.events()));
        lines.add("# read-back mode=" + mode.label() + (seen ? " seen=on" : "") + " clients=" + run.clients()
                + " writes=" + metrics.get(Metric.CLIENT_COMPLETED).orElseThrow() + "/" + CLIENTS * WRITES
                + " reads=" + metrics.get(Metric.CLIENT_READS).orElseThrow() + "/" + CLIENTS * WRITES
                + " missed-own=" + metrics.get(Metric.MISSED_OWN_WRITES).orElseThrow()
                + " backward=" + metrics.get(Metric.BACKWARD_READS).orElseThrow()
                + " held=" + metrics.get(Metric.HELD_READS).orElseThrow()
                + " stale=" + metrics.get(Metric.STALE_READS).orElseThrow()
                + " read-ticks=" + metrics.get(Metric.READ_TICKS).orElseThrow()
                + " finish=" + PipelineScenario.text(metrics, Metric.CLIENT_FINISH)
                + " busiest=" + ReadersScenario.busiest(cluster) + ":" + metrics.get(Metric.BUSIEST_MESSAGES).orElseThrow()
                + " leaders=" + RaftReport.leaders(cluster)
                + " converged=" + (cluster.converged() ? "yes" : "no")
                + " " + RaftReport.invariants(cluster));
        return List.copyOf(lines);
    }
}
