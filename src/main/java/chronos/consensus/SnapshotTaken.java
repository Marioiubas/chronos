package chronos.consensus;

import chronos.network.Observation;

/** A server compacted its log through {@code index}, the last entry it applied, of term {@code term} (ADR-0020). */
public record SnapshotTaken(long index, long term) implements Observation {
    public SnapshotTaken {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("A snapshot covers at least one entry, of a term >= 1");
        }
    }
}
