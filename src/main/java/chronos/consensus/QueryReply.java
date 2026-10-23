package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.MessageBody;

/**
 * A server's answer to a {@link ClientQuery} (ADR-0018). When {@code answered}, {@code value}
 * is the key's value (null if never set) in the answering server's state machine at applied
 * index {@code index}, and {@code leaderHint} is the leader: the server itself, or for a
 * follower read (ADR-0022) the follower's leader, or null if it knows none now. Otherwise the
 * server refused, with the leader it knows, or null, and {@code value} is null and {@code index} 0.
 * {@code lease} marks an answer a leader gave under its lease, without a round (ADR-0024).
 */
public record QueryReply(long sequence, boolean answered, String value, long index, NodeId leaderHint, boolean lease)
        implements MessageBody {
    public QueryReply {
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        if (index < 0) {
            throw new IllegalArgumentException("Applied indexes are non-negative");
        }
        if (!answered && (value != null || index != 0 || lease)) {
            throw new IllegalArgumentException("A refusal carries no value, index 0, and no lease");
        }
    }

    /** Without a lease. */
    public QueryReply(long sequence, boolean answered, String value, long index, NodeId leaderHint) {
        this(sequence, answered, value, index, leaderHint, false);
    }

    /** An answer: the key's value (or null) at applied index {@code index}, with the leader, or null if unknown. */
    public static QueryReply answer(long sequence, String value, long index, NodeId leader) {
        return new QueryReply(sequence, true, value, index, leader);
    }

    /** An answer a leader gave under its lease (ADR-0024). */
    public static QueryReply answerUnderLease(long sequence, String value, long index, NodeId leader) {
        return new QueryReply(sequence, true, value, index, leader, true);
    }

    /** A refusal, with the leader the server knows, or null. */
    public static QueryReply refused(long sequence, NodeId leaderHint) {
        return new QueryReply(sequence, false, null, 0, leaderHint);
    }

    /** As a record prints, with {@code lease} only when set. */
    @Override
    public String toString() {
        return "QueryReply[sequence=" + sequence + ", answered=" + answered + ", value=" + value + ", index=" + index
                + ", leaderHint=" + leaderHint + (lease ? ", lease=true" : "") + "]";
    }
}
