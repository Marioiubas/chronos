package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/** The leader of {@code term} committed the configuration entry at {@code index} for its change (ADR-0021). */
public record MembershipChangeCommitted(long term, MembershipChange change, long index) implements Observation {
    public MembershipChangeCommitted {
        if (term < 1 || index < 1) {
            throw new IllegalArgumentException("A change commits an entry >= 1 in a term >= 1");
        }
        Objects.requireNonNull(change, "change");
    }
}
