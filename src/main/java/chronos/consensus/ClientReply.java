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
 *
 * <p>{@code index} (ADR-0036) is the log index of the entry whose application the success answers, for a request
 * that carried the index its client had seen ({@link ClientRequest#seen()}): the client has then seen that index.
 * For a copy ignored as a duplicate (ADR-0016) it is that copy's index, above the first execution. 0 otherwise, and
 * then the reply prints exactly as before.
 */
public record ClientReply(long sequence, boolean applied, NodeId leaderHint, boolean expired, long index)
        implements MessageBody {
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
        if (index < 0 || (index > 0 && !applied)) {
            throw new IllegalArgumentException("Only a success names the index it ran at (ADR-0036), not " + index);
        }
    }

    /** An answer that names no index. */
    public ClientReply(long sequence, boolean applied, NodeId leaderHint, boolean expired) {
        this(sequence, applied, leaderHint, expired, 0);
    }

    /** An answer that says nothing about sessions. */
    public ClientReply(long sequence, boolean applied, NodeId leaderHint) {
        this(sequence, applied, leaderHint, false);
    }

    /** The answer of a leader that found no record of the request's session. */
    public static ClientReply sessionExpired(long sequence, NodeId leader) {
        return new ClientReply(sequence, false, leader, true);
    }

    /** ADR-0036: the success of {@code leader}, which applied the request's entry at {@code index}; 0 names none. */
    public static ClientReply success(long sequence, NodeId leader, long index) {
        return new ClientReply(sequence, true, leader, false, index);
    }

    @Override
    public String toString() {
        return "ClientReply[sequence=" + sequence + ", applied=" + applied + ", leaderHint=" + leaderHint
                + (index > 0 ? ", index=" + index : "") + (expired ? ", expired=true" : "") + "]";
    }
}
