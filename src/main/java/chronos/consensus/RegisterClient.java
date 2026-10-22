package chronos.consensus;

import chronos.network.MessageBody;

/**
 * A client asks to register (ADR-0023; Ongaro 2014, Figure 6.1). Figure 6.1's RPC takes no
 * arguments; {@code sequence} only tells this attempt's answer from another's. A leader appends a
 * {@link RaftNode#REGISTER} entry; when it applies, every server opens a session for the client
 * whose identifier is the entry's index.
 */
public record RegisterClient(long sequence) implements MessageBody {
    public RegisterClient {
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
    }
}
