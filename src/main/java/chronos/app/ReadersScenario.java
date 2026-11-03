package chronos.app;

import chronos.consensus.ClientPolicy;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.RaftMessage;
import chronos.consensus.ReadMode;
import chronos.consensus.Reads;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.TreeMap;

/**
 * v1.11 demonstration (ADR-0022) of follower reads (Ongaro 2014, §6.4): the servers, a writer on
 * the node after them that writes {@code x=1} to {@code x=4} from {@link #WRITES_FROM}, and
 * {@link #READERS} readers on the next nodes, each reading {@code x} {@link #READS} times from
 * {@link #READS_FROM} with a window of {@link #WINDOW}. In {@link ReadMode#FOLLOWER} mode reader
 * {@code i} (from 1) reads at the server after the {@code i}th, wrapping around; in
 * {@link ReadMode#READ_INDEX} mode every reader reads at the leader. Since ADR-0035, in
 * {@link ReadMode#SERIALIZABLE} mode reader {@code i} reads at the same server as in follower mode, which
 * answers at once from its own state; and on a mesh with regions every client sits with a server, the writer
 * with n1 and reader {@code i} with the server it reads at in those two modes. The run ends at
 * {@link #HORIZON}.
 */
public final class ReadersScenario {
    public static final String NAME = "raft-readers";
    /** The two linearizable modes compared: reads at the leader, and at followers. */
    static final List<ReadMode> MODES = List.of(ReadMode.READ_INDEX, ReadMode.FOLLOWER);
    /** Every mode the demo runs: {@link #MODES}, then serializable reads at the followers' homes (ADR-0035). */
    static final List<ReadMode> ALL_MODES = List.of(ReadMode.READ_INDEX, ReadMode.FOLLOWER, ReadMode.SERIALIZABLE);
    static final List<String> WRITES = List.of("x=1", "x=2", "x=3", "x=4");
    static final int READERS = 3;
    static final int READS = 12;
    static final int WINDOW = 4;
    public static final SimTime WRITES_FROM = new SimTime(40);
    public static final SimTime READS_FROM = new SimTime(45);
    public static final SimTime HORIZON = new SimTime(300);
    /**
     * Longer than a follower read that waits for the next read-index request without faults (10 latencies) on one
     * latency everywhere; on servers in regions a far leader can make reads wait longer (ADR-0035).
     */
    static final long TIMEOUT = 40;
    static final int MINIMUM_NODES = 3;

    private ReadersScenario() {}

    /** A finished run: the cluster, its event count, the writer, and the readers. */
    record Run(RaftCluster cluster, long events, NodeId writer, List<NodeId> readers) {}

    /** One of {@link #ALL_MODES} by its label. */
    static ReadMode mode(String label) {
        ReadMode mode = ReadMode.parse(label);
        if (!ALL_MODES.contains(mode)) {
            throw new IllegalArgumentException("The readers demo compares read-index, follower, and serializable, not "
                    + label);
        }
        return mode;
    }

    /** Runs on the demos' {@link RaftScenario#NODES} servers and {@link RaftScenario#LATENCY}. */
    static Run run(ReadMode mode, RaftConfig config, NetworkConditions conditions) {
        return run(mode, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    static Run run(ReadMode mode, int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        return run(mode, nodes, Mesh.uniform(latency), config, conditions);
    }

    /** Like the other, on {@code mesh}: one latency for every link, or regions for the servers (ADR-0035). */
    static Run run(ReadMode mode, int nodes, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + " needs at least " + MINIMUM_NODES + " nodes, not " + nodes);
        }
        if (!ALL_MODES.contains(mode)) {
            throw new IllegalArgumentException(NAME + " compares read-index, follower, and serializable, not "
                    + mode.label());
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        NodeId writer = new NodeId(nodes + 1);
        var clients = new TreeMap<NodeId, RaftClient>();
        clients.put(writer, new RaftClient(servers, WRITES,
                ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, WRITES_FROM.ticks(), TIMEOUT)));
        var readers = new ArrayList<NodeId>();
        for (int reader = 1; reader <= READERS; reader++) {
            var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, READS_FROM.ticks(), TIMEOUT).withWindow(WINDOW);
            if (mode.readsAtHome()) {
                policy = policy.readingAt(servers.get(reader % nodes), mode);
            }
            NodeId id = new NodeId(nodes + 1 + reader);
            readers.add(id);
            clients.put(id, new RaftClient(servers, Collections.nCopies(READS, "?x"), policy));
        }
        var cluster = RaftCluster.withClients(RaftScenario.topology(mesh, nodes, 1 + READERS), config, conditions,
                clients);
        long events = cluster.network().runUntil(HORIZON, RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, writer, List.copyOf(readers));
    }

    /** The trace, per-node states, and a summary: reads answered, staleness, latency, and the busiest server. */
    public static List<String> render(ReadMode mode, RaftConfig config, NetworkConditions conditions) {
        return render(mode, Mesh.uniform(RaftScenario.LATENCY), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    public static List<String> render(ReadMode mode, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        Run run = run(mode, RaftScenario.NODES, mesh, config, conditions);
        RaftCluster cluster = run.cluster();
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + mode.label(), config, mesh), cluster, run.events());
        var metrics = RunMetrics.of(new ScenarioRun(cluster, run.events()));
        List<Reads.Outcome> reads = Reads.of(cluster.network().trace());
        lines.add("# readers mode=" + mode.label() + " writer=" + run.writer() + " readers=" + run.readers()
                + " writes=" + metrics.get(Metric.CLIENT_COMPLETED).orElseThrow() + "/" + WRITES.size()
                + " reads=" + reads.size() + "/" + READERS * READS
                + " stale=" + metrics.get(Metric.STALE_READS).orElseThrow()
                + " read-ticks=" + metrics.get(Metric.READ_TICKS).orElseThrow()
                + " read-index-requests=" + readIndexRequests(cluster)
                + " busiest=" + busiest(cluster) + ":" + metrics.get(Metric.BUSIEST_MESSAGES).orElseThrow()
                + " leaders=" + RaftReport.leaders(cluster)
                + " converged=" + (cluster.converged() ? "yes" : "no")
                + " " + RaftReport.invariants(cluster));
        return List.copyOf(lines);
    }

    /** How many read-index requests followers sent. */
    static long readIndexRequests(RaftCluster cluster) {
        return cluster.network().trace().stream().filter(event -> event instanceof TraceEvent.Sent(_, var message)
                && message.body() instanceof RaftMessage.ReadIndex).count();
    }

    /** The server that sent and received the most messages; the lowest-numbered one on a tie. */
    static NodeId busiest(RaftCluster cluster) {
        var traffic = new TreeMap<NodeId, Long>();
        for (TraceEvent event : cluster.network().trace()) {
            switch (event) {
                case TraceEvent.Sent(_, var message) -> traffic.merge(message.source(), 1L, Long::sum);
                case TraceEvent.Delivered(_, var message) -> traffic.merge(message.destination(), 1L, Long::sum);
                default -> { }
            }
        }
        NodeId busiest = cluster.members().getFirst();
        for (NodeId server : cluster.members()) {
            if (traffic.getOrDefault(server, 0L) > traffic.getOrDefault(busiest, 0L)) {
                busiest = server;
            }
        }
        return busiest;
    }
}
