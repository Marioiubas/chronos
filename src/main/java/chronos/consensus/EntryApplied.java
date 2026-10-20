package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/** A node applied a committed entry to its state machine; indexes are applied in order from 1. */
public record EntryApplied(long index, long term, String command) implements Observation {
    public EntryApplied {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("Entries have index >= 1 and term >= 1");
        }
        Objects.requireNonNull(command, "command");
    }
}
