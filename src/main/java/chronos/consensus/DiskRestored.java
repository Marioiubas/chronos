package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Observation;

/**
 * A server recovered from a crash with {@code kept} of the {@code kept + lost} writes it had not synced when it crashed
 * (ADR-0038): none of them without torn writes, a prefix drawn from its disk stream with them. Its stable storage then
 * holds term {@code term}, vote {@code vote} (null for none), and a log whose last index is {@code lastIndex}; that is
 * what it restarts from. Observed only by a server with a disk that crashed with unsynced writes.
 */
public record DiskRestored(int kept, int lost, long term, NodeId vote, long lastIndex) implements Observation {
    public DiskRestored {
        if (kept < 0 || lost < 0 || kept + lost == 0) {
            throw new IllegalArgumentException("A restore follows at least one unsynced write: kept=" + kept + ", lost="
                    + lost);
        }
        if (term < 0 || lastIndex < 0) {
            throw new IllegalArgumentException("A term and an index are non-negative");
        }
    }
}
