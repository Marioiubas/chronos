package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.NetworkConditions;
import chronos.network.SimulatedNetwork;
import chronos.network.Topology;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Comparator;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * A fixed-membership Raft cluster: one {@link RaftNode} per member, on one started
 * {@link SimulatedNetwork}. Every topology node is a member, except the nodes given to
 * {@link #withClients} as clients (ADR-0016). It only wires the nodes and offers read-only
 * views for scenarios, tests, and the monitors; it never steers the protocol. Scenario
 * control (faults, inputs, running) goes through {@link #network()}.
 */
public final class RaftCluster {
    private final SimulatedNetwork network;
    private final TreeMap<NodeId, RaftNode> nodes;
    private final TreeMap<NodeId, RaftClient> clients;

    public RaftCluster(Topology topology, RaftConfig config, NetworkConditions conditions) {
        this(topology, config, conditions, new TreeMap<>());
    }

    /**
     * A cluster whose {@code clients} run on their own topology nodes (ADR-0016); every other
     * node is a member. Each client's servers must be exactly the members.
     */
    public static RaftCluster withClients(Topology topology, RaftConfig config, NetworkConditions conditions,
            Map<NodeId, RaftClient> clients) {
        return new RaftCluster(topology, config, conditions, Map.of(), clients);
    }

    /**
     * Starts members from given durable logs (members not in the map start empty), for
     * tests and experiments that begin from a recorded state. The logs are not checked
     * against each other: an impossible starting state shows up in {@link #violations()}.
     */
    public RaftCluster(Topology topology, RaftConfig config, NetworkConditions conditions,
            Map<NodeId, List<LogEntry>> initialLogs) {
        this(topology, config, conditions, initialLogs, Map.of());
    }

    private RaftCluster(Topology topology, RaftConfig config, NetworkConditions conditions,
            Map<NodeId, List<LogEntry>> initialLogs, Map<NodeId, RaftClient> clients) {
        var logs = new TreeMap<NodeId, List<LogEntry>>(initialLogs);
        this.clients = new TreeMap<>(clients);
        var members = new TreeSet<>(topology.nodes());
        members.removeAll(this.clients.keySet());
        for (NodeId id : this.clients.keySet()) {
            if (!topology.contains(id)) {
                throw new IllegalArgumentException("Client on unknown node " + id);
            }
            if (!this.clients.get(id).servers().equals(List.copyOf(members))) {
                throw new IllegalArgumentException("Client " + id + " must know exactly the members " + members);
            }
        }
        for (NodeId id : logs.keySet()) {
            if (!members.contains(id)) {
                throw new IllegalArgumentException("Initial log for unknown node " + id);
            }
        }
        var created = new TreeMap<NodeId, RaftNode>();
        this.network = new SimulatedNetwork(topology, id -> {
            if (this.clients.containsKey(id)) {
                return this.clients.get(id);
            }
            var node = new RaftNode(config, members, logs.getOrDefault(id, List.of()));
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

    /** The clients by node, in node order; empty for a cluster without clients. */
    public TreeMap<NodeId, RaftClient> clients() {
        return new TreeMap<>(clients);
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

    /** Every member's durable log, crashed members included: the entries after its snapshot index. */
    public TreeMap<NodeId, List<LogEntry>> logs() {
        var logs = new TreeMap<NodeId, List<LogEntry>>();
        nodes.forEach((id, node) -> logs.put(id, node.log()));
        return logs;
    }

    /** Every member's snapshot index (ADR-0020), 0 without a snapshot: where its log starts. */
    public TreeMap<NodeId, Long> snapshotIndexes() {
        var indexes = new TreeMap<NodeId, Long>();
        nodes.forEach((id, node) -> indexes.put(id, node.snapshotIndex()));
        return indexes;
    }

    /**
     * True when every member has the same last index and term, has applied through it, and holds
     * the same entry wherever two members both keep one (ADR-0020); without snapshots, every
     * member holds the same log and has applied all of it. Applying everything implies
     * committing everything, since applied ≤ commit ≤ last index. The applied index counts
     * ignored duplicates (ADR-0016), so it is compared, not the state machine's size.
     */
    public boolean converged() {
        // The member keeping the most entries keeps every index any other member keeps.
        RaftNode longest = nodes.values().stream().min(Comparator.comparingLong(RaftNode::snapshotIndex)).orElseThrow();
        for (RaftNode node : nodes.values()) {
            if (!node.last().equals(longest.last()) || node.appliedIndex() != node.lastIndex()) {
                return false;
            }
            int skipped = Math.toIntExact(node.snapshotIndex() - longest.snapshotIndex());
            if (!node.log().equals(longest.log().subList(skipped, longest.log().size()))) {
                return false;
            }
        }
        return true;
    }

    /** Trace-order violations followed by final-log violations; empty when all checks pass. */
    public List<String> violations() {
        var trace = network.trace();
        var all = new ArrayList<String>(RaftInvariants.violations(trace, nodes.size()));
        all.addAll(RaftInvariants.logViolations(logs(), snapshotIndexes(), trace));
        return List.copyOf(all);
    }
}
