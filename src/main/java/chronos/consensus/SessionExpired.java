package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Observation;
import java.util.Objects;

/**
 * A server expired {@code client}'s registered {@code session} just before applying the entry at
 * {@code index} (ADR-0023; Ongaro 2014, §6.3): the session's last activity was earlier than that
 * entry's time minus the session timeout. Every server that applies {@code index} expires the
 * same sessions there.
 *
 * <p>Since ADR-0030 a session can also be {@code evicted}: the entry at {@code index} is a
 * registration that found {@link RaftConfig#maxSessions()} registered sessions open, and this one was
 * the least recently used, the open session whose latest entry had the lowest index. Printed only
 * when set.
 */
public record SessionExpired(long index, NodeId client, long session, boolean evicted) implements Observation {
    public SessionExpired {
        if (index < 1 || session < 1 || session >= index) {
            throw new IllegalArgumentException("A session opened at an index below the one that expires it, not "
                    + session + " at " + index);
        }
        Objects.requireNonNull(client, "client");
    }

    /** A session expired by the log's time (ADR-0023). */
    public SessionExpired(long index, NodeId client, long session) {
        this(index, client, session, false);
    }

    @Override
    public String toString() {
        return "SessionExpired[index=" + index + ", client=" + client + ", session=" + session
                + (evicted ? ", evicted=true" : "") + "]";
    }
}
