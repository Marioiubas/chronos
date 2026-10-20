package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/** A leader appended a new entry to its own log (a client command or the election no-op). */
public record EntryAppended(long index, long term, String command) implements Observation {
    public EntryAppended {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("Entries have index >= 1 and term >= 1");
        }
        Objects.requireNonNull(command, "command");
    }
}
