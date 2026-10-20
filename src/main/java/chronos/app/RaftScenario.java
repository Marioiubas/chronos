package chronos.app;

import chronos.consensus.RaftConfig;
import chronos.consensus.RaftInvariants;
import chronos.consensus.RaftNode;
import chronos.consensus.Role;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.SimulatedNetwork;
import chronos.network.Topology;
import chronos.network.TraceFormat;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.TreeMap;
import java.util.stream.Collectors;

/**
 * v0.3 demonstration: five Raft nodes on a full mesh elect a leader; at {@link #CRASH_AT}
 * the current leader crashes and the rest elect a new one before {@link #HORIZON}.
 */
public final class RaftScenario {
    public static final String NAME = "raft-election";
    public static final RaftConfig CONFIG = new RaftConfig(20, 40, 8);
    public static final SimTime CRASH_AT = new SimTime(80);
    public static final SimTime HORIZON = new SimTime(160);
    private static final long EVENT_BUDGET = 100_000;

    private RaftScenario() {}

    public static Topology topology() {
        return Topology.fullMesh(5, 2);
    }

    /** A finished run: the network, its scheduler event count, and the crashed leader if any. */
    record Run(SimulatedNetwork network, long events, Optional<NodeId> crashedLeader) {}

    /** Runs to {@link #CRASH_AT}, crashes whichever node then leads, and continues to {@link #HORIZON}. */
    static Run run(NetworkConditions conditions) {
        var topology = topology();
        var nodes = new TreeMap<NodeId, RaftNode>();
        var network = new SimulatedNetwork(topology, id -> {
            var node = new RaftNode(CONFIG, topology.nodes());
            nodes.put(id, node);
            return node;
        }, conditions);
        network.start();
        long events = network.runUntil(CRASH_AT, EVENT_BUDGET);
        Optional<NodeId> leader = currentLeader(nodes);
        leader.ifPresent(id -> network.scheduleCrash(CRASH_AT, id));
        events += network.runUntil(HORIZON, EVENT_BUDGET);
        return new Run(network, events, leader);
    }

    /** Schema header, every trace line, the footer, and a Raft summary with the invariant result. */
    public static List<String> render(NetworkConditions conditions) {
        Run run = run(conditions);
        var network = run.network();
        var lines = new ArrayList<String>();
        lines.add(TraceFormat.header(NAME, network.topology(), network.conditions()));
        network.trace().forEach(event -> lines.add(TraceFormat.line(event)));
        lines.add(TraceFormat.footer(network, "horizon", run.events()));
        List<String> violations = RaftInvariants.violations(network.trace(), network.topology().nodes().size());
        violations.forEach(violation -> lines.add("# violation " + violation));
        lines.add("# raft crash=" + run.crashedLeader().map(id -> id + "@" + CRASH_AT.ticks()).orElse("none")
                + " leaders=" + describe(RaftInvariants.leaders(network.trace()))
                + " invariants=" + (violations.isEmpty() ? "ok" : violations.size() + "-violations"));
        return List.copyOf(lines);
    }

    /** The leader with the highest term among nodes that currently believe they lead. */
    private static Optional<NodeId> currentLeader(TreeMap<NodeId, RaftNode> nodes) {
        NodeId best = null;
        long bestTerm = -1;
        for (Map.Entry<NodeId, RaftNode> entry : nodes.entrySet()) {
            var state = entry.getValue().state();
            if (state.role() == Role.LEADER && state.term() > bestTerm) {
                best = entry.getKey();
                bestTerm = state.term();
            }
        }
        return Optional.ofNullable(best);
    }

    private static String describe(TreeMap<Long, NodeId> leaders) {
        if (leaders.isEmpty()) {
            return "none";
        }
        return leaders.entrySet().stream()
                .map(entry -> "term" + entry.getKey() + ":" + entry.getValue())
                .collect(Collectors.joining(","));
    }
}
