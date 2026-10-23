package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/**
 * A client heard the answer to its read of {@code key} (ADR-0018): {@code value} (null if
 * never set) at the server's applied index {@code index}, read in {@code mode}. The client
 * first asked at tick {@code invokedAt} and sent {@code attempts} queries in all. {@code lease}
 * marks an answer the leader gave under its lease (ADR-0024).
 */
public record QueryAnswered(String key, String value, long index, ReadMode mode, long invokedAt, int attempts,
        boolean lease) implements Observation {
    public QueryAnswered {
        ClientQuery.requireKey(key);
        Objects.requireNonNull(mode, "mode");
        if (index < 0 || invokedAt < 0) {
            throw new IllegalArgumentException("Indexes and ticks are non-negative");
        }
        if (attempts < 1) {
            throw new IllegalArgumentException("An answered read took at least one query");
        }
        if (lease && mode != ReadMode.LEASE) {
            throw new IllegalArgumentException("Only a lease read is answered under a lease");
        }
    }

    /** Not under a lease. */
    public QueryAnswered(String key, String value, long index, ReadMode mode, long invokedAt, int attempts) {
        this(key, value, index, mode, invokedAt, attempts, false);
    }

    /** As a record prints, with {@code lease} only when set. */
    @Override
    public String toString() {
        return "QueryAnswered[key=" + key + ", value=" + value + ", index=" + index + ", mode=" + mode + ", invokedAt="
                + invokedAt + ", attempts=" + attempts + (lease ? ", lease=true" : "") + "]";
    }
}
