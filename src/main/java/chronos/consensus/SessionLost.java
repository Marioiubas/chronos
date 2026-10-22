package chronos.consensus;

import chronos.network.Observation;

/**
 * A client heard that its {@code session} had expired (ADR-0023): a leader found no record of it
 * when one of its requests applied. What the client does next is its {@link SessionPolicy}'s choice.
 */
public record SessionLost(long session) implements Observation {
    public SessionLost {
        if (session < 1) {
            throw new IllegalArgumentException("A session is the index of its registration entry, not " + session);
        }
    }
}
