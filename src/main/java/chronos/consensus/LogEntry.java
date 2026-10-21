package chronos.consensus;

import java.util.Objects;

/**
 * One replicated log entry: the term in which a leader created it, an opaque command,
 * the client request it came from, or null for scenario input and no-ops (ADR-0016), and the
 * new membership of a configuration entry, or null for every other entry (ADR-0021). An entry
 * without a request or a membership prints exactly as before those decisions.
 */
public record LogEntry(long term, String command, RequestId request, Membership membership) {
    public LogEntry {
        if (term < 1) {
            throw new IllegalArgumentException("Log entries are created in terms >= 1");
        }
        Objects.requireNonNull(command, "command");
        if (membership != null && (!command.equals(RaftNode.CONFIG) || request != null)) {
            throw new IllegalArgumentException("A configuration entry has command " + RaftNode.CONFIG
                    + " and no client request");
        }
    }

    /** An entry that is not a configuration entry. */
    public LogEntry(long term, String command, RequestId request) {
        this(term, command, request, null);
    }

    /** An entry without a client request. */
    public LogEntry(long term, String command) {
        this(term, command, null);
    }

    /** A configuration entry (ADR-0021): from its index on, its server's membership is {@code membership}. */
    public static LogEntry configuration(long term, Membership membership) {
        return new LogEntry(term, RaftNode.CONFIG, null, Objects.requireNonNull(membership, "membership"));
    }

    @Override
    public String toString() {
        return "LogEntry[term=" + term + ", command=" + command + (request == null ? "" : ", request=" + request)
                + (membership == null ? "" : ", membership=" + membership) + "]";
    }
}
