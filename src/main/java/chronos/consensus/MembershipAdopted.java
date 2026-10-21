package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/**
 * A server's latest membership changed (ADR-0021): to the configuration entry at {@code index},
 * or to its snapshot's or bootstrap membership ({@code index} 0 for the bootstrap). It happens
 * when an entry is appended, truncated, installed, or restored.
 */
public record MembershipAdopted(long index, Membership membership) implements Observation {
    public MembershipAdopted {
        if (index < 0) {
            throw new IllegalArgumentException("A membership comes from index 0 (the bootstrap) or an entry");
        }
        Objects.requireNonNull(membership, "membership");
    }
}
