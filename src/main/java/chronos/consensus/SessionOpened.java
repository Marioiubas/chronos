package chronos.consensus;

import chronos.network.Observation;

/**
 * A client heard that it registered (ADR-0023): its new {@code session}, the index of its
 * registration entry, after {@code attempts} registration requests.
 */
public record SessionOpened(long session, int attempts) implements Observation {
    public SessionOpened {
        if (session < 1) {
            throw new IllegalArgumentException("A session is the index of its registration entry, not " + session);
        }
        if (attempts < 1) {
            throw new IllegalArgumentException("A registration took at least one request");
        }
    }
}
