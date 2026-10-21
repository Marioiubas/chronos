package chronos.consensus;

import chronos.core.NodeId;
import java.util.Objects;

/**
 * Which client request a log entry came from (ADR-0016): the client's node and the
 * sequence number it gave the request. Printed as {@code n6#3}.
 */
public record RequestId(NodeId client, long sequence) implements Comparable<RequestId> {
    public RequestId {
        Objects.requireNonNull(client, "client");
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
    }

    @Override
    public int compareTo(RequestId other) {
        int byClient = client.compareTo(other.client);
        return byClient != 0 ? byClient : Long.compare(sequence, other.sequence);
    }

    @Override
    public String toString() {
        return client + "#" + sequence;
    }
}
