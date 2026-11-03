package chronos.app;

import chronos.app.PartitionScenario.Start;
import chronos.consensus.ClientCommand;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.SnapshotInstalled;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

/**
 * v1.9 demonstration (ADR-0020) of a server that falls far behind (Ongaro 2014, chapter 5). Five
 * servers and a writer client on the node after them, handed a write every {@link #WRITE_EVERY}
 * ticks from {@link #WRITES_FROM}, cycling over the four {@link #KEYS} ({@code a=1}, {@code b=2},
 * {@code c=3}, {@code d=4}, {@code a=5}, ...), so the state stays at four keys while the log
 * grows. At {@link #CRASH_AT} (or the first tick after with a leader) the server after the leader
 * is crashed; it recovers {@link #RECOVER_AFTER} ticks later, and the run ends {@link #RUN_AFTER}
 * ticks after its recovery. Without snapshots the leader sends it the missed entries in batches;
 * with a snapshot threshold, the leader has discarded them and installs its snapshot instead.
 * Since v1.23 (ADR-0034) the writer may instead give each write a key of its own ({@code k01=1},
 * {@code k02=2}, ...: {@code wide}), so the state grows with the log and a snapshot carries as many
 * records as the entries it replaces.
 */
public final class CatchUpScenario {
    public static final String NAME = "raft-catch-up";
    public static final SimTime WRITES_FROM = new SimTime(40);
    static final long WRITE_EVERY = 10;
    static final int WRITES = 36;
    static final List<String> KEYS = List.of("a", "b", "c", "d");
    public static final SimTime CRASH_AT = new SimTime(60);
    static final long RECOVER_AFTER = 240;
    static final long RUN_AFTER = 140;
    static final long TIMEOUT = 20;
    /** The smallest cluster whose servers left after the crash are a majority. */
    static final int MINIMUM_NODES = 3;

    private CatchUpScenario() {}

    /**
     * A finished run: the cluster, its event count, the wait for a leader, the leader then, the
     * server crashed, the client, and when the server was crashed.
     */
    record Run(RaftCluster cluster, long events, long delay, NodeId leader, NodeId crashed, NodeId client,
            SimTime crashAt) {
        SimTime recoverAt() {
            return crashAt.plus(RECOVER_AFTER);
        }
    }

    /** The command of write {@code write}, counting from 0: {@code a=1}, {@code b=2}, ... */
    static String command(int write) {
        return KEYS.get(write % KEYS.size()) + "=" + (write + 1);
    }

    /**
     * ADR-0034: the command of write {@code write} with a key per write: {@code k01=1}, {@code k02=2}, ...; two digits,
     * so that a snapshot's keys, in order, are the writes in order.
     */
    static String command(boolean wide, int write) {
        return wide ? String.format(java.util.Locale.ROOT, "k%02d=%d", write + 1, write + 1) : command(write);
    }

    /** Runs on the demos' {@link RaftScenario#NODES} servers and {@link RaftScenario#LATENCY}. */
    static Run run(RaftConfig config, NetworkConditions conditions) {
        return run(false, config, conditions);
    }

