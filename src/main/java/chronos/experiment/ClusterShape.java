package chronos.experiment;

import chronos.consensus.RaftConfig;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.OptionalLong;

/**
 * The cluster a run uses (ADR-0015): how many Raft members, on a full mesh, and their
 * timing, and optionally the latency of every link (ADR-0017). A plan's {@code cluster} lines
 * name shapes; a scenario has its own for plans without them. Without a latency, a scenario
 * keeps its own.
 */
public record ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat, OptionalLong latency) {
    /** The identity columns a plan with {@code cluster} lines adds after {@code scenario}. */
    public static final List<String> COLUMNS = List.of("nodes", "timeout_min", "timeout_max", "heartbeat");
    /** The identity column after {@link #COLUMNS} when the plan's clusters name a latency. */
    public static final String LATENCY_COLUMN = "latency";

    public ClusterShape {
        Objects.requireNonNull(latency, "latency");
        if (nodes < 1) {
            throw new IllegalArgumentException("A cluster needs at least one node");
        }
        if (latency.isPresent() && latency.getAsLong() < 1) {
            throw new IllegalArgumentException("A cluster's latency is at least 1 tick");
        }
        // Validate the timing through the type that will use it.
        new RaftConfig(timeoutMin, timeoutMax, heartbeat);
    }

    /** A shape without a latency: each scenario keeps its own. */
    public ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat) {
        this(nodes, timeoutMin, timeoutMax, heartbeat, OptionalLong.empty());
    }

    /** {@code nodes} members with the timing of {@code config}. */
    public static ClusterShape of(int nodes, RaftConfig config) {
        return new ClusterShape(nodes, config.electionTimeoutMin(), config.electionTimeoutMax(),
                config.heartbeatInterval());
    }

    /** The same shape with every link's latency set to {@code ticks}. */
    public ClusterShape withLatency(long ticks) {
        return new ClusterShape(nodes, timeoutMin, timeoutMax, heartbeat, OptionalLong.of(ticks));
    }

    /** This shape's latency, or {@code own}, the scenario's, when it names none. */
    public long latencyOr(long own) {
        return latency.orElse(own);
    }

    /** {@code config} with this shape's timing; its PreVote and CheckQuorum settings stay. */
    public RaftConfig applyTo(RaftConfig config) {
        return new RaftConfig(timeoutMin, timeoutMax, heartbeat, config.preVote(), config.checkQuorum());
    }

    /** {@link #COLUMNS}, followed by {@link #LATENCY_COLUMN} when this shape names a latency. */
    public List<String> columns() {
        if (latency.isEmpty()) {
            return COLUMNS;
        }
        var columns = new ArrayList<>(COLUMNS);
        columns.add(LATENCY_COLUMN);
        return List.copyOf(columns);
    }

    /** The cells of {@link #columns()}, in that order. */
    public List<String> cells() {
        var cells = new ArrayList<>(List.of(Integer.toString(nodes), Long.toString(timeoutMin),
                Long.toString(timeoutMax), Long.toString(heartbeat)));
        latency.ifPresent(ticks -> cells.add(Long.toString(ticks)));
        return List.copyOf(cells);
    }

    /** The plan text after {@code cluster}, for example {@code nodes=5 timeout=20-40 heartbeat=8 latency=2}. */
    public String format() {
        return "nodes=" + nodes + " timeout=" + timeoutMin + "-" + timeoutMax + " heartbeat=" + heartbeat
                + (latency.isPresent() ? " latency=" + latency.getAsLong() : "");
    }

    /**
     * A short name for files, for example {@code n5-t20-40-h8}, or {@code n5-t20-40-h8-lat2} with a
     * latency ({@code l} already names the loss in chart files).
     */
    public String tag() {
        return "n" + nodes + "-t" + timeoutMin + "-" + timeoutMax + "-h" + heartbeat
                + (latency.isPresent() ? "-lat" + latency.getAsLong() : "");
    }

    /** Reads the text {@link #format()} writes, with the fields in that order. */
    public static ClusterShape parse(String text) {
        String[] fields = text.split(" ", -1);
        if (fields.length < 3 || fields.length > 4 || !fields[0].startsWith("nodes=")
                || !fields[1].startsWith("timeout=") || !fields[2].startsWith("heartbeat=")
                || (fields.length == 4 && !fields[3].startsWith("latency="))) {
            throw new IllegalArgumentException("Expected cluster nodes=N timeout=MIN-MAX heartbeat=TICKS [latency=TICKS]");
        }
        String[] timeout = fields[1].substring("timeout=".length()).split("-", -1);
        if (timeout.length != 2) {
            throw new IllegalArgumentException("Expected timeout=MIN-MAX but got " + fields[1]);
        }
        var shape = new ClusterShape(Integer.parseInt(fields[0].substring("nodes=".length())), Long.parseLong(timeout[0]),
                Long.parseLong(timeout[1]), Long.parseLong(fields[2].substring("heartbeat=".length())));
        return fields.length == 4 ? shape.withLatency(Long.parseLong(fields[3].substring("latency=".length()))) : shape;
    }
}
