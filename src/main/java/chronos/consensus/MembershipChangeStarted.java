package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/** The leader of {@code term} began a membership change (ADR-0021). */
public record MembershipChangeStarted(long term, MembershipChange change) implements Observation {
    public MembershipChangeStarted {
        if (term < 1) {
            throw new IllegalArgumentException("Only a leader of a term >= 1 changes the membership");
        }
        Objects.requireNonNull(change, "change");
    }
}
