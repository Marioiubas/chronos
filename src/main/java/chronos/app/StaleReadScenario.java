package chronos.app;

import chronos.app.PartitionScenario.Start;
import chronos.consensus.ClientCommand;
import chronos.consensus.CommandCompleted;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.consensus.Reads;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.stream.Collectors;

/**
 * v1.7 demonstration (ADR-0018) of Ongaro's stale read (2014, §6.4): a leader cut off with a
 * client answers it from its own state machine after the rest elected a new leader and
 * committed a newer write. Five servers, a writer on the node after them and a reader on the
 * next. The writer writes {@link #FIRST} at {@link #WRITE_AT}; the reader reads at
 * {@link #READ_AT}. At {@link #CUT_AT} (or the first tick after with a leader) the leader and
 * the reader are cut off from the rest, and one tick later the writer is handed
 * {@link #SECOND}. One tick after the writer observes it completed, or after
 * {@link #DEADLINE} if it has not, the reader is handed a second read. The network heals at
 * {@link #HEAL_AT}. Each later tick of the schedule moves with the cut.
 */
public final class StaleReadScenario {
    public static final String NAME = "raft-stale-read";
    /** The side without the old leader must be a majority. */
    static final int MINIMUM_NODES = 3;
    static final String FIRST = "x=1";
    static final String SECOND = "x=2";
    static final String READ = RaftClient.READ_PREFIX + "x";
    static final SimTime WRITE_AT = new SimTime(40);
    static final SimTime READ_AT = new SimTime(60);
    public static final SimTime CUT_AT = new SimTime(80);
    static final SimTime DEADLINE = new SimTime(200);
    public static final SimTime HEAL_AT = new SimTime(260);
    public static final SimTime HORIZON = new SimTime(400);
    static final long TIMEOUT = 20;
    /** The modes this demo compares: reads at the leader (ADR-0018); follower reads have their own demo (ADR-0022). */
    static final List<ReadMode> MODES = List.of(ReadMode.LOCAL, ReadMode.READ_INDEX);

    private StaleReadScenario() {}

    /** One of {@link #MODES} by its label. */
    static ReadMode mode(String label) {
        ReadMode mode = ReadMode.parse(label);
        if (!MODES.contains(mode)) {
            throw new IllegalArgumentException("The stale-read demo reads at the leader: local or read-index, not " + label);
        }
        return mode;
    }

    /** A finished run: the cluster, its event count, the wait for a leader, who was cut off, the clients, and the second read's tick. */
    record Run(RaftCluster cluster, long events, long delay, NodeId oldLeader, NodeId writer, NodeId reader,
            SimTime secondReadAt) {}

    /** Runs on the demos' {@link RaftScenario#NODES} servers and {@link RaftScenario#LATENCY}. */
    static Run run(ReadMode mode, RaftConfig config, NetworkConditions conditions) {
        return run(mode, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    /** Runs the phases in time order; each decision uses only the state reached so far. */
    static Run run(ReadMode mode, int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        return run(mode, nodes, Mesh.uniform(latency), config, conditions);
    }

    /** Like the other, on {@code mesh}: one latency for every link, or regions for the servers (ADR-0035). */
    static Run run(ReadMode mode, int nodes, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + " needs at least " + MINIMUM_NODES + " nodes, not " + nodes);
        }
        if (!MODES.contains(mode)) {
            throw new IllegalArgumentException(NAME + " reads at the leader, not in mode " + mode.label());
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        NodeId writer = new NodeId(nodes + 1);
        NodeId reader = new NodeId(nodes + 2);
        var cluster = RaftCluster.withClients(RaftScenario.topology(mesh, nodes, 2), config, conditions, Map.of(
                writer, new RaftClient(servers, List.of(FIRST), RaftClient.Mode.EXACTLY_ONCE, mode, WRITE_AT.ticks(), TIMEOUT),
                reader, new RaftClient(servers, List.of(READ), RaftClient.Mode.EXACTLY_ONCE, mode, READ_AT.ticks(), TIMEOUT)));
        var network = cluster.network();
        Start start = PartitionScenario.runToFirstLeader(cluster, CUT_AT, HORIZON);
        long events = start.events();
        long delay = start.delay(CUT_AT);
        NodeId oldLeader = cluster.currentLeader().orElseThrow();
        network.schedulePartition(start.at(), List.of(oldLeader, reader));
        network.scheduleInput(start.at().plus(1), writer, new ClientCommand(SECOND));
        SimTime tick = start.at();
        SimTime deadline = DEADLINE.plus(delay);
        while (tick.compareTo(deadline) < 0 && !completed(cluster, SECOND)) {
            tick = tick.plus(1);
            events += network.runUntil(tick, RaftScenario.EVENT_BUDGET);
        }
        SimTime secondReadAt = tick.plus(1);
        network.scheduleInput(secondReadAt, reader, new ClientCommand(READ));
        network.scheduleHeal(HEAL_AT.plus(delay));
        events += network.runUntil(HORIZON.plus(delay), RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, delay, oldLeader, writer, reader, secondReadAt);
    }

    /** The trace, per-node states, and a summary: the cut, each read's answer, and the monitor result. */
    public static List<String> render(ReadMode mode, RaftConfig config, NetworkConditions conditions) {
        return render(mode, Mesh.uniform(RaftScenario.LATENCY), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    public static List<String> render(ReadMode mode, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        Run run = run(mode, RaftScenario.NODES, mesh, config, conditions);
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + mode.label(), config, mesh), run.cluster(),
                run.events());
        lines.add("# stale-read mode=" + mode.label() + (run.delay() > 0 ? " delay=" + run.delay() : "")
                + " cut=" + run.oldLeader() + "," + run.reader() + "@" + CUT_AT.plus(run.delay()).ticks()
                + " second-read=" + run.secondReadAt().ticks()
                + " reads=" + reads(run.cluster())
                + " leaders=" + RaftReport.leaders(run.cluster())
                + " converged=" + (run.cluster().converged() ? "yes" : "no")
                + " " + RaftReport.invariants(run.cluster()));
        return List.copyOf(lines);
    }

    /** Each answered read as {@code key=value@index:invoked-answered}, marked {@code stale} when it was. */
    static String reads(RaftCluster cluster) {
        List<Reads.Outcome> outcomes = Reads.of(cluster.network().trace());
        if (outcomes.isEmpty()) {
            return "none";
        }
        return outcomes.stream().map(outcome -> outcome.read().key() + "=" + outcome.read().value() + "@"
                + outcome.read().index() + ":" + outcome.read().invokedAt() + "-" + outcome.answeredAt().ticks()
                + (outcome.stale() ? ":stale" : "")).collect(Collectors.joining(","));
    }

    /** True once a client has observed {@code command} completed; only the writer writes. */
    static boolean completed(RaftCluster cluster, String command) {
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(_, _, CommandCompleted done) && done.command().equals(command)) {
                return true;
            }
        }
        return false;
    }
}
