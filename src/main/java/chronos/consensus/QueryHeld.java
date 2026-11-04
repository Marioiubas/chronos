package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Observation;
import java.util.Objects;

/**
 * A server did not answer a client's query at once because it had applied only through {@code applied}, below the
 * index {@code seen} the client had seen (ADR-0036; Ongaro 2014, §6.4.1, p. 75: "it would not service the request
 * (yet)"). A {@link ReadMode#SERIALIZABLE} query then waits at the server until it has applied that far; a
 * {@link ReadMode#LOCAL} or {@link ReadMode#LEASE} one at a leader is served by ReadIndex instead (ADR-0018).
 */
public record QueryHeld(NodeId client, long sequence, ReadMode mode, long seen, long applied) implements Observation {
    public QueryHeld {
        Objects.requireNonNull(client, "client");
        Objects.requireNonNull(mode, "mode");
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        if (applied < 0 || seen <= applied) {
            throw new IllegalArgumentException("A query is held only below the index its client has seen: seen=" + seen
                    + ", applied=" + applied);
        }
        if (mode != ReadMode.SERIALIZABLE && mode != ReadMode.LOCAL && mode != ReadMode.LEASE) {
            throw new IllegalArgumentException("Only a query answered from a server's own state at once is held, not "
                    + mode.label());
        }
    }
}
