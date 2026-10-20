package chronos.network;

import chronos.core.NodeId;
import java.util.List;
import java.util.Objects;

/** Directed link with a fixed latency of at least one tick, so delivery follows sending. */
public record Link(NodeId from, NodeId to, long latencyTicks) {
    public Link {
        Objects.requireNonNull(from, "from");
        Objects.requireNonNull(to, "to");
        if (from.equals(to)) {
            throw new IllegalArgumentException("A link must join two different nodes");
        }
        if (latencyTicks < 1) {
            throw new IllegalArgumentException("Link latency must be at least one tick");
        }
    }

    /** One link in each direction with the same latency. */
    public static List<Link> bidirectional(NodeId first, NodeId second, long latencyTicks) {
        return List.of(new Link(first, second, latencyTicks), new Link(second, first, latencyTicks));
    }
}
