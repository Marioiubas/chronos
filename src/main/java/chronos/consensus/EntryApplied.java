package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/**
 * A node applied a committed entry to its state machine; indexes are applied in order from 1.
 * For an entry from a client request (ADR-0016), {@code request} names it, and
 * {@code duplicate} is true when the client's session had already executed that request, so
 * the state machine ignored it. Without a request it prints exactly as before ADR-0016.
 */
public record EntryApplied(long index, long term, String command, RequestId request, boolean duplicate)
        implements Observation {
    public EntryApplied {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("Entries have index >= 1 and term >= 1");
        }
        Objects.requireNonNull(command, "command");
        if (duplicate && request == null) {
            throw new IllegalArgumentException("Only an entry from a client request can be a duplicate");
        }
    }

    /** An applied entry without a client request. */
    public EntryApplied(long index, long term, String command) {
        this(index, term, command, null, false);
    }

    /** True when the state machine ran the command: always, unless it was an ignored duplicate. */
    public boolean executed() {
        return !duplicate;
    }

    @Override
    public String toString() {
        return "EntryApplied[index=" + index + ", term=" + term + ", command=" + command
                + (request == null ? "" : ", request=" + request + ", duplicate=" + duplicate) + "]";
    }
}
