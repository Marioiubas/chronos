package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Observation;
import java.util.Objects;

/**
 * A server expired {@code client}'s registered {@code session} just before applying the entry at
 * {@code index} (ADR-0023; Ongaro 2014, §6.3): the session's last activity was earlier than that
 * entry's time minus the session timeout. Every server that applies {@code index} expires the
 * same sessions there.
 */
public record SessionExpired(long index, NodeId client, long session) implements Observation {
    public SessionExpired {
        if (index < 1 || session < 1 || session >= index) {
            throw new IllegalArgumentException("A session opened at an index below the one that expires it, not "
                    + session + " at " + index);
        }
        Objects.requireNonNull(client, "client");
    }
}
