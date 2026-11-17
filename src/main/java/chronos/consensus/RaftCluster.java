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
import java.util.Objects;
import java.util.Optional;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * A Raft cluster: one {@link RaftNode} per server, on one started {@link SimulatedNetwork}. Every
 * topology node is a server, except the nodes given to {@link #withClients} as clients
 * (ADR-0016). Every server starts in the initial membership, except the spares given to
 * {@link #withSpares}, which start with none and may be added later (ADR-0021). It only wires the
 * nodes and offers read-only views for scenarios, tests, and the monitors; it never steers the
 * protocol. Scenario control (faults, inputs, running) goes through {@link #network()}. With drift
 * in the conditions, every server's clock draws its rate before the start; clients keep exact
 * clocks (ADR-0029).
 */
public final class RaftCluster {
    private final SimulatedNetwork network;
    private final TreeMap<NodeId, RaftNode> nodes;
    private final TreeMap<NodeId, RaftClient> clients;
    private final Membership bootstrap;
    private final RaftConfig config;
    /** ADR-0039: how this cluster was built, or null for one started from given logs. */
    private final ClusterSetup setup;

    public RaftCluster(Topology topology, RaftConfig config, NetworkConditions conditions) {
        this(topology, config, conditions, new TreeMap<>());
    }

    /**
     * A cluster whose {@code clients} run on their own topology nodes (ADR-0016); every other
     * node is a member. Each client's servers must be exactly the members.
     */
    public static RaftCluster withClients(Topology topology, RaftConfig config, NetworkConditions conditions,
            Map<NodeId, RaftClient> clients) {
        return withSpares(topology, config, conditions, clients, List.of());
    }

    /**
     * Like {@link #withClients}, with {@code spares}: servers outside the initial membership,
     * with an empty membership and log (ADR-0021). At least one server must be a member. Each
     * client's servers must be every server, spares included.
     */
    public static RaftCluster withSpares(Topology topology, RaftConfig config, NetworkConditions conditions,
            Map<NodeId, RaftClient> clients, Collection<NodeId> spares) {
        return new RaftCluster(topology, config, conditions, Map.of(), clients, spares);
    }

    /**
     * The cluster {@code setup} describes, built as it was (ADR-0039): its clients with their operations and policies,
     * its spares, every other node a server.
     */
    public static RaftCluster of(ClusterSetup setup) {
        List<NodeId> servers = setup.servers();
        var clients = new TreeMap<NodeId, RaftClient>();
        setup.clients().forEach((node, client) ->
                clients.put(node, new RaftClient(servers, client.operations(), client.policy())));
        return withSpares(setup.topology(), setup.config(), setup.conditions(), clients, setup.spares());
    }

    /**
     * Starts members from given durable logs (members not in the map start empty), for
     * tests and experiments that begin from a recorded state. The logs are not checked
     * against each other: an impossible starting state shows up in {@link #violations()}.
     */
    public RaftCluster(Topology topology, RaftConfig config, NetworkConditions conditions,
            Map<NodeId, List<LogEntry>> initialLogs) {
        this(topology, config, conditions, initialLogs, Map.of(), List.of());
    }

    private RaftCluster(Topology topology, RaftConfig config, NetworkConditions conditions,
            Map<NodeId, List<LogEntry>> initialLogs, Map<NodeId, RaftClient> clients, Collection<NodeId> spares) {
        var logs = new TreeMap<NodeId, List<LogEntry>>(initialLogs);
        this.clients = new TreeMap<>(clients);
        this.config = Objects.requireNonNull(config, "config");
        var servers = new TreeSet<>(topology.nodes());
        servers.removeAll(this.clients.keySet());
        // ClusterSetup, built below, refuses a client on an unknown node and a spare that is not a server too, with the
        // same messages: it is a value also read from run files, so it checks itself (ADR-0039). These checks come
        // first so that a wrong cluster is refused before any node is built (ADR-0040).
        for (NodeId id : this.clients.keySet()) {
            if (!topology.contains(id)) {
                throw new IllegalArgumentException("Client on unknown node " + id);
            }
            if (!this.clients.get(id).servers().equals(List.copyOf(servers))) {
                throw new IllegalArgumentException("Client " + id + " must know exactly the servers " + servers);
            }
        }
        var initial = new TreeSet<>(servers);
        for (NodeId id : spares) {
            if (!initial.remove(id)) {
                throw new IllegalArgumentException("Spare " + id + " is not a server");
            }
        }
        if (initial.isEmpty()) {
            throw new IllegalArgumentException("At least one server must be an initial member");
        }
        this.bootstrap = Membership.of(initial);
        for (NodeId id : logs.keySet()) {
            if (!servers.contains(id)) {
                throw new IllegalArgumentException("Initial log for unknown node " + id);
            }
        }
        var created = new TreeMap<NodeId, RaftNode>();
        this.network = new SimulatedNetwork(topology, id -> {
            if (this.clients.containsKey(id)) {
                return this.clients.get(id);
            }
            var node = new RaftNode(config, servers, bootstrap.contains(id) ? bootstrap : Membership.EMPTY,
                    logs.getOrDefault(id, List.of()));
            created.put(id, node);
            return node;
        }, conditions);
        this.nodes = created;
        // ADR-0039: the clients' operations before the start, so that the same cluster can be built again.
        var clientSetups = new TreeMap<NodeId, ClusterSetup.Client>();
        this.clients.forEach((id, client) -> clientSetups.put(id, new ClusterSetup.Client(client.operations(),
                client.policy())));
        this.setup = logs.isEmpty() ? new ClusterSetup(topology.nodes(), topology.links(), config, conditions,
                clientSetups, List.copyOf(spares)) : null;
        // ADR-0029: every server's clock drifts with the conditions; a client's stays exact, because the monitor
        // dates a read's start by its client's own reading (QueryAnswered.invokedAt).
        network.driftClocks(servers);
        network.start();
    }

    public SimulatedNetwork network() {
        return network;
    }

    /**
     * How this cluster was built (ADR-0039), from which {@link #of} builds it again; with the network's
     * {@link SimulatedNetwork#controls()} it is everything a run file needs to replay the run. Fails for a cluster
     * started from given logs.
     */
    public ClusterSetup setup() {
        if (setup == null) {
            throw new IllegalStateException("A cluster started from given logs has no setup to build it again");
        }
        return setup;
    }

    public RaftNode node(NodeId id) {
        RaftNode node = nodes.get(id);
        if (node == null) {
            throw new IllegalArgumentException("Unknown node " + id);
        }
        return node;
    }

    /** Every server in node order, spares and removed servers included. */
    public List<NodeId> members() {
        return List.copyOf(nodes.keySet());
    }

    /** The initial membership: every server but the spares (ADR-0021). */
    public Membership bootstrap() {
        return bootstrap;
    }

    /** The configuration every server was built with (ADR-0025). */
    public RaftConfig config() {
        return config;
    }

    /**
     * The membership of the configuration entry at the highest index applied so far, anywhere;
     * the initial membership before any (ADR-0021).
     */
    public Membership committedMembership() {
        return RaftInvariants.committedMembership(network.trace(), bootstrap);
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

    /**
     * Every member's durable log, crashed members included: the entries after its snapshot index. Since ADR-0038 a
     * crashed member's is the one its disk holds, without its unsynced writes; the same as its log without a disk.
     */
    public TreeMap<NodeId, List<LogEntry>> logs() {
        var logs = new TreeMap<NodeId, List<LogEntry>>();
        nodes.forEach((id, node) -> logs.put(id, network.isCrashed(id) ? node.storedLog() : node.log()));
        return logs;
    }

    /**
     * Every member's snapshot index (ADR-0020), 0 without a snapshot: where its log starts; a crashed member's as its
     * disk holds it, like {@link #logs()} (ADR-0038).
     */
    public TreeMap<NodeId, Long> snapshotIndexes() {
        var indexes = new TreeMap<NodeId, Long>();
        nodes.forEach((id, node) -> indexes.put(id, network.isCrashed(id) ? node.storedSnapshotIndex()
                : node.snapshotIndex()));
        return indexes;
    }

    /**
     * True when every member of the {@link #committedMembership()} has the same last index and
     * term, has applied through it, and holds the same entry wherever two members both keep one
     * (ADR-0020, ADR-0021); without snapshots, every member holds the same log and has applied
     * all of it. Spares and removed servers do not count. Applying everything implies committing
     * everything, since applied ≤ commit ≤ last index. The applied index counts ignored
     * duplicates (ADR-0016), so it is compared, not the state machine's size.
     */
    public boolean converged() {
        List<RaftNode> counted = committedMembership().members().stream().map(nodes::get).toList();
        // The member keeping the most entries keeps every index any other member keeps.
        RaftNode longest = counted.stream().min(Comparator.comparingLong(RaftNode::snapshotIndex)).orElseThrow();
        for (RaftNode node : counted) {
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

    /**
     * Trace-order violations followed by final-log violations, then, since ADR-0034, final-state violations: servers
     * that applied through the same index must hold the same state machine ({@link RaftNode#appliedState()}). Empty
     * when all checks pass.
     */
    public List<String> violations() {
        var trace = network.trace();
        var bootstraps = new TreeMap<NodeId, Membership>();
        nodes.keySet().forEach(id -> bootstraps.put(id, bootstrap.contains(id) ? bootstrap : Membership.EMPTY));
        var all = new ArrayList<String>(RaftInvariants.violations(trace, bootstraps));
        all.addAll(RaftInvariants.logViolations(logs(), snapshotIndexes(), bootstrap, trace));
        var applied = new TreeMap<NodeId, Long>();
        var states = new TreeMap<NodeId, RaftNode.AppliedState>();
        nodes.forEach((id, node) -> {
            applied.put(id, node.appliedIndex());
            states.put(id, node.appliedState());
        });
        all.addAll(RaftInvariants.stateViolations(applied, states)); // ADR-0034
        return List.copyOf(all);
    }
}
