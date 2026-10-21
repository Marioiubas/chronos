package chronos.experiment;

import chronos.consensus.RaftConfig;
import java.util.List;

/**
 * The cluster a run uses (ADR-0015): how many Raft members, on a full mesh, and their
 * timing. A plan's {@code cluster} lines name shapes; a scenario has its own for plans
 * without them. Latency is not part of the shape: it belongs to the network.
 */
public record ClusterShape(int nodes, long timeoutMin, long timeoutMax, long heartbeat) {
    /** The identity columns a plan with {@code cluster} lines adds after {@code scenario}. */
    public static final List<String> COLUMNS = List.of("nodes", "timeout_min", "timeout_max", "heartbeat");

    public ClusterShape {
        if (nodes < 1) {
            throw new IllegalArgumentException("A cluster needs at least one node");
        }
        // Validate the timing through the type that will use it.
        new RaftConfig(timeoutMin, timeoutMax, heartbeat);
    }

    /** {@code nodes} members with the timing of {@code config}. */
    public static ClusterShape of(int nodes, RaftConfig config) {
        return new ClusterShape(nodes, config.electionTimeoutMin(), config.electionTimeoutMax(),
                config.heartbeatInterval());
    }

    /** {@code config} with this shape's timing; its PreVote and CheckQuorum settings stay. */
    public RaftConfig applyTo(RaftConfig config) {
        return new RaftConfig(timeoutMin, timeoutMax, heartbeat, config.preVote(), config.checkQuorum());
    }

    /** The cells of {@link #COLUMNS}, in that order. */
    public List<String> cells() {
        return List.of(Integer.toString(nodes), Long.toString(timeoutMin), Long.toString(timeoutMax),
                Long.toString(heartbeat));
    }

    /** The plan text after {@code cluster}, for example {@code nodes=5 timeout=20-40 heartbeat=8}. */
    public String format() {
        return "nodes=" + nodes + " timeout=" + timeoutMin + "-" + timeoutMax + " heartbeat=" + heartbeat;
    }

    /** A short name for files, for example {@code n5-t20-40-h8}. */
    public String tag() {
        return "n" + nodes + "-t" + timeoutMin + "-" + timeoutMax + "-h" + heartbeat;
    }

    /** Reads the text {@link #format()} writes, with the fields in that order. */
    public static ClusterShape parse(String text) {
        String[] fields = text.split(" ", -1);
        if (fields.length != 3 || !fields[0].startsWith("nodes=") || !fields[1].startsWith("timeout=")
                || !fields[2].startsWith("heartbeat=")) {
            throw new IllegalArgumentException("Expected cluster nodes=N timeout=MIN-MAX heartbeat=TICKS");
        }
        String[] timeout = fields[1].substring("timeout=".length()).split("-", -1);
        if (timeout.length != 2) {
            throw new IllegalArgumentException("Expected timeout=MIN-MAX but got " + fields[1]);
        }
        return new ClusterShape(Integer.parseInt(fields[0].substring("nodes=".length())), Long.parseLong(timeout[0]),
                Long.parseLong(timeout[1]), Long.parseLong(fields[2].substring("heartbeat=".length())));
    }
}
