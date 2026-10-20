package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.List;

/**
 * A node's only view of the network: its identity, the time, its neighbors, and
 * a way to send. It never exposes the scheduler, topology, or other nodes.
 */
public interface NodeContext {
    NodeId self();

    SimTime now();

    /** Destinations of this node's outgoing links, ascending. */
    List<NodeId> neighbors();

    /**
     * Send a message. Allowed only during this node's own callback. A missing link
     * is recorded as sent then dropped; an unknown destination, self-send, or null
     * body throws.
     */
    void send(NodeId destination, MessageBody body);
}
