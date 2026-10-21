package chronos.experiment;

import chronos.consensus.RaftConfig;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.OptionalInt;
import java.util.OptionalLong;

/**
 * The cluster a run uses (ADR-0015): how many Raft members, on a full mesh, and their
 * timing, optionally the latency of every link (ADR-0017), and optionally a snapshot threshold
 * (ADR-0020). A plan's {@code cluster} lines name shapes; a scenario has its own for plans
 * without them. Without a latency, a scenario keeps its own, and likewise its threshold.
 */
public record ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat, OptionalLong latency,
        OptionalInt snapshot) {
    /** The identity columns a plan with {@code cluster} lines adds after {@code scenario}. */
    public static final List<String> COLUMNS = List.of("nodes", "timeout_min", "timeout_max", "heartbeat");
    /** The identity column after {@link #COLUMNS} when the plan's clusters name a latency. */
    public static final String LATENCY_COLUMN = "latency";
    /** The identity column after the others when the plan's clusters name a snapshot threshold. */
    public static final String SNAPSHOT_COLUMN = "snapshot";

    public ClusterShape {
        Objects.requireNonNull(latency, "latency");
        Objects.requireNonNull(snapshot, "snapshot");
        if (nodes < 1) {
            throw new IllegalArgumentException("A cluster needs at least one node");
        }
        if (latency.isPresent() && latency.getAsLong() < 1) {
            throw new IllegalArgumentException("A cluster's latency is at least 1 tick");
        }
        // Validate the timing and the threshold through the type that will use them.
        new RaftConfig(timeoutMin, timeoutMax, heartbeat, false, false, snapshot.orElse(0));
    }

    /** A shape without a latency or a threshold: each scenario keeps its own. */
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
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, OptionalLong.of(ticks), snapshot);
    }

    /** The same shape with a snapshot threshold of {@code entries}; 0 never compacts. */
    public ClusterShape withSnapshot(int entries) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, latency, OptionalInt.of(entries));
    }

    /** This shape's latency, or {@code own}, the scenario's, when it names none. */
    public long latencyOr(long own) {
        return latency.orElse(own);
    }

    /**
     * {@code config} with this shape's timing, and its threshold when it names one; the PreVote,
     * CheckQuorum, and vote lease settings stay, and so does the threshold otherwise.
     */
    public RaftConfig applyTo(RaftConfig config) {
        return new RaftConfig(timeoutMin, timeoutMax, heartbeat, config.preVote(), config.checkQuorum(),
                snapshot.orElse(config.snapshotThreshold()), config.voteLease());
    }

    /**
     * {@link #COLUMNS}, followed by {@link #LATENCY_COLUMN} when this shape names a latency, then
     * {@link #SNAPSHOT_COLUMN} when it names a threshold.
     */
    public List<String> columns() {
        var columns = new ArrayList<>(COLUMNS);
        latency.ifPresent(ticks -> columns.add(LATENCY_COLUMN));
        snapshot.ifPresent(entries -> columns.add(SNAPSHOT_COLUMN));
        return List.copyOf(columns);
    }

    /** The cells of {@link #columns()}, in that order. */
    public List<String> cells() {
        var cells = new ArrayList<>(List.of(Integer.toString(nodes), Long.toString(timeoutMin),
                Long.toString(timeoutMax), Long.toString(heartbeat)));
        latency.ifPresent(ticks -> cells.add(Long.toString(ticks)));
        snapshot.ifPresent(entries -> cells.add(Integer.toString(entries)));
        return List.copyOf(cells);
    }

    /**
     * The plan text after {@code cluster}, for example {@code nodes=5 timeout=20-40 heartbeat=8 latency=2}
     * or {@code nodes=5 timeout=20-40 heartbeat=8 snapshot=16}.
     */
    public String format() {
        return "nodes=" + nodes + " timeout=" + timeoutMin + "-" + timeoutMax + " heartbeat=" + heartbeat
                + (latency.isPresent() ? " latency=" + latency.getAsLong() : "")
                + (snapshot.isPresent() ? " snapshot=" + snapshot.getAsInt() : "");
    }

    /**
     * A short name for files, for example {@code n5-t20-40-h8}, or {@code n5-t20-40-h8-lat2} with a
     * latency ({@code l} already names the loss in chart files), then {@code -snap16} with a threshold.
     */
    public String tag() {
        return "n" + nodes + "-t" + timeoutMin + "-" + timeoutMax + "-h" + heartbeat
                + (latency.isPresent() ? "-lat" + latency.getAsLong() : "")
                + (snapshot.isPresent() ? "-snap" + snapshot.getAsInt() : "");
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
        if (fields.length < 3 || fields.length != optional || !fields[0].startsWith("nodes=")
                || !fields[1].startsWith("timeout=") || !fields[2].startsWith("heartbeat=")) {
            throw new IllegalArgumentException(
                    "Expected cluster nodes=N timeout=MIN-MAX heartbeat=TICKS [latency=TICKS] [snapshot=ENTRIES]");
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
            shape = shape.withSnapshot(Integer.parseInt(fields[optional - 1].substring("snapshot=".length())));
        }
        return shape;
    }
}
