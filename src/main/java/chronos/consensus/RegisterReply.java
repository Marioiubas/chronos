package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.MessageBody;

/**
 * A server's answer to a {@link RegisterClient} (ADR-0023; Ongaro 2014, Figure 6.1). The leader
 * that appended the registration answers once it applies, with the {@code session} it opened: the
 * entry's index, and itself as {@code leaderHint}. Anyone else refuses with session 0 and the
 * leader it knows, or null.
 */
public record RegisterReply(long sequence, long session, NodeId leaderHint) implements MessageBody {
    public RegisterReply {
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        if (session < 0) {
            throw new IllegalArgumentException("A session is the index that registered it, or 0 for a refusal");
        }
        if (session > 0 && leaderHint == null) {
            throw new IllegalArgumentException("A registration is answered by its leader");
        }
    }

    /** True when the registration succeeded. */
    public boolean registered() {
        return session > 0;
    }
}
