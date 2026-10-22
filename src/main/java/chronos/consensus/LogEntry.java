package chronos.consensus;

import java.util.Objects;

/**
 * One replicated log entry: the term in which a leader created it, an opaque command,
 * the client request it came from, or null for scenario input and no-ops (ADR-0016), and the
 * new membership of a configuration entry, or null for every other entry (ADR-0021). An entry
 * without a request or a membership prints exactly as before those decisions.
 *
 * <p>With a session timeout (ADR-0023), the leader stamps every entry it appends with its tick:
 * {@code time}, 0 for none and printed only when set. A {@link RaftNode#REGISTER} entry carries
 * the registering client's request, in no session; a {@link RaftNode#KEEPALIVE} entry a request
 * in a session.
 */
public record LogEntry(long term, String command, RequestId request, Membership membership, long time) {
    public LogEntry {
        if (term < 1) {
            throw new IllegalArgumentException("Log entries are created in terms >= 1");
        }
        Objects.requireNonNull(command, "command");
        if (membership != null && (!command.equals(RaftNode.CONFIG) || request != null)) {
            throw new IllegalArgumentException("A configuration entry has command " + RaftNode.CONFIG
                    + " and no client request");
        }
        if (command.equals(RaftNode.REGISTER) && (request == null || request.session() != 0)) {
            throw new IllegalArgumentException("A registration entry has the client's request, in no session");
        }
        if (command.equals(RaftNode.KEEPALIVE) && (request == null || request.session() == 0)) {
            throw new IllegalArgumentException("A keep-alive entry has a request in a session");
        }
        if (time < 0) {
            throw new IllegalArgumentException("An entry's time is 0 (none) or the tick its leader appended it at");
        }
    }

    /** An entry without a time. */
    public LogEntry(long term, String command, RequestId request, Membership membership) {
        this(term, command, request, membership, 0);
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

    /** The same entry stamped with the tick its leader appended it at (ADR-0023). */
    public LogEntry at(long tick) {
        return new LogEntry(term, command, request, membership, tick);
    }

    @Override
    public String toString() {
        return "LogEntry[term=" + term + ", command=" + command + (request == null ? "" : ", request=" + request)
                + (membership == null ? "" : ", membership=" + membership) + (time == 0 ? "" : ", time=" + time) + "]";
    }
}
