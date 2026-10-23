package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.List;
import java.util.Objects;

/**
 * Immutable observation recorded by the network. Sealed: the network owns this
 * closed set, so a {@code switch} over it is checked for exhaustiveness and a new
 * event kind cannot be added without updating every consumer.
 */
public sealed interface TraceEvent {
    SimTime time();

    /** The events about one message: sent, then delivered or dropped. */
    sealed interface MessageEvent extends TraceEvent {
        Message message();
    }

    /** A node handed the message to the network. */
    record Sent(SimTime time, Message message) implements MessageEvent {
        public Sent {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(message, "message");
        }
    }

    /** The network delivered the message to its destination's behavior. */
    record Delivered(SimTime time, Message message) implements MessageEvent {
        public Delivered {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(message, "message");
        }
    }

    /** The network discarded the message: no link, a seeded loss, or a crashed destination. */
    record Dropped(SimTime time, Message message, DropReason reason) implements MessageEvent {
        public Dropped {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(message, "message");
            Objects.requireNonNull(reason, "reason");
        }
    }

    /** A node's current (not superseded) timer fired; stale firings are not recorded. */
    record TimerFired(SimTime time, NodeId node, String timer) implements TraceEvent {
        public TimerFired {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(node, "node");
            Objects.requireNonNull(timer, "timer");
        }
    }

    /** A node reported a typed fact about its own state. */
    record Observed(SimTime time, NodeId node, Observation observation) implements TraceEvent {
        public Observed {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(node, "node");
            Objects.requireNonNull(observation, "observation");
        }
    }

    /** Scenario control changed which nodes are up, which can reach each other, or how fast a clock runs. */
    sealed interface FaultEvent extends TraceEvent {}

    /** The node stopped; it does nothing until a recovery. */
    record Crashed(SimTime time, NodeId node) implements FaultEvent {
        public Crashed {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(node, "node");
        }
    }

    /** The crashed node restarted with its durable state (ADR-0009). */
    record Recovered(SimTime time, NodeId node) implements FaultEvent {
        public Recovered {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(node, "node");
        }
    }

    /** From now on, {@code side} and {@code rest} cannot reach each other in either direction. */
    record Partitioned(SimTime time, List<NodeId> side, List<NodeId> rest) implements FaultEvent {
        public Partitioned {
            Objects.requireNonNull(time, "time");
            side = List.copyOf(side);
            rest = List.copyOf(rest);
        }
    }

    /** Every node can reach every linked node again. */
    record Healed(SimTime time) implements FaultEvent {
        public Healed {
            Objects.requireNonNull(time, "time");
        }
    }

    /** From now on the node's clock runs at {@code rate} parts per thousand of true time (ADR-0024). */
    record ClockChanged(SimTime time, NodeId node, int rate) implements FaultEvent {
        public ClockChanged {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(node, "node");
            NodeClock.requireRate(rate);
        }
    }

    /** A client handed the node an input; {@code delivered} is false if the node was down. */
    record Input(SimTime time, NodeId node, MessageBody input, boolean delivered) implements TraceEvent {
        public Input {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(node, "node");
            Objects.requireNonNull(input, "input");
        }
    }
}