    /** Like {@link #run(RaftConfig, NetworkConditions)}, with a key per write when {@code wide} (ADR-0034). */
    static Run run(boolean wide, RaftConfig config, NetworkConditions conditions) {
        return run(wide, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    /** The four keys' run on {@code nodes} servers with {@code latency}. */
    static Run run(int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        return run(false, nodes, latency, config, conditions);
    }

    /** Like the other, with every link taking {@code latency}. */
    static Run run(boolean wide, int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        return run(wide, nodes, Mesh.uniform(latency), config, conditions);
    }

    /**
     * Runs the phases in time order; each decision uses only the state reached so far. The links are {@code mesh}'s:
     * one latency for every link, or regions for the servers, the writer with n1 (ADR-0035).
     */
    static Run run(boolean wide, int nodes, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + " needs at least " + MINIMUM_NODES + " nodes, not " + nodes);
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        NodeId client = new NodeId(nodes + 1);
        var cluster = RaftCluster.withClients(RaftScenario.topology(mesh, nodes, 1), config, conditions, Map.of(
                client, new RaftClient(servers, List.of(), RaftClient.Mode.EXACTLY_ONCE, WRITES_FROM.ticks(), TIMEOUT)));
        var network = cluster.network();
        for (int write = 0; write < WRITES; write++) {
            network.scheduleInput(WRITES_FROM.plus(write * WRITE_EVERY), client, new ClientCommand(command(wide, write)));
        }
        Start start = PartitionScenario.runToFirstLeader(cluster, CRASH_AT, CRASH_AT.plus(RECOVER_AFTER));
        NodeId leader = cluster.currentLeader().orElseThrow();
        NodeId crashed = servers.get((servers.indexOf(leader) + 1) % servers.size());
        SimTime crashAt = start.at();
        network.scheduleCrash(crashAt, crashed);
        SimTime recoverAt = crashAt.plus(RECOVER_AFTER);
        network.scheduleRecover(recoverAt, crashed);
        long events = start.events() + network.runUntil(recoverAt.plus(RUN_AFTER), RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, start.delay(CRASH_AT), leader, crashed, client, crashAt);
    }

    /** The trace, per-node states, and a summary: the crash, how the server caught up, and the monitor result. */
    public static List<String> render(RaftConfig config, NetworkConditions conditions) {
        return render(false, config, conditions);
    }

    /** Like {@link #render(RaftConfig, NetworkConditions)}, with a key per write when {@code wide} (ADR-0034). */
    public static List<String> render(boolean wide, RaftConfig config, NetworkConditions conditions) {
        return render(wide, Mesh.uniform(RaftScenario.LATENCY), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    public static List<String> render(boolean wide, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        Run run = run(wide, RaftScenario.NODES, mesh, config, conditions);
        RaftCluster cluster = run.cluster();
        var lines = RaftReport.body(RaftReport.name(wide ? NAME + "-wide" : NAME, config, mesh), cluster,
                run.events());
        var metrics = RunMetrics.of(new ScenarioRun(cluster, run.events()));
        lines.add("# catch-up" + (run.delay() > 0 ? " delay=" + run.delay() : "")
                + " leader=" + run.leader()
                + " crash=" + run.crashed() + "@" + run.crashAt().ticks()
                + " recover=" + run.crashed() + "@" + run.recoverAt().ticks()
                + " snapshots-taken=" + metrics.get(Metric.SNAPSHOTS_TAKEN).orElseThrow()
                + " installed=" + installs(cluster)
                + " entries-sent=" + metrics.get(Metric.ENTRIES_SENT).orElseThrow()
                + " max-log=" + metrics.get(Metric.MAX_LOG).orElseThrow()
                + (sized(wide, config, conditions) ? " records-sent=" + metrics.get(Metric.RECORDS_SENT).orElseThrow()
                        + " snapshot-records=" + metrics.get(Metric.SNAPSHOT_RECORDS).orElseThrow()
                        + " catch-up-ticks=" + cell(metrics.get(Metric.CATCH_UP_TICKS)) : "")
                + " writes=" + HandoverScenario.completed(cluster) + "/" + WRITES
                + " leaders=" + RaftReport.leaders(cluster)
                + " converged=" + (cluster.converged() ? "yes" : "no")
                + " " + RaftReport.invariants(cluster));
        return List.copyOf(lines);
    }

    /**
     * ADR-0034: whether a run uses any of v1.23's options (a key per write, a bandwidth, chunks, or the anchor), and so
     * reports the records sent and the catch-up; without them the summary prints as before.
     */
    private static boolean sized(boolean wide, RaftConfig config, NetworkConditions conditions) {
        return wide || conditions.bandwidth() > 0 || config.snapshotChunk() > 0 || config.snapshotAnchor();
    }

    private static String cell(java.util.OptionalLong value) {
        return value.isPresent() ? Long.toString(value.getAsLong()) : "none";
    }

    /** Each installed snapshot as {@code node@tick:index}; {@code none} without. */
    private static String installs(RaftCluster cluster) {
        var installs = new ArrayList<String>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(SimTime time, NodeId node, SnapshotInstalled installed)) {
                installs.add(node + "@" + time.ticks() + ":" + installed.index());
            }
        }
        return installs.isEmpty() ? "none" : String.join(",", installs);
    }
}
