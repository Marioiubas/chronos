package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/**
 * A leader appended a new entry to its own log (a client command, the election no-op, or a
 * configuration entry with its new {@code membership}, ADR-0021; null for any other entry, which
 * prints exactly as before).
 */
public record EntryAppended(long index, long term, String command, Membership membership) implements Observation {
    public EntryAppended {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("Entries have index >= 1 and term >= 1");
        }
        Objects.requireNonNull(command, "command");
        if (membership != null && !command.equals(RaftNode.CONFIG)) {
            throw new IllegalArgumentException("A configuration entry has command " + RaftNode.CONFIG);
        }
    }

    /** An appended entry that is not a configuration entry. */
    public EntryAppended(long index, long term, String command) {
        this(index, term, command, null);
    }

    @Override
    public String toString() {
        return "EntryAppended[index=" + index + ", term=" + term + ", command=" + command
                + (membership == null ? "" : ", membership=" + membership) + "]";
    }
}
