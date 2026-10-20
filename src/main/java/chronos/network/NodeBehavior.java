package chronos.network;

/**
 * Behavior of one virtual node (a strategy the network invokes). Callbacks run
 * synchronously, one at a time, on the simulation thread. A behavior may keep
 * private state but must not share it with other nodes, and must not use wall
 * time, ambient randomness, threads, or I/O; it uses its {@link NodeContext} instead.
 */
public interface NodeBehavior {
    /** Called once at tick 0, in ascending node order, before any delivery. */
    default void onStart(NodeContext context) {}

    /** Called when a message addressed to this node is delivered. */
    void onMessage(NodeContext context, Message message);

    /** Called when this node's current timer with the given name fires. */
    default void onTimer(NodeContext context, String timer) {}

    /**
     * Called when the crashed node restarts (ADR-0009). Durable fields survive; this
     * method must reset every volatile field. The default simply starts again.
     */
    default void onRecover(NodeContext context) {
        onStart(context);
    }

    /** Called with a client's input; behaviors that accept no input keep this default. */
    default void onInput(NodeContext context, MessageBody input) {
        throw new UnsupportedOperationException(context.self() + " accepts no client input: " + input);
    }
}
