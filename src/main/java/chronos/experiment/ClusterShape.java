package chronos.experiment;

import chronos.consensus.RaftConfig;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.OptionalInt;
import java.util.OptionalLong;

/**
 * The cluster a run uses (ADR-0015): how many Raft members, on a full mesh, and their
 * timing, optionally the latency of every link (ADR-0017), optionally a snapshot threshold
 * (ADR-0020), optionally a session timeout (ADR-0023), optionally a bound on open sessions
 * (ADR-0030), and optionally every link's bandwidth and a snapshot chunk (ADR-0034). A plan's
 * {@code cluster} lines name shapes; a scenario has its own for plans without them. Without a latency,
 * a scenario keeps its own, and likewise its threshold, its timeout, its bound, its bandwidth, and its
 * chunk. Since ADR-0035 a shape with a latency may place its servers in {@code regions}, one letter per
 * server, with {@code far} ticks between two regions: then the latency is that within a region. Since ADR-0038 a
 * shape may give every server a disk that takes {@code disk} ticks to sync, and with it servers that answer before
 * they persist ({@code persist=later}) and crashes that tear the unsynced writes ({@code torn=on}).
 */
public record ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat, OptionalLong latency,
        OptionalInt snapshot, OptionalLong expiry, OptionalInt maxSessions, OptionalInt bandwidth, OptionalInt chunk,
        Optional<String> regions, OptionalLong far, OptionalInt disk, boolean persistLater, boolean torn) {
    /** The identity columns a plan with {@code cluster} lines adds after {@code scenario}. */
    public static final List<String> COLUMNS = List.of("nodes", "timeout_min", "timeout_max", "heartbeat");
    /** The identity column after {@link #COLUMNS} when the plan's clusters name a latency. */
    public static final String LATENCY_COLUMN = "latency";
    /** The identity column after the latency's when the plan's clusters name a bandwidth (ADR-0034). */
    public static final String BANDWIDTH_COLUMN = "bandwidth";
    /** The identity column after the others when the plan's clusters name a snapshot threshold. */
    public static final String SNAPSHOT_COLUMN = "snapshot";
    /** The identity column after the threshold's when the plan's clusters name a snapshot chunk (ADR-0034). */
    public static final String CHUNK_COLUMN = "chunk";
    /** The identity column after the others when the plan's clusters name a session timeout (ADR-0023). */
    public static final String EXPIRY_COLUMN = "expiry";
    /** The identity column after the others when the plan's clusters name a bound on open sessions (ADR-0030). */
    public static final String MAX_SESSIONS_COLUMN = "max_sessions";
    /** The identity columns right after the latency's when the plan's clusters place servers in regions (ADR-0035). */
    public static final List<String> REGION_COLUMNS = List.of("regions", "far");
    /** The identity columns last when the plan's clusters name a disk (ADR-0038): its delay, the rule, torn writes. */
    public static final List<String> DISK_COLUMNS = List.of("disk", "persist", "torn");

    public ClusterShape {
        Objects.requireNonNull(latency, "latency");
        Objects.requireNonNull(snapshot, "snapshot");
        Objects.requireNonNull(expiry, "expiry");
        Objects.requireNonNull(maxSessions, "maxSessions");
        Objects.requireNonNull(bandwidth, "bandwidth");
        Objects.requireNonNull(chunk, "chunk");
        Objects.requireNonNull(regions, "regions");
        Objects.requireNonNull(far, "far");
        Objects.requireNonNull(disk, "disk");
        if (nodes < 1) {
            throw new IllegalArgumentException("A cluster needs at least one node");
        }
        if (latency.isPresent() && latency.getAsLong() < 1) {
            throw new IllegalArgumentException("A cluster's latency is at least 1 tick");
        }
        if (regions.isPresent() != far.isPresent()) {
            throw new IllegalArgumentException(TOGETHER);
        }
        if (regions.isPresent()) {
            if (latency.isEmpty()) {
                throw new IllegalArgumentException("A cluster with regions names its latency within a region too");
            }
            if (regions.get().length() != nodes) {
                throw new IllegalArgumentException("regions=" + regions.get() + " places " + regions.get().length()
                        + " servers, not " + nodes);
            }
            // Validate the letters and the latencies through the type that will use them (ADR-0035).
            Mesh.placed(latency.getAsLong(), regions.get(), far.getAsLong());
        }
        // Validate the timing, the threshold, the timeout, the bound, and the chunk through the type that will use
        // them, and the bandwidth through the network's conditions (ADR-0034).
        new RaftConfig(timeoutMin, timeoutMax, heartbeat, false, false, snapshot.orElse(0), false, expiry.orElse(0))
                .withMaxSessions(maxSessions.orElse(0)).withSnapshotChunk(chunk.orElse(0))
                .withDiskDelay(disk.orElse(0)).withPersistLater(persistLater).withTornWrites(torn);
        if (disk.isPresent() && disk.getAsInt() == 0) {
            throw new IllegalArgumentException("A cluster's disk takes at least 1 tick to sync; leave disk= out for none");
        }
        NetworkConditions.FIXED.withBandwidth(bandwidth.orElse(0));
    }

    /** A shape without a disk, as before ADR-0038. */
    public ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat, OptionalLong latency,
            OptionalInt snapshot, OptionalLong expiry, OptionalInt maxSessions, OptionalInt bandwidth, OptionalInt chunk,
            Optional<String> regions, OptionalLong far) {
        this(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, expiry, maxSessions, bandwidth, chunk, regions,
                far, OptionalInt.empty(), false, false);
    }

    /** A shape without regions, as before ADR-0035. */
    public ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat, OptionalLong latency,
            OptionalInt snapshot, OptionalLong expiry, OptionalInt maxSessions, OptionalInt bandwidth, OptionalInt chunk) {
        this(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, expiry, maxSessions, bandwidth, chunk,
                Optional.empty(), OptionalLong.empty());
    }

    /** A shape without a bandwidth or a snapshot chunk, as before ADR-0034. */
    public ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat, OptionalLong latency,
            OptionalInt snapshot, OptionalLong expiry, OptionalInt maxSessions) {
        this(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, expiry, maxSessions, OptionalInt.empty(),
                OptionalInt.empty());
    }

    /** A shape without a bound on open sessions. */
    public ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat, OptionalLong latency,
            OptionalInt snapshot, OptionalLong expiry) {
        this(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, expiry, OptionalInt.empty());
    }

    /** A shape without a session timeout. */
    public ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat, OptionalLong latency,
            OptionalInt snapshot) {
        this(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, OptionalLong.empty());
    }

    /** A shape without a latency, a threshold, or a timeout: each scenario keeps its own. */
    public ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat) {
        this(nodes, timeoutMin, timeoutMax, heartbeat, OptionalLong.empty(), OptionalInt.empty());
    }

    /** {@code nodes} members with the timing of {@code config}. */
    public static ClusterShape of(int nodes, RaftConfig config) {
        return new ClusterShape(nodes, config.electionTimeoutMin(), config.electionTimeoutMax(),
                config.heartbeatInterval());
    }

    /** The same shape with every link's latency set to {@code ticks}. */
    public ClusterShape withLatency(long ticks) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, OptionalLong.of(ticks), snapshot, expiry,
                maxSessions, bandwidth, chunk, regions, far, disk, persistLater, torn);
    }

    /** The same shape with a snapshot threshold of {@code entries}; 0 never compacts. */
    public ClusterShape withSnapshot(int entries) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, latency, OptionalInt.of(entries), expiry,
                maxSessions, bandwidth, chunk, regions, far, disk, persistLater, torn);
    }

    /** The same shape with a session timeout of {@code ticks}; 0 never expires a session (ADR-0023). */
    public ClusterShape withExpiry(long ticks) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, OptionalLong.of(ticks),
                maxSessions, bandwidth, chunk, regions, far, disk, persistLater, torn);
    }

    /** The same shape with at most {@code sessions} registered sessions open at once; 0 sets no bound (ADR-0030). */
    public ClusterShape withMaxSessions(int sessions) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, expiry,
                OptionalInt.of(sessions), bandwidth, chunk, regions, far, disk, persistLater, torn);
    }

    /** The same shape with every link carrying at most {@code records} per tick; 0 sets no limit (ADR-0034). */
    public ClusterShape withBandwidth(int records) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, expiry, maxSessions,
                OptionalInt.of(records), chunk, regions, far, disk, persistLater, torn);
    }

    /** The same shape with snapshots sent in chunks of at most {@code records} records; 0 sends them whole (ADR-0034). */
    public ClusterShape withChunk(int records) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, expiry, maxSessions,
                bandwidth, OptionalInt.of(records), regions, far, disk, persistLater, torn);
    }

    /**
     * The same shape with its servers in {@code letters}, one region per server, and {@code ticks} between two
     * regions (ADR-0035); it needs a latency, the latency within a region.
     */
    public ClusterShape withRegions(String letters, long ticks) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, expiry, maxSessions,
                bandwidth, chunk, Optional.of(letters), OptionalLong.of(ticks), disk, persistLater, torn);
    }

    /**
     * The same shape with a disk that takes {@code ticks} to sync, servers that answer before they persist when
     * {@code later}, and crashes that tear the unsynced writes when {@code tornWrites} (ADR-0038).
     */
    public ClusterShape withDisk(int ticks, boolean later, boolean tornWrites) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, expiry, maxSessions,
                bandwidth, chunk, regions, far, OptionalInt.of(ticks), later, tornWrites);
    }

    /** {@code conditions} with this shape's bandwidth when it names one (ADR-0034); unchanged otherwise. */
    public NetworkConditions applyTo(NetworkConditions conditions) {
        return bandwidth.isPresent() ? conditions.withBandwidth(bandwidth.getAsInt()) : conditions;
    }

    /** This shape's latency, or {@code own}, the scenario's, when it names none. */
    public long latencyOr(long own) {
        return latency.orElse(own);
    }

    /**
     * The links a scenario builds on this shape (ADR-0035): its regions, with its latency within one and its far
     * latency between two; else one latency for every link, its own or {@code own}, the scenario's.
     */
    public Mesh meshOr(long own) {
        return regions.isPresent() ? Mesh.placed(latency.getAsLong(), regions.get(), far.getAsLong())
                : Mesh.uniform(latencyOr(own));
    }

    /**
     * {@code config} with this shape's timing, and its threshold, timeout, bound, and chunk when it names them;
     * the PreVote, CheckQuorum, vote lease, lease bound, read batching, and anchor settings stay, and so do the
     * threshold, timeout, bound, and chunk otherwise.
     */
    public RaftConfig applyTo(RaftConfig config) {
        RaftConfig applied = new RaftConfig(timeoutMin, timeoutMax, heartbeat, config.preVote(), config.checkQuorum(),
                snapshot.orElse(config.snapshotThreshold()), config.voteLease(), expiry.orElse(config.sessionTimeout()),
                config.leaseBound(), config.batchReads(), maxSessions.orElse(config.maxSessions()),
                chunk.orElse(config.snapshotChunk()), config.snapshotAnchor(), config.diskDelay(), config.persistLater(),
                config.tornWrites());
        // ADR-0038: a disk named here replaces the scenario's, with this shape's rule and tears.
        return disk.isPresent() ? applied.withDiskDelay(disk.getAsInt()).withPersistLater(persistLater)
                .withTornWrites(torn) : applied;
    }

    /**
     * {@link #COLUMNS}, followed by {@link #LATENCY_COLUMN} when this shape names a latency, then
     * {@link #REGION_COLUMNS} when it names regions (ADR-0035), then {@link #BANDWIDTH_COLUMN},
     * {@link #SNAPSHOT_COLUMN}, {@link #CHUNK_COLUMN}, {@link #EXPIRY_COLUMN}, and {@link #MAX_SESSIONS_COLUMN}, each
     * when it names that field.
     */
    public List<String> columns() {
        var columns = new ArrayList<>(COLUMNS);
        latency.ifPresent(ticks -> columns.add(LATENCY_COLUMN));
        regions.ifPresent(letters -> columns.addAll(REGION_COLUMNS));
        bandwidth.ifPresent(records -> columns.add(BANDWIDTH_COLUMN));
        snapshot.ifPresent(entries -> columns.add(SNAPSHOT_COLUMN));
        chunk.ifPresent(records -> columns.add(CHUNK_COLUMN));
        expiry.ifPresent(ticks -> columns.add(EXPIRY_COLUMN));
        maxSessions.ifPresent(sessions -> columns.add(MAX_SESSIONS_COLUMN));
        disk.ifPresent(ticks -> columns.addAll(DISK_COLUMNS));
        return List.copyOf(columns);
    }

    /** The cells of {@link #columns()}, in that order. */
    public List<String> cells() {
        var cells = new ArrayList<>(List.of(Integer.toString(nodes), Long.toString(timeoutMin),
                Long.toString(timeoutMax), Long.toString(heartbeat)));
        latency.ifPresent(ticks -> cells.add(Long.toString(ticks)));
        regions.ifPresent(letters -> cells.addAll(List.of(letters, Long.toString(far.getAsLong()))));
        bandwidth.ifPresent(records -> cells.add(Integer.toString(records)));
        snapshot.ifPresent(entries -> cells.add(Integer.toString(entries)));
        chunk.ifPresent(records -> cells.add(Integer.toString(records)));
        expiry.ifPresent(ticks -> cells.add(Long.toString(ticks)));
        maxSessions.ifPresent(sessions -> cells.add(Integer.toString(sessions)));
        disk.ifPresent(ticks -> cells.addAll(List.of(Integer.toString(ticks), persistLater ? "later" : "first",
                torn ? "on" : "off")));
        return List.copyOf(cells);
    }

    /**
     * The plan text after {@code cluster}, for example {@code nodes=5 timeout=20-40 heartbeat=8 latency=2},
     * {@code nodes=5 timeout=20-40 heartbeat=8 latency=2 regions=abbaa far=8},
     * {@code nodes=5 timeout=20-40 heartbeat=8 snapshot=16}, or {@code nodes=5 timeout=20-40 heartbeat=8 expiry=60}.
     */
    public String format() {
        return "nodes=" + nodes + " timeout=" + timeoutMin + "-" + timeoutMax + " heartbeat=" + heartbeat
                + (latency.isPresent() ? " latency=" + latency.getAsLong() : "")
                + (regions.isPresent() ? " regions=" + regions.get() + " far=" + far.getAsLong() : "")
                + (bandwidth.isPresent() ? " bandwidth=" + bandwidth.getAsInt() : "")
                + (snapshot.isPresent() ? " snapshot=" + snapshot.getAsInt() : "")
                + (chunk.isPresent() ? " chunk=" + chunk.getAsInt() : "")
                + (expiry.isPresent() ? " expiry=" + expiry.getAsLong() : "")
                + (maxSessions.isPresent() ? " maxsessions=" + maxSessions.getAsInt() : "")
                + (disk.isPresent() ? " disk=" + disk.getAsInt() + (persistLater ? " persist=later" : "")
                        + (torn ? " torn=on" : "") : "");
    }

    /**
     * A short name for files, for example {@code n5-t20-40-h8}, or {@code n5-t20-40-h8-lat2} with a
     * latency ({@code l} already names the loss in chart files), then {@code -regions-abbaa-far8} with regions
     * (ADR-0035), then {@code -snap16} with a threshold, then {@code -exp60} with a session timeout.
     */
    public String tag() {
        return "n" + nodes + "-t" + timeoutMin + "-" + timeoutMax + "-h" + heartbeat
                + (latency.isPresent() ? "-lat" + latency.getAsLong() : "")
                + (regions.isPresent() ? "-regions-" + regions.get() + "-far" + far.getAsLong() : "")
                + (bandwidth.isPresent() ? "-bw" + bandwidth.getAsInt() : "")
                + (snapshot.isPresent() ? "-snap" + snapshot.getAsInt() : "")
                + (chunk.isPresent() ? "-chunk" + chunk.getAsInt() : "")
                + (expiry.isPresent() ? "-exp" + expiry.getAsLong() : "")
                + (maxSessions.isPresent() ? "-max" + maxSessions.getAsInt() : "")
                + (disk.isPresent() ? "-disk" + disk.getAsInt() + (persistLater ? "-later" : "") + (torn ? "-torn" : "")
                        : "");
    }

    /**
     * Reads the text {@link #format()} writes, with the fields in that order; {@code regions=} and {@code far=} come
     * together, right after the latency (ADR-0035).
     */
    public static ClusterShape parse(String text) {
        String[] fields = text.split(" ", -1);
        if (fields.length < 3 || !fields[0].startsWith("nodes=") || !fields[1].startsWith("timeout=")
                || !fields[2].startsWith("heartbeat=")) {
            throw syntax();
        }
        String[] timeout = fields[1].substring("timeout=".length()).split("-", -1);
        if (timeout.length != 2) {
            throw new IllegalArgumentException("Expected timeout=MIN-MAX but got " + fields[1]);
        }
        var shape = new ClusterShape(Integer.parseInt(fields[0].substring("nodes=".length())), Long.parseLong(timeout[0]),
                Long.parseLong(timeout[1]), Long.parseLong(fields[2].substring("heartbeat=".length())));
        int field = 3;
        String letters = null; // ADR-0035: the regions, held until far= arrives
        Integer disk = null; // ADR-0038: the disk, then its rule and tears
        boolean later = false;
        boolean torn = false;
        for (String key : OPTIONAL_FIELDS) {
            if (field < fields.length && fields[field].startsWith(key + "=")) {
                String value = fields[field].substring(key.length() + 1);
                shape = switch (key) {
                    case "latency" -> shape.withLatency(Long.parseLong(value));
                    case "regions" -> {
                        letters = value;
                        yield shape;
                    }
                    case "far" -> {
                        if (letters == null) {
                            throw new IllegalArgumentException(TOGETHER);
                        }
                        yield shape.withRegions(letters, Long.parseLong(value));
                    }
                    case "bandwidth" -> shape.withBandwidth(Integer.parseInt(value));
                    case "snapshot" -> shape.withSnapshot(Integer.parseInt(value));
                    case "chunk" -> shape.withChunk(Integer.parseInt(value));
                    case "expiry" -> shape.withExpiry(Long.parseLong(value));
                    case "maxsessions" -> shape.withMaxSessions(Integer.parseInt(value));
                    case "disk" -> {
                        disk = Integer.parseInt(value);
                        yield shape;
                    }
                    case "persist" -> {
                        later = switch (value) {
                            case "first" -> false;
                            case "later" -> true;
                            default -> throw new IllegalArgumentException("Expected persist=first or persist=later");
                        };
                        yield shape;
                    }
                    default -> {
                        torn = switch (value) {
                            case "on" -> true;
                            case "off" -> false;
                            default -> throw new IllegalArgumentException("Expected torn=on or torn=off");
                        };
                        yield shape;
                    }
                };
                field++;
            }
        }
        if (field != fields.length) {
            throw syntax();
        }
        if (letters != null && shape.regions().isEmpty()) {
            throw new IllegalArgumentException(TOGETHER);
        }
        if (disk == null && (later || torn || text.contains(" persist=") || text.contains(" torn="))) {
            throw new IllegalArgumentException("persist= and torn= follow disk=TICKS (ADR-0038)");
        }
        return disk == null ? shape : shape.withDisk(disk, later, torn);
    }

    /** The optional fields of a cluster line, in the order they must appear. */
    private static final List<String> OPTIONAL_FIELDS = List.of("latency", "regions", "far", "bandwidth", "snapshot",
            "chunk", "expiry", "maxsessions", "disk", "persist", "torn");

    /** ADR-0035: regions without the latency between two, or the reverse. */
    private static final String TOGETHER = "A cluster names its regions and the latency between them together";

    private static IllegalArgumentException syntax() {
        return new IllegalArgumentException("Expected cluster nodes=N timeout=MIN-MAX heartbeat=TICKS [latency=TICKS]"
                + " [regions=LETTERS far=TICKS] [bandwidth=RECORDS] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS]"
                + " [maxsessions=N] [disk=TICKS [persist=first|later] [torn=on|off]]");
    }
}
