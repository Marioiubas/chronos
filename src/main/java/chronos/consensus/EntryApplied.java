package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/**
 * A node applied a committed entry to its state machine; indexes are applied in order from 1.
 * For an entry from a client request (ADR-0016), {@code request} names it, and
 * {@code duplicate} is true when the client's session had already executed that request, so
 * the state machine ignored it. A configuration entry carries its {@code membership} (ADR-0021).
 * Without a request or a membership it prints exactly as before those decisions.
 */
public record EntryApplied(long index, long term, String command, RequestId request, boolean duplicate,
        Membership membership) implements Observation {
    public EntryApplied {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("Entries have index >= 1 and term >= 1");
        }
        Objects.requireNonNull(command, "command");
        if (duplicate && request == null) {
            throw new IllegalArgumentException("Only an entry from a client request can be a duplicate");
        }
        if (membership != null && (!command.equals(RaftNode.CONFIG) || request != null)) {
            throw new IllegalArgumentException("A configuration entry has command " + RaftNode.CONFIG
                    + " and no client request");
        }
    }

    /** An applied entry that is not a configuration entry. */
    public EntryApplied(long index, long term, String command, RequestId request, boolean duplicate) {
        this(index, term, command, request, duplicate, null);
    }

    /** An applied entry without a client request. */
    public EntryApplied(long index, long term, String command) {
        this(index, term, command, null, false);
    }

    /** True when the state machine ran the command: always, unless it was an ignored duplicate. */
    public boolean executed() {
        return !duplicate;
    }

    /** The log entry this applied: equal to the one stored at {@link #index()}. */
    public LogEntry entry() {
        return new LogEntry(term, command, request, membership);
    }

    @Override
    public String toString() {
        return "EntryApplied[index=" + index + ", term=" + term + ", command=" + command
                + (request == null ? "" : ", request=" + request + ", duplicate=" + duplicate)
                + (membership == null ? "" : ", membership=" + membership) + "]";
    }
}
