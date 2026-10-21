package chronos.consensus;

import chronos.network.Observation;

/** A follower replaced its state with a leader's snapshot through {@code index} of term {@code term} (ADR-0020). */
public record SnapshotInstalled(long index, long term) implements Observation {
    public SnapshotInstalled {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("A snapshot covers at least one entry, of a term >= 1");
        }
    }
}
