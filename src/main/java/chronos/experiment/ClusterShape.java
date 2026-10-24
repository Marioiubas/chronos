package chronos.experiment;

import chronos.consensus.RaftConfig;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.OptionalInt;
import java.util.OptionalLong;

/**
 * The cluster a run uses (ADR-0015): how many Raft members, on a full mesh, and their
 * timing, optionally the latency of every link (ADR-0017), optionally a snapshot threshold
 * (ADR-0020), optionally a session timeout (ADR-0023), and optionally a bound on open sessions
 * (ADR-0030). A plan's {@code cluster} lines name shapes; a scenario has its own for plans without
 * them. Without a latency, a scenario keeps its own, and likewise its threshold, its timeout, and its
 * bound.
 */
public record ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat, OptionalLong latency,
        OptionalInt snapshot, OptionalLong expiry, OptionalInt maxSessions) {
    /** The identity columns a plan with {@code cluster} lines adds after {@code scenario}. */
    public static final List<String> COLUMNS = List.of("nodes", "timeout_min", "timeout_max", "heartbeat");
    /** The identity column after {@link #COLUMNS} when the plan's clusters name a latency. */
    public static final String LATENCY_COLUMN = "latency";
    /** The identity column after the others when the plan's clusters name a snapshot threshold. */
    public static final String SNAPSHOT_COLUMN = "snapshot";
    /** The identity column after the others when the plan's clusters name a session timeout (ADR-0023). */
    public static final String EXPIRY_COLUMN = "expiry";
    /** The identity column after the others when the plan's clusters name a bound on open sessions (ADR-0030). */
    public static final String MAX_SESSIONS_COLUMN = "max_sessions";

    public ClusterShape {
        Objects.requireNonNull(latency, "latency");
        Objects.requireNonNull(snapshot, "snapshot");
        Objects.requireNonNull(expiry, "expiry");
        Objects.requireNonNull(maxSessions, "maxSessions");
        if (nodes < 1) {
            throw new IllegalArgumentException("A cluster needs at least one node");
        }
        if (latency.isPresent() && latency.getAsLong() < 1) {
            throw new IllegalArgumentException("A cluster's latency is at least 1 tick");
        }
        // Validate the timing, the threshold, the timeout, and the bound through the type that will use them.
        new RaftConfig(timeoutMin, timeoutMax, heartbeat, false, false, snapshot.orElse(0), false, expiry.orElse(0))
                .withMaxSessions(maxSessions.orElse(0));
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
                maxSessions);
    }

    /** The same shape with a snapshot threshold of {@code entries}; 0 never compacts. */
    public ClusterShape withSnapshot(int entries) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, latency, OptionalInt.of(entries), expiry,
                maxSessions);
    }

    /** The same shape with a session timeout of {@code ticks}; 0 never expires a session (ADR-0023). */
    public ClusterShape withExpiry(long ticks) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, OptionalLong.of(ticks),
                maxSessions);
    }

    /** The same shape with at most {@code sessions} registered sessions open at once; 0 sets no bound (ADR-0030). */
    public ClusterShape withMaxSessions(int sessions) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, latency, snapshot, expiry,
                OptionalInt.of(sessions));
    }

    /** This shape's latency, or {@code own}, the scenario's, when it names none. */
    public long latencyOr(long own) {
        return latency.orElse(own);
    }

    /**
     * {@code config} with this shape's timing, and its threshold, timeout, and bound when it names them;
     * the PreVote, CheckQuorum, vote lease, lease bound, and read batching settings stay, and so do the
     * threshold, timeout, and bound otherwise.
     */
    public RaftConfig applyTo(RaftConfig config) {
        return new RaftConfig(timeoutMin, timeoutMax, heartbeat, config.preVote(), config.checkQuorum(),
                snapshot.orElse(config.snapshotThreshold()), config.voteLease(), expiry.orElse(config.sessionTimeout()),
                config.leaseBound(), config.batchReads(), maxSessions.orElse(config.maxSessions()));
    }

    /**
     * {@link #COLUMNS}, followed by {@link #LATENCY_COLUMN} when this shape names a latency, then
     * {@link #SNAPSHOT_COLUMN} when it names a threshold, then {@link #EXPIRY_COLUMN} when it names
     * a timeout.
     */
    public List<String> columns() {
        var columns = new ArrayList<>(COLUMNS);
        latency.ifPresent(ticks -> columns.add(LATENCY_COLUMN));
        snapshot.ifPresent(entries -> columns.add(SNAPSHOT_COLUMN));
        expiry.ifPresent(ticks -> columns.add(EXPIRY_COLUMN));
        maxSessions.ifPresent(sessions -> columns.add(MAX_SESSIONS_COLUMN));
        return List.copyOf(columns);
    }

    /** The cells of {@link #columns()}, in that order. */
    public List<String> cells() {
        var cells = new ArrayList<>(List.of(Integer.toString(nodes), Long.toString(timeoutMin),
                Long.toString(timeoutMax), Long.toString(heartbeat)));
        latency.ifPresent(ticks -> cells.add(Long.toString(ticks)));
        snapshot.ifPresent(entries -> cells.add(Integer.toString(entries)));
        expiry.ifPresent(ticks -> cells.add(Long.toString(ticks)));
        maxSessions.ifPresent(sessions -> cells.add(Integer.toString(sessions)));
        return List.copyOf(cells);
    }

    /**
     * The plan text after {@code cluster}, for example {@code nodes=5 timeout=20-40 heartbeat=8 latency=2},
     * {@code nodes=5 timeout=20-40 heartbeat=8 snapshot=16}, or {@code nodes=5 timeout=20-40 heartbeat=8 expiry=60}.
     */
    public String format() {
        return "nodes=" + nodes + " timeout=" + timeoutMin + "-" + timeoutMax + " heartbeat=" + heartbeat
                + (latency.isPresent() ? " latency=" + latency.getAsLong() : "")
                + (snapshot.isPresent() ? " snapshot=" + snapshot.getAsInt() : "")
                + (expiry.isPresent() ? " expiry=" + expiry.getAsLong() : "")
                + (maxSessions.isPresent() ? " maxsessions=" + maxSessions.getAsInt() : "");
    }

    /**
     * A short name for files, for example {@code n5-t20-40-h8}, or {@code n5-t20-40-h8-lat2} with a
     * latency ({@code l} already names the loss in chart files), then {@code -snap16} with a threshold,
     * then {@code -exp60} with a session timeout.
     */
    public String tag() {
        return "n" + nodes + "-t" + timeoutMin + "-" + timeoutMax + "-h" + heartbeat
                + (latency.isPresent() ? "-lat" + latency.getAsLong() : "")
                + (snapshot.isPresent() ? "-snap" + snapshot.getAsInt() : "")
                + (expiry.isPresent() ? "-exp" + expiry.getAsLong() : "")
                + (maxSessions.isPresent() ? "-max" + maxSessions.getAsInt() : "");
    }

    /** Reads the text {@link #format()} writes, with the fields in that order. */
    public static ClusterShape parse(String text) {
        String[] fields = text.split(" ", -1);
        int optional = 3;
        boolean latency = fields.length > optional && fields[optional].startsWith("latency=");
        if (latency) {
            optional++;
        }
        boolean snapshot = fields.length > optional && fields[optional].startsWith("snapshot=");
        if (snapshot) {
            optional++;
        }
        int snapshotField = optional - 1;
        boolean expiry = fields.length > optional && fields[optional].startsWith("expiry=");
        if (expiry) {
            optional++;
        }
        int expiryField = optional - 1;
        boolean maxSessions = fields.length > optional && fields[optional].startsWith("maxsessions=");
        if (maxSessions) {
            optional++;
        }
        if (fields.length < 3 || fields.length != optional || !fields[0].startsWith("nodes=")
                || !fields[1].startsWith("timeout=") || !fields[2].startsWith("heartbeat=")) {
            throw new IllegalArgumentException("Expected cluster nodes=N timeout=MIN-MAX heartbeat=TICKS [latency=TICKS]"
                    + " [snapshot=ENTRIES] [expiry=TICKS] [maxsessions=N]");
        }
        String[] timeout = fields[1].substring("timeout=".length()).split("-", -1);
        if (timeout.length != 2) {
            throw new IllegalArgumentException("Expected timeout=MIN-MAX but got " + fields[1]);
        }
        var shape = new ClusterShape(Integer.parseInt(fields[0].substring("nodes=".length())), Long.parseLong(timeout[0]),
                Long.parseLong(timeout[1]), Long.parseLong(fields[2].substring("heartbeat=".length())));
        if (latency) {
            shape = shape.withLatency(Long.parseLong(fields[3].substring("latency=".length())));
        }
        if (snapshot) {
            shape = shape.withSnapshot(Integer.parseInt(fields[snapshotField].substring("snapshot=".length())));
        }
        if (expiry) {
            shape = shape.withExpiry(Long.parseLong(fields[expiryField].substring("expiry=".length())));
        }
        if (maxSessions) {
            shape = shape.withMaxSessions(Integer.parseInt(fields[optional - 1].substring("maxsessions=".length())));
        }
        return shape;
    }
}
