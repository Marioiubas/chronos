package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.List;

/**
 * A node's only view of the network: identity, time, neighbors, and the actions it
 * may take. Every action is allowed only during this node's own callback; it never
 * exposes the scheduler, topology, or other nodes.
 */
public interface NodeContext {
    NodeId self();

    /**
     * This node's own clock reading (ADR-0024): true time, unless a clock fault changed the
     * clock's rate. Timers count the same ticks.
     */
    SimTime now();

    /** Destinations of this node's outgoing links, ascending. */
    List<NodeId> neighbors();

    /**
     * Send a message. A missing link is recorded as sent, then dropped; an unknown
     * destination, self-send, or null body throws.
     */
    void send(NodeId destination, MessageBody body);

    /**
     * Start the named timer to fire after {@code delayTicks >= 1} of this node's ticks. Starting the same
     * name again supersedes the pending firing, which then never reaches the node.
     */
    void startTimer(String name, long delayTicks);

    /** Cancel the named timer if it is pending; otherwise nothing happens. */
    void cancelTimer(String name);

    /** A uniform value in {@code [0, bound)} from this node's own keyed stream. */
    long draw(long bound);

    /**
     * A uniform value in {@code [0, bound)} from this node's own disk stream (ADR-0038), a keyed stream apart from
     * {@link #draw}'s, for the faults of the node's own storage; a node that never calls it draws nothing from it.
     */
    long drawDisk(long bound);

    /** Record a typed fact about this node's state in the trace. */
    void observe(Observation observation);
}
