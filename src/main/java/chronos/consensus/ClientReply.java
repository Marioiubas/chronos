package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.MessageBody;

/**
 * A server's answer to a {@link ClientRequest} (ADR-0016). {@code applied} is true when the
 * leader that appended the request applied it, and then {@code leaderHint} is that leader;
 * false from a non-leader, with the leader it knows, or null.
 *
 * <p>{@code expired} (ADR-0023) is Figure 6.1's {@code SESSION_EXPIRED}: the leader that appended
 * the request found no record of its session when the entry applied, so it did not run. Printed
 * only when set.
 */
public record ClientReply(long sequence, boolean applied, NodeId leaderHint, boolean expired) implements MessageBody {
    public ClientReply {
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        if ((applied || expired) && leaderHint == null) {
            throw new IllegalArgumentException("An applied or expired request is answered by its leader");
        }
        if (applied && expired) {
            throw new IllegalArgumentException("A request in an expired session is not applied");
        }
    }

    /** An answer that says nothing about sessions. */
    public ClientReply(long sequence, boolean applied, NodeId leaderHint) {
        this(sequence, applied, leaderHint, false);
    }

    /** The answer of a leader that found no record of the request's session. */
    public static ClientReply sessionExpired(long sequence, NodeId leader) {
        return new ClientReply(sequence, false, leader, true);
    }

    @Override
    public String toString() {
        return "ClientReply[sequence=" + sequence + ", applied=" + applied + ", leaderHint=" + leaderHint
                + (expired ? ", expired=true" : "") + "]";
    }
}
