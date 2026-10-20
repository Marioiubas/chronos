package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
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

    /** Scenario control stopped the node for good (crash-stop). */
    record Crashed(SimTime time, NodeId node) implements TraceEvent {
        public Crashed {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(node, "node");
        }
    }
}
