package chronos.consensus;

import chronos.network.Observation;

/** A recovered server loaded its durable snapshot through {@code index} of term {@code term} (ADR-0020). */
public record SnapshotRestored(long index, long term) implements Observation {
    public SnapshotRestored {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("A snapshot covers at least one entry, of a term >= 1");
        }
    }
}
