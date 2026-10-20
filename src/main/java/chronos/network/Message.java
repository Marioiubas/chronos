package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.Objects;

/** Immutable message envelope; the network assigns ids 1, 2, 3, ... in send order. */
public record Message(long id, NodeId source, NodeId destination, SimTime sentAt, MessageBody body) {
    public Message {
        if (id < 1) {
            throw new IllegalArgumentException("Message ids start at 1");
        }
        Objects.requireNonNull(source, "source");
        Objects.requireNonNull(destination, "destination");
        Objects.requireNonNull(sentAt, "sentAt");
        Objects.requireNonNull(body, "body");
        if (source.equals(destination)) {
            throw new IllegalArgumentException("A node cannot send a message to itself");
        }
    }
}
