package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/**
 * A node applied a committed entry to its state machine; indexes are applied in order from 1.
 * For an entry from a client request (ADR-0016), {@code request} names it, and
 * {@code duplicate} is true when the client's session had already executed that request, so
 * the state machine ignored it. A configuration entry carries its {@code membership} (ADR-0021).
 * Without a request or a membership it prints exactly as before those decisions.
 *
 * <p>ADR-0023: {@code expired} is true when the server had no record of the request's session, so
 * the request did not run; and {@code time} is the entry's time, 0 for none. Each prints only when
 * set.
 */
public record EntryApplied(long index, long term, String command, RequestId request, boolean duplicate,
        Membership membership, boolean expired, long time) implements Observation {
    public EntryApplied {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("Entries have index >= 1 and term >= 1");
        }
        Objects.requireNonNull(command, "command");
        if ((duplicate || expired) && request == null) {
            throw new IllegalArgumentException("Only an entry from a client request can be a duplicate or expired");
        }
        if (duplicate && expired) {
            throw new IllegalArgumentException("A request in an expired session is not a duplicate");
        }
        if (membership != null && (!command.equals(RaftNode.CONFIG) || request != null)) {
            throw new IllegalArgumentException("A configuration entry has command " + RaftNode.CONFIG
                    + " and no client request");
        }
        if (time < 0) {
            throw new IllegalArgumentException("An entry's time is 0 (none) or a tick");
        }
    }

    /** An applied entry without a session outcome or a time. */
    public EntryApplied(long index, long term, String command, RequestId request, boolean duplicate,
            Membership membership) {
        this(index, term, command, request, duplicate, membership, false, 0);
    }

    /** An applied entry that is not a configuration entry. */
    public EntryApplied(long index, long term, String command, RequestId request, boolean duplicate) {
        this(index, term, command, request, duplicate, null);
    }

    /** An applied entry without a client request. */
    public EntryApplied(long index, long term, String command) {
        this(index, term, command, null, false);
    }

    /** The observation of applying {@code entry} at {@code index}, with the session's verdict on its request. */
    public static EntryApplied of(long index, LogEntry entry, boolean duplicate, boolean expired) {
        return new EntryApplied(index, entry.term(), entry.command(), entry.request(), duplicate, entry.membership(),
                expired, entry.time());
    }

    /** True when the state machine ran the command: always, unless it was an ignored duplicate or its session expired. */
    public boolean executed() {
        return !duplicate && !expired;
    }

    /** The log entry this applied: equal to the one stored at {@link #index()}. */
    public LogEntry entry() {
        return new LogEntry(term, command, request, membership, time);
    }

    @Override
    public String toString() {
        return "EntryApplied[index=" + index + ", term=" + term + ", command=" + command
                + (request == null ? "" : ", request=" + request + ", duplicate=" + duplicate)
                + (expired ? ", expired=true" : "") + (membership == null ? "" : ", membership=" + membership)
                + (time == 0 ? "" : ", time=" + time) + "]";
    }
}
