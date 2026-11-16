package chronos.visualization;

import chronos.consensus.ClientPolicy;
import chronos.consensus.ClusterSetup;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.consensus.SessionPolicy;
import chronos.core.NodeId;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.TreeMap;

/**
 * The cluster a lab session runs: {@code nodes} Raft members on a full mesh whose links
 * all have {@code latency} ticks, with the given Raft timing and network conditions.
 *
 * <p>Since ADR-0022 it may also have {@code clients}: client nodes after the servers, each
 * exactly once, with no operations of its own, the maximum election timeout as its retry
 * timeout, {@code window} operations outstanding at most, and reads in mode {@code reads}; in
 * {@link ReadMode#FOLLOWER} mode, and since ADR-0035 in {@link ReadMode#SERIALIZABLE} mode, client {@code i} (from
 * 1) reads at server {@code i}, wrapping around. Without clients the read mode is {@link ReadMode#READ_INDEX} and the
 * window 1.
 *
 * <p>Since ADR-0023, with a session timeout in its configuration, the clients register, keep alive
 * every half timeout (rounded down; none for a timeout of 1), and stop once their session expires,
 * so cutting a client off for longer than the timeout shows it.
 *
 * <p>Since ADR-0026 it may have {@code spares}: servers after the {@code nodes} members and before
 * the clients, outside the initial membership with an empty log, which a membership change can add.
 *
 * <p>Since ADR-0028 its clients may keep FIFO order ({@code fifo}): each write names the one before
 * it while that has no success, and a leader holds it back until it has that one. It needs clients.
 *
 * <p>Since ADR-0030 its configuration may bound the open registered sessions ({@code maxSessions}):
 * a registration that would open one too many first evicts the least recently used. Only lab clients
 * register, and only with a session timeout, so a bound needs both; lab clients keep ADR-0023's
 * registration rule (a new number per attempt) and do not retry their keep-alives.
 *
 * <p>Since ADR-0035 its servers may sit in {@code regions}, one letter per server (the members, then the spares),
 * with {@code latency} ticks within a region and {@code far} between two; client {@code i} (from 1) sits with
 * member ((i - 1) mod nodes) + 1, the server it reads at in follower and serializable modes. Without regions
 * {@code regions} is empty and {@code far} equals the latency.
 *
 * <p>Since ADR-0036 its clients may track what they have seen ({@code seen}): each sends, with every request, the
 * highest log index an answer has given it, and servers answer its reads only from a state at least that far. It
 * needs clients.
 */
