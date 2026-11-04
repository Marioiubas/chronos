package chronos.consensus;

import chronos.network.MessageBody;
import java.util.Objects;
import java.util.OptionalLong;

/**
 * A client asks a server for the value of {@code key}, served in {@code mode} (ADR-0018). The
 * client is the envelope's source; {@code sequence} identifies the query among the client's
 * requests. A query changes nothing, so it never enters the log.
 *
 * <p>Since ADR-0036 a client that tracks what it has seen sends {@code seen}: the highest log index it has seen in
 * an answer, its own writes' successes included (Ongaro 2014, §6.4.1, p. 75). A server answers such a query only from
 * a state at least that far. Empty for a client that does not track, and then the query prints exactly as before;
 * present, even as 0, for one that does.
 */
public record ClientQuery(long sequence, String key, ReadMode mode, OptionalLong seen) implements MessageBody {
    public ClientQuery {
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        requireKey(key);
        Objects.requireNonNull(mode, "mode");
        requireSeen(seen);
    }

    /** A query from a client that does not track what it has seen. */
    public ClientQuery(long sequence, String key, ReadMode mode) {
        this(sequence, key, mode, OptionalLong.empty());
    }

    /** The index a server must have applied before it answers: {@code seen}, or 0 when the client does not track. */
    public long seenIndex() {
        return seen.orElse(0);
    }

    /** A key is a non-empty name without {@code =}, as in the commands {@code key=value}. */
    static void requireKey(String key) {
        Objects.requireNonNull(key, "key");
        if (key.isEmpty() || key.contains("=")) {
            throw new IllegalArgumentException("A key is a non-empty name without '=': " + key);
        }
    }

    /** ADR-0036: an index a client has seen is absent, or 0 and above. */
    static void requireSeen(OptionalLong seen) {
        Objects.requireNonNull(seen, "seen");
        if (seen.isPresent() && seen.getAsLong() < 0) {
            throw new IllegalArgumentException("A client has seen index 0 or above, not " + seen.getAsLong());
        }
    }

    /** As a record printed before ADR-0036, with {@code seen} last and only when present. */
    @Override
    public String toString() {
        return "ClientQuery[sequence=" + sequence + ", key=" + key + ", mode=" + mode
                + (seen.isPresent() ? ", seen=" + seen.getAsLong() : "") + "]";
    }
}
