package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.MessageBody;

/**
 * A server's answer to a {@link ClientRequest} (ADR-0016). {@code applied} is true when the
 * leader that appended the request applied it, and then {@code leaderHint} is that leader;
 * false from a non-leader, with the leader it knows, or null.
 */
public record ClientReply(long sequence, boolean applied, NodeId leaderHint) implements MessageBody {
    public ClientReply {
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        if (applied && leaderHint == null) {
            throw new IllegalArgumentException("An applied request is answered by its leader");
        }
    }
}