public record LabSetup(int nodes, long latency, RaftConfig config, NetworkConditions conditions, int clients,
        ReadMode reads, int window, int spares, boolean fifo, String regions, long far, boolean seen) {
    /** Five nodes, latency 2, timeouts 20-40, heartbeat 8, fixed latency: the Raft demos' setup. */
    public static final LabSetup DEFAULT = new LabSetup(5, 2, new RaftConfig(20, 40, 8), NetworkConditions.FIXED);

    public LabSetup {
        if (nodes < 1 || latency < 1) {
            throw new IllegalArgumentException("A lab needs at least one node and latency >= 1");
        }
        Objects.requireNonNull(config, "config");
        Objects.requireNonNull(conditions, "conditions");
        Objects.requireNonNull(reads, "reads");
        if (clients < 0 || window < 1) {
            throw new IllegalArgumentException("A lab has no clients or more, each with a window of at least 1");
        }
        if (clients == 0 && (reads != ReadMode.READ_INDEX || window != 1)) {
            throw new IllegalArgumentException("A read mode or a window needs clients");
        }
        if (spares < 0) {
            throw new IllegalArgumentException("A lab has no spares or more, not " + spares);
        }
        if (fifo && clients == 0) {
            throw new IllegalArgumentException("FIFO order needs clients (ADR-0028)");
        }
        if (seen && clients == 0) {
            throw new IllegalArgumentException("Tracking what clients have seen needs clients (ADR-0036)");
        }
        if (config.maxSessions() > 0 && (clients == 0 || config.sessionTimeout() == 0)) {
            throw new IllegalArgumentException("maxsessions=" + config.maxSessions() + " needs clients and expiry=T in"
                    + " the lab: only lab clients register, and only with a session timeout (ADR-0023, ADR-0030)");
        }
        Mesh placed = new Mesh(latency, regions, far); // validates the letters and the latencies (ADR-0035)
        if (placed.isPlaced() && regions.length() != nodes + spares) {
            throw new IllegalArgumentException("regions=" + regions + " places " + regions.length() + " servers, not "
                    + (nodes + spares) + (spares > 0 ? " (the members, then the spares)" : ""));
        }
    }

    /** A lab whose clients do not track what they have seen, as before ADR-0036. */
    public LabSetup(int nodes, long latency, RaftConfig config, NetworkConditions conditions, int clients, ReadMode reads,
            int window, int spares, boolean fifo, String regions, long far) {
        this(nodes, latency, config, conditions, clients, reads, window, spares, fifo, regions, far, false);
    }

    /** A lab without regions, as before ADR-0035. */
    public LabSetup(int nodes, long latency, RaftConfig config, NetworkConditions conditions, int clients, ReadMode reads,
            int window, int spares, boolean fifo) {
        this(nodes, latency, config, conditions, clients, reads, window, spares, fifo, "", latency);
    }

    /** A lab whose clients keep no FIFO order, as before ADR-0028. */
    public LabSetup(int nodes, long latency, RaftConfig config, NetworkConditions conditions, int clients, ReadMode reads,
            int window, int spares) {
        this(nodes, latency, config, conditions, clients, reads, window, spares, false);
    }

    /** A lab without spares, as before ADR-0026. */
    public LabSetup(int nodes, long latency, RaftConfig config, NetworkConditions conditions, int clients, ReadMode reads,
            int window) {
        this(nodes, latency, config, conditions, clients, reads, window, 0);
    }

    /** A lab without clients, as before ADR-0022. */
    public LabSetup(int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        this(nodes, latency, config, conditions, 0, ReadMode.READ_INDEX, 1);
    }

    /** The links between its nodes: one latency, or regions (ADR-0035). */
    public Mesh mesh() {
        return new Mesh(latency, regions, far);
    }

    /**
     * The servers and then the clients, all linked with {@code latency}; with regions, the servers in theirs and each
     * client with the member it reads at in follower and serializable modes (ADR-0035).
     */
    public Topology topology() {
        return mesh().topology(nodes + spares + clients, nodes);
    }

    /** Every server: the members, n1 to n{@code nodes}, and then the spares. */
    public List<NodeId> servers() {
        return numbered(1, nodes + spares);
    }

    /** The spares, after the members (ADR-0026). */
    public List<NodeId> spareNodes() {
        return numbered(nodes + 1, nodes + spares);
    }

    /** The client nodes, after the servers. */
    public List<NodeId> clientNodes() {
        return numbered(nodes + spares + 1, nodes + spares + clients);
    }

    /**
     * The cluster this setup builds, as data (ADR-0039): its topology, configuration, and conditions, client {@code i}
     * with no operations and {@link #policy(int) policy(i)}, and the spares. {@link LabSession} builds its cluster from
     * it, so a run file of a lab run rebuilds the same cluster.
     */
    public ClusterSetup clusterSetup() {
        var lab = new TreeMap<NodeId, ClusterSetup.Client>();
        for (int i = 1; i <= clients; i++) {
            lab.put(clientNodes().get(i - 1), new ClusterSetup.Client(List.of(), policy(i)));
        }
        Topology links = topology();
        return new ClusterSetup(links.nodes(), links.links(), config, conditions, lab, spareNodes());
    }

    /** The policy of lab client {@code i}, from 1. */
    public ClientPolicy policy(int i) {
        if (i < 1 || i > clients) {
            throw new IllegalArgumentException("No lab client " + i + " among " + clients);
        }
        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, config.electionTimeoutMax()).withWindow(window)
                .withFifo(fifo).withSeen(seen);
        if (config.sessionTimeout() > 0) {
            policy = policy.withSession(new SessionPolicy(config.sessionTimeout() / 2, SessionPolicy.AfterExpiry.STOP));
        }
        return reads.readsAtHome() ? policy.readingAt(new NodeId((i - 1) % nodes + 1), reads) : policy.withReads(reads);
    }

    /** The same setup with other network conditions. */
    public LabSetup with(NetworkConditions newConditions) {
        return new LabSetup(nodes, latency, config, newConditions, clients, reads, window, spares, fifo, regions, far, seen);
    }

    /** The same setup with PreVote switched on or off (ADR-0012). */
    public LabSetup withPreVote(boolean enabled) {
        return new LabSetup(nodes, latency, config.withPreVote(enabled), conditions, clients, reads, window, spares,
                fifo, regions, far, seen);
    }

    /** The same setup with CheckQuorum switched on or off (ADR-0013). */
    public LabSetup withCheckQuorum(boolean enabled) {
        return new LabSetup(nodes, latency, config.withCheckQuorum(enabled), conditions, clients, reads, window, spares,
                fifo, regions, far, seen);
    }

    /** The same setup with the vote lease switched on or off (ADR-0021). */
    public LabSetup withVoteLease(boolean enabled) {
        return new LabSetup(nodes, latency, config.withVoteLease(enabled), conditions, clients, reads, window, spares,
                fifo, regions, far, seen);
    }

    /** The same setup with another snapshot threshold (ADR-0020); 0 never compacts. */
    public LabSetup withSnapshotThreshold(int entries) {
        return new LabSetup(nodes, latency, config.withSnapshotThreshold(entries), conditions, clients, reads, window, spares,
                fifo, regions, far, seen);
    }

    /** The same setup with another session timeout (ADR-0023); 0 never expires a session, and clients do not register. */
    public LabSetup withSessionTimeout(long ticks) {
        return new LabSetup(nodes, latency, config.withSessionTimeout(ticks), conditions, clients, reads, window, spares,
                fifo, regions, far, seen);
    }

    /**
     * The same setup with at most {@code sessions} registered sessions open at once (ADR-0030); 0 sets no bound. A bound
     * needs clients and a session timeout, since lab clients register only with one.
     */
    public LabSetup withMaxSessions(int sessions) {
        return new LabSetup(nodes, latency, config.withMaxSessions(sessions), conditions, clients, reads, window, spares,
                fifo, regions, far, seen);
    }

    /** The same setup with another lease bound in parts per thousand (ADR-0024); 0 means no lease. */
    public LabSetup withLeaseBound(int bound) {
        return new LabSetup(nodes, latency, config.withLeaseBound(bound), conditions, clients, reads, window, spares,
                fifo, regions, far, seen);
    }

    /** The same setup with read batching switched on or off (ADR-0027). */
    public LabSetup withBatchReads(boolean enabled) {
        return new LabSetup(nodes, latency, config.withBatchReads(enabled), conditions, clients, reads, window, spares,
                fifo, regions, far, seen);
    }

    /** The same setup with snapshots sent in chunks of at most {@code records} records (ADR-0034); 0 sends them whole. */
    public LabSetup withSnapshotChunk(int records) {
        return new LabSetup(nodes, latency, config.withSnapshotChunk(records), conditions, clients, reads, window, spares,
                fifo, regions, far, seen);
    }

    /** The same setup with AppendEntries anchored at the snapshot for a follower one reply behind (ADR-0034). */
    public LabSetup withSnapshotAnchor(boolean enabled) {
        return new LabSetup(nodes, latency, config.withSnapshotAnchor(enabled), conditions, clients, reads, window, spares,
                fifo, regions, far, seen);
    }

    /**
     * The same setup with a disk on every server that syncs {@code ticks} after its first unsynced write, servers that
     * answer before they persist when {@code later}, and crashes that tear the unsynced writes when {@code torn}
     * (ADR-0038); 0 ticks for no disk, and then neither of the others.
     */
    public LabSetup withDisk(int ticks, boolean later, boolean torn) {
        return new LabSetup(nodes, latency, config.withPersistLater(false).withTornWrites(false).withDiskDelay(ticks)
                .withPersistLater(later).withTornWrites(torn), conditions, clients, reads, window, spares, fifo, regions,
                far, seen);
    }

    /** The same setup with {@code count} clients, their read mode, and their window (ADR-0022); FIFO order kept. */
    public LabSetup withClients(int count, ReadMode mode, int operations) {
        return new LabSetup(nodes, latency, config, conditions, count, mode, operations, spares, fifo, regions, far, seen);
    }

    /**
     * The same setup on another cluster: its nodes, latency, and timing; the clients, read mode, window, and
     * FIFO order kept; no regions.
     */
    public LabSetup on(int servers, long linkLatency, RaftConfig timing, NetworkConditions newConditions) {
        return on(servers, Mesh.uniform(linkLatency), timing, newConditions);
    }

    /**
     * The same setup on another cluster: its nodes, links (ADR-0035), and timing; the clients, read mode, window, and
     * FIFO order kept.
     */
    public LabSetup on(int servers, Mesh links, RaftConfig timing, NetworkConditions newConditions) {
        return new LabSetup(servers, links.latency(), timing, newConditions, clients, reads, window, spares, fifo,
                links.regions(), links.far(), seen);
    }

    /** The same setup with its servers in {@code letters} and {@code ticks} between two regions (ADR-0035). */
    public LabSetup withRegions(String letters, long ticks) {
        return new LabSetup(nodes, latency, config, conditions, clients, reads, window, spares, fifo, letters, ticks,
                seen);
    }

    /** The same setup with {@code count} spare servers (ADR-0026). */
    public LabSetup withSpares(int count) {
        return new LabSetup(nodes, latency, config, conditions, clients, reads, window, count, fifo, regions, far, seen);
    }

    /** The same setup with its clients keeping FIFO order, or not (ADR-0028); FIFO order needs clients. */
    public LabSetup withFifo(boolean ordered) {
        return new LabSetup(nodes, latency, config, conditions, clients, reads, window, spares, ordered, regions, far,
                seen);
    }

    /** The same setup with its clients tracking what they have seen, or not (ADR-0036); tracking needs clients. */
    public LabSetup withSeen(boolean tracking) {
        return new LabSetup(nodes, latency, config, conditions, clients, reads, window, spares, fifo, regions, far,
                tracking);
    }

    private static List<NodeId> numbered(int from, int to) {
        var ids = new ArrayList<NodeId>();
        for (int number = from; number <= to; number++) {
            ids.add(new NodeId(number));
        }
        return List.copyOf(ids);
    }
}
