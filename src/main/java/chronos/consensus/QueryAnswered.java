package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/**
 * A client heard the answer to its read of {@code key} (ADR-0018): {@code value} (null if
 * never set) at the server's applied index {@code index}, read in {@code mode}. The client
 * first asked at tick {@code invokedAt} and sent {@code attempts} queries in all.
 */
public record QueryAnswered(String key, String value, long index, ReadMode mode, long invokedAt, int attempts)
        implements Observation {
    public QueryAnswered {
        ClientQuery.requireKey(key);
        Objects.requireNonNull(mode, "mode");
        if (index < 0 || invokedAt < 0) {
            throw new IllegalArgumentException("Indexes and ticks are non-negative");
        }
        if (attempts < 1) {
            throw new IllegalArgumentException("An answered read took at least one query");
        }
    }
}
