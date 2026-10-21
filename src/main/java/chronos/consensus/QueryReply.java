package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.MessageBody;

/**
 * A server's answer to a {@link ClientQuery} (ADR-0018). When {@code answered}, {@code value}
 * is the key's value (null if never set) in the leader's state machine at applied index
 * {@code index}, and {@code leaderHint} is that leader. Otherwise the server refused, with the
 * leader it knows, or null, and {@code value} is null and {@code index} 0.
 */
public record QueryReply(long sequence, boolean answered, String value, long index, NodeId leaderHint)
        implements MessageBody {
    public QueryReply {
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        if (index < 0) {
            throw new IllegalArgumentException("Applied indexes are non-negative");
        }
        if (answered && leaderHint == null) {
            throw new IllegalArgumentException("An answered query is answered by its leader");
        }
        if (!answered && (value != null || index != 0)) {
            throw new IllegalArgumentException("A refusal carries no value and index 0");
        }
    }

    /** The leader's answer: the key's value (or null) at applied index {@code index}. */
    public static QueryReply answer(long sequence, String value, long index, NodeId leader) {
        return new QueryReply(sequence, true, value, index, leader);
    }

    /** A refusal, with the leader the server knows, or null. */
    public static QueryReply refused(long sequence, NodeId leaderHint) {
        return new QueryReply(sequence, false, null, 0, leaderHint);
    }
}
