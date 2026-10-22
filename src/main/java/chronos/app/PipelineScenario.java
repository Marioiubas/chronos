package chronos.app;

import chronos.consensus.ClientPolicy;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * v1.11 demonstration (ADR-0022) of several operations in flight (Ongaro 2014, §6.3): the
 * servers and an exactly-once client on the node after them, which writes {@code x=1} to
 * {@code x=16} from {@link #WRITES_FROM} with a window of operations outstanding. The run ends at
 * {@link #HORIZON}. With jitter or loss, writes in flight may execute out of order, and the last
 * value of {@code x} need not be 16 (§11.1.2: Raft gives no FIFO client order).
 */
public final class PipelineScenario {
    public static final String NAME = "raft-pipeline";
    /** The windows the catalog names. */
    static final List<Integer> WINDOWS = List.of(1, 2, 4, 8);
    static final int WRITES = 16;
    public static final SimTime WRITES_FROM = new SimTime(40);
    public static final SimTime HORIZON = new SimTime(400);
    static final long TIMEOUT = 20;
    static final int MINIMUM_NODES = 3;

    private PipelineScenario() {}

    /** A finished run: the cluster, its event count, and the client. */
    record Run(RaftCluster cluster, long events, NodeId client) {}

    /** The client's writes, {@code x=1} to {@code x=16}. */
    static List<String> writes() {
        var writes = new ArrayList<String>();
        for (int write = 1; write <= WRITES; write++) {
            writes.add("x=" + write);
        }
        return writes;
    }

    /** A window by its label: a whole number of at least 1. */
    static int window(String label) {
        try {
            int window = Integer.parseInt(label);
            if (window >= 1) {
                return window;
            }
        } catch (NumberFormatException notANumber) {
            // reported below
        }
        throw new IllegalArgumentException("The pipeline demo needs a window of at least 1, not " + label);
    }

    /** Runs on the demos' {@link RaftScenario#NODES} servers and {@link RaftScenario#LATENCY}. */
    static Run run(int window, RaftConfig config, NetworkConditions conditions) {
        return run(window, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    static Run run(int window, int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + " needs at least " + MINIMUM_NODES + " nodes, not " + nodes);
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        NodeId client = new NodeId(nodes + 1);
        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, WRITES_FROM.ticks(), TIMEOUT).withWindow(window);
        var cluster = RaftCluster.withClients(Topology.fullMesh(nodes + 1, latency), config, conditions,
                Map.of(client, new RaftClient(servers, writes(), policy)));
        long events = cluster.network().runUntil(HORIZON, RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, client);
    }

    /** The trace, per-node states, and a summary: when the client finished, the order, x, and the sessions. */
    public static List<String> render(int window, RaftConfig config, NetworkConditions conditions) {
        Run run = run(window, config, conditions);
        RaftCluster cluster = run.cluster();
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + window, config), cluster, run.events());
        var metrics = RunMetrics.of(new ScenarioRun(cluster, run.events()));
        NodeId reporter = cluster.currentLeader().orElse(cluster.members().getFirst());
        lines.add("# pipeline client=" + run.client() + " window=" + window
                + " finish=" + text(metrics, Metric.CLIENT_FINISH)
                + " completed=" + metrics.get(Metric.CLIENT_COMPLETED).orElseThrow() + "/" + WRITES
                + " duplicates=" + metrics.get(Metric.CLIENT_DUPLICATES).orElseThrow()
                + " reordered=" + metrics.get(Metric.REORDERED_WRITES).orElseThrow()
                + " x@" + reporter + "=" + cluster.node(reporter).value("x")
                + " session-size=" + metrics.get(Metric.SESSION_SIZE).orElseThrow()
                + " leaders=" + RaftReport.leaders(cluster)
                + " converged=" + (cluster.converged() ? "yes" : "no")
                + " " + RaftReport.invariants(cluster));
        return List.copyOf(lines);
    }

    /** The metric's value, or {@code none} when it is missing. */
    static String text(RunMetrics metrics, Metric metric) {
        var value = metrics.get(metric);
        return value.isPresent() ? Long.toString(value.getAsLong()) : "none";
    }
}
