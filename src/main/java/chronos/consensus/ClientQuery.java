package chronos.consensus;

import chronos.network.MessageBody;
import java.util.Objects;

/**
 * A client asks a server for the value of {@code key}, served in {@code mode} (ADR-0018). The
 * client is the envelope's source; {@code sequence} identifies the query among the client's
 * requests. A query changes nothing, so it never enters the log.
 */
public record ClientQuery(long sequence, String key, ReadMode mode) implements MessageBody {
    public ClientQuery {
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        requireKey(key);
        Objects.requireNonNull(mode, "mode");
    }

    /** A key is a non-empty name without {@code =}, as in the commands {@code key=value}. */
    static void requireKey(String key) {
        Objects.requireNonNull(key, "key");
        if (key.isEmpty() || key.contains("=")) {
            throw new IllegalArgumentException("A key is a non-empty name without '=': " + key);
        }
    }
}
