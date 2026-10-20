package chronos.network;

/**
 * Behavior of one virtual node (a strategy the network invokes). Callbacks run
 * synchronously, one at a time, on the simulation thread. A behavior may keep
 * private state but must not share it with other nodes, and must not use wall
 * time, randomness, threads, or I/O to decide what to send.
 */
public interface NodeBehavior {
    /** Called once at tick 0, in ascending node order, before any delivery. */
    default void onStart(NodeContext context) {}

    /** Called when a message addressed to this node is delivered. */
    void onMessage(NodeContext context, Message message);
}
