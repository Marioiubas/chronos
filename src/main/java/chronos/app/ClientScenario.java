package chronos.app;

import chronos.consensus.CommandAbandoned;
import chronos.consensus.CommandCompleted;
import chronos.consensus.EntryApplied;
import chronos.consensus.LogEntry;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.RaftNode;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * v1.5 demonstration (ADR-0016) of the case in Ongaro's dissertation, §6.3: a leader commits
 * a client's command and crashes before answering. Five servers and a client on a sixth node
 * (on other sizes, the node after the servers); the client sends {@link #COMMANDS} from
 * {@link #START_AT}. At the first tick at which a majority of servers stores the third
 * command, the leader is crashed one tick later, before the followers' acknowledgements
 * reach it. (If that has not happened by {@link #CRASH_DEADLINE}, whichever node leads then
 * is crashed one tick later.) The new leader must hold the entry, commits it, and stays
 * silent, so the client times out and retries, in its {@link RaftClient.Mode}.
 */
public final class ClientScenario {
    public static final String NAME = "raft-client";
    /** The survivors of the crashed leader must still be a majority. */
    static final int MINIMUM_NODES = 3;
    static final List<String> COMMANDS = List.of("x=1", "x=2", "x=3", "x=4", "x=5", "x=6");
    /** The command whose leader is crashed: the third. */
    static final int CRASH_COMMAND = 2;
    public static final SimTime START_AT = new SimTime(40);
    static final long TIMEOUT = 20;
    static final SimTime CRASH_DEADLINE = new SimTime(150);
    public static final SimTime HORIZON = new SimTime(300);

    private ClientScenario() {}

    /** A finished run: the cluster, its event count, the client's node, and the crashed leader and tick, if any. */
    record Run(RaftCluster cluster, long events, NodeId client, Optional<NodeId> crashed, SimTime crashAt) {
        RaftClient behavior() {
            return cluster.clients().get(client);
        }
    }

    /** Runs on the demos' {@link RaftScenario#NODES} servers and {@link RaftScenario#LATENCY}. */
    static Run run(RaftClient.Mode mode, RaftConfig config, NetworkConditions conditions) {
        return run(mode, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    /**
     * Runs the phases in time order; each decision uses only the state reached so far. Every
     * link, the client's included, has {@code latency} ticks.
     */
    static Run run(RaftClient.Mode mode, int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        return run(mode, nodes, Mesh.uniform(latency), config, conditions);
    }

    /** Like the other, on {@code mesh}: one latency for every link, or regions for the servers (ADR-0035). */
    static Run run(RaftClient.Mode mode, int nodes, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + " needs at least " + MINIMUM_NODES + " nodes, not " + nodes);
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        NodeId client = new NodeId(nodes + 1);
        var cluster = RaftCluster.withClients(RaftScenario.topology(mesh, nodes, 1), config, conditions,
                Map.of(client, new RaftClient(servers, COMMANDS, mode, START_AT.ticks(), TIMEOUT)));
        var network = cluster.network();
        long events = network.runUntil(START_AT, RaftScenario.EVENT_BUDGET);
        SimTime tick = START_AT;
        while (tick.compareTo(CRASH_DEADLINE) < 0 && !storedOnMajority(cluster, COMMANDS.get(CRASH_COMMAND))) {
            tick = tick.plus(1);
            events += network.runUntil(tick, RaftScenario.EVENT_BUDGET);
        }
        SimTime crashAt = tick.plus(1);
        Optional<NodeId> leader = cluster.currentLeader();
        leader.ifPresent(id -> network.scheduleCrash(crashAt, id));
        events += network.runUntil(HORIZON, RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, client, leader, crashAt);
    }

    /** The trace, per-node states, and a summary: the crash, each command's fate, and the monitor result. */
    public static List<String> render(RaftClient.Mode mode, RaftConfig config, NetworkConditions conditions) {
        return render(mode, Mesh.uniform(RaftScenario.LATENCY), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    public static List<String> render(RaftClient.Mode mode, Mesh mesh, RaftConfig config,
            NetworkConditions conditions) {
        Run run = run(mode, RaftScenario.NODES, mesh, config, conditions);
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + mode.label(), config, mesh), run.cluster(),
                run.events());
        var fates = new ArrayList<String>();
        for (String command : COMMANDS) {
            fates.add(command + ":" + outcome(run.cluster(), command) + ":executed=" + executions(run.cluster(), command));
        }
        lines.add("# client " + run.client() + " mode=" + mode.label()
                + " crash=" + run.crashed().map(id -> id + "@" + run.crashAt().ticks()).orElse("none")
                + " commands=" + String.join(",", fates)
                + " leaders=" + RaftReport.leaders(run.cluster())
                + " converged=" + (run.cluster().converged() ? "yes" : "no")
                + " " + RaftReport.invariants(run.cluster()));
        return List.copyOf(lines);
    }

    /** {@code completed}, {@code abandoned}, or {@code pending} (no answer by the horizon), from the client's observations. */
    static String outcome(RaftCluster cluster, String command) {
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(_, _, CommandCompleted completed) && completed.command().equals(command)) {
                return "completed";
            }
            if (event instanceof TraceEvent.Observed(_, _, CommandAbandoned abandoned) && abandoned.command().equals(command)) {
                return "abandoned";
            }
        }
        return "pending";
    }

    /** How many distinct log indexes executed the command (ignored duplicates excluded). */
    static int executions(RaftCluster cluster, String command) {
        var executed = new TreeMap<Long, Boolean>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(_, _, EntryApplied applied)
                    && applied.request() != null && applied.command().equals(command)) {
                executed.putIfAbsent(applied.index(), applied.executed());
            }
        }
        return (int) executed.values().stream().filter(Boolean::booleanValue).count();
    }

    /**
     * True when a majority of members (more than half) store an entry with this command. A member
     * whose snapshot covers an index where the command was applied stores it too (ADR-0020): a
     * snapshot covers only applied entries, so its log no longer holds them.
     */
    static boolean storedOnMajority(RaftCluster cluster, String command) {
        var appliedAt = new TreeSet<Long>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(_, _, EntryApplied applied) && applied.command().equals(command)) {
                appliedAt.add(applied.index());
            }
        }
        long storing = cluster.members().stream().filter(member -> {
            RaftNode node = cluster.node(member);
            return node.log().stream().map(LogEntry::command).anyMatch(command::equals)
                    || (!appliedAt.isEmpty() && appliedAt.first() <= node.snapshotIndex());
        }).count();
        return storing * 2 > cluster.members().size();
    }
}
