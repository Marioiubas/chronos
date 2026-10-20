package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.simulation.DeterministicScheduler;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.OptionalLong;
import java.util.TreeMap;
import java.util.function.Function;

/**
 * Fixed-membership virtual network driven by one deterministic scheduler, which it
 * owns by composition. Nodes communicate only through {@link NodeContext#send}.
 * Each send on an existing link is delivered exactly once at {@code sentAt + latency};
 * same-tick arrivals follow send order. A send on a missing link is recorded as
 * sent, then dropped. A callback failure freezes the run, as in the scheduler.
 *
 * <p>Not thread-safe. Traces are reproducible when behaviors are deterministic.
 */
public final class SimulatedNetwork {
    private final DeterministicScheduler scheduler = new DeterministicScheduler();
    private final Topology topology;
    private final TreeMap<NodeId, Node> nodes = new TreeMap<>();
    private final List<TraceEvent> trace = new ArrayList<>();
    private long nextMessageId = 1;
    private boolean started;
    private NodeId activeNode;

    /** Creates one behavior per topology node, in ascending order; instances must be distinct. */
    public SimulatedNetwork(Topology topology, Function<NodeId, NodeBehavior> behaviors) {
        this.topology = Objects.requireNonNull(topology, "topology");
        Objects.requireNonNull(behaviors, "behaviors");
        for (NodeId id : topology.nodes()) {
            NodeBehavior behavior = Objects.requireNonNull(behaviors.apply(id), "behavior for " + id);
            for (Node existing : nodes.values()) {
                if (existing.behavior() == behavior) {
                    throw new IllegalArgumentException("Nodes must not share a behavior instance: " + id);
                }
            }
            nodes.put(id, new Node(behavior, new Context(id)));
        }
    }

    /** Schedules every node's {@code onStart} at tick 0 in ascending node order; call once. */
    public void start() {
        if (started) {
            throw new IllegalStateException("Network already started");
        }
        started = true;
        nodes.forEach((id, node) -> scheduler.scheduleAt(SimTime.ZERO,
                clock -> runAs(id, () -> node.behavior().onStart(node.context()))));
    }

    /** Runs starts and deliveries until idle, under the scheduler's event-budget contract. */
    public long runUntilIdle(long maxEvents) {
        if (!started) {
            throw new IllegalStateException("Start the network before running it");
        }
        return scheduler.runUntilIdle(maxEvents);
    }

    public SimTime now() {
        return scheduler.now();
    }

    /** True after a node callback failed; the run cannot continue. */
    public boolean failed() {
        return scheduler.failed();
    }

    public Topology topology() {
        return topology;
    }

    /** Immutable snapshot of every observation so far, in recording order. */
    public List<TraceEvent> trace() {
        return List.copyOf(trace);
    }

    private void runAs(NodeId id, Runnable callback) {
        activeNode = id;
        try {
            callback.run();
        } finally {
            activeNode = null;
        }
    }

    private void send(NodeId source, NodeId destination, MessageBody body) {
        if (!source.equals(activeNode)) {
            throw new IllegalStateException(source + " may send only during its own callback");
        }
        Objects.requireNonNull(destination, "destination");
        if (!topology.contains(destination)) {
            throw new IllegalArgumentException("Unknown destination " + destination);
        }
        SimTime now = scheduler.now();
        var message = new Message(nextMessageId, source, destination, now, body);
        nextMessageId = Math.incrementExact(nextMessageId);
        trace.add(new TraceEvent.Sent(now, message));
        OptionalLong latency = topology.latency(source, destination);
        if (latency.isEmpty()) {
            trace.add(new TraceEvent.Dropped(now, message));
            return;
        }
        scheduler.scheduleAt(now.plus(latency.getAsLong()), clock -> deliver(message));
    }

    private void deliver(Message message) {
        trace.add(new TraceEvent.Delivered(scheduler.now(), message));
        Node node = nodes.get(message.destination());
        runAs(message.destination(), () -> node.behavior().onMessage(node.context(), message));
    }

    private record Node(NodeBehavior behavior, NodeContext context) {}

    /** One per node; it can act only for its own node and only during that node's callback. */
    private final class Context implements NodeContext {
        private final NodeId self;
        private final List<NodeId> neighbors;

        private Context(NodeId self) {
            this.self = self;
            this.neighbors = topology.neighbors(self);
        }

        @Override
        public NodeId self() {
            return self;
        }

        @Override
        public SimTime now() {
            return scheduler.now();
        }

        @Override
        public List<NodeId> neighbors() {
            return neighbors;
        }

        @Override
        public void send(NodeId destination, MessageBody body) {
            SimulatedNetwork.this.send(self, destination, body);
        }
    }
}
