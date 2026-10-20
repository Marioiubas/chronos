package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.NetworkConditions;
import chronos.network.SimulatedNetwork;
import chronos.network.Topology;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * A fixed-membership Raft cluster: one {@link RaftNode} per topology node, all members,
 * on one started {@link SimulatedNetwork}. It only wires the nodes and offers read-only
 * views for scenarios, tests, and the monitors; it never steers the protocol. Scenario
 * control (faults, inputs, running) goes through {@link #network()}.
 */
public final class RaftCluster {
    private final SimulatedNetwork network;
    private final TreeMap<NodeId, RaftNode> nodes;

    public RaftCluster(Topology topology, RaftConfig config, NetworkConditions conditions) {
        this(topology, config, conditions, new TreeMap<>());
    }

    /**
     * Starts members from given durable logs (members not in the map start empty), for
     * tests and experiments that begin from a recorded state. The logs are not checked
     * against each other: an impossible starting state shows up in {@link #violations()}.
     */
    public RaftCluster(Topology topology, RaftConfig config, NetworkConditions conditions,
            Map<NodeId, List<LogEntry>> initialLogs) {
        var logs = new TreeMap<NodeId, List<LogEntry>>(initialLogs);
        for (NodeId id : logs.keySet()) {
            if (!topology.contains(id)) {
                throw new IllegalArgumentException("Initial log for unknown node " + id);
            }
        }
        var created = new TreeMap<NodeId, RaftNode>();
        this.network = new SimulatedNetwork(topology, id -> {
            var node = new RaftNode(config, topology.nodes(), logs.getOrDefault(id, List.of()));
            created.put(id, node);
            return node;
        }, conditions);
        this.nodes = created;
        network.start();
    }

    public SimulatedNetwork network() {
        return network;
    }

    public RaftNode node(NodeId id) {
        RaftNode node = nodes.get(id);
        if (node == null) {
            throw new IllegalArgumentException("Unknown node " + id);
        }
        return node;
    }

    /** Members in node order. */
    public List<NodeId> members() {
        return List.copyOf(nodes.keySet());
    }

    /**
     * The live node that believes it leads in the highest term, if any. A deposed leader
     * cut off in a minority can still believe it leads, but only in an older term.
     */
    public Optional<NodeId> currentLeader() {
        return currentLeaderAmong(nodes.keySet());
    }

    /** Like {@link #currentLeader()}, but only among {@code candidates}, such as one side of a partition. */
    public Optional<NodeId> currentLeaderAmong(Collection<NodeId> candidates) {
        NodeId best = null;
        long bestTerm = -1;
        for (NodeId id : new TreeSet<>(candidates)) {
            RaftState state = node(id).state();
            if (!network.isCrashed(id) && state.role() == Role.LEADER && state.term() > bestTerm) {
                best = id;
                bestTerm = state.term();
            }
        }
        return Optional.ofNullable(best);
    }

    /** Every member's durable log, crashed members included. */
    public TreeMap<NodeId, List<LogEntry>> logs() {
        var logs = new TreeMap<NodeId, List<LogEntry>>();
        nodes.forEach((id, node) -> logs.put(id, node.log()));
        return logs;
    }

    /**
     * True when every member holds the same log and has applied all of it. Applying
     * everything implies committing everything, since applied ≤ commit ≤ log length.
     */
    public boolean converged() {
        List<LogEntry> first = nodes.firstEntry().getValue().log();
        for (RaftNode node : nodes.values()) {
            if (!node.log().equals(first) || node.appliedCommands().size() != first.size()) {
                return false;
            }
        }
        return true;
    }

    /** Trace-order violations followed by final-log violations; empty when all checks pass. */
    public List<String> violations() {
        var trace = network.trace();
        var all = new ArrayList<String>(RaftInvariants.violations(trace, nodes.size()));
        all.addAll(RaftInvariants.logViolations(logs(), trace));
        return List.copyOf(all);
    }
}
