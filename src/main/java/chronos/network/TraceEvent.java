package chronos.network;

import chronos.core.SimTime;
import java.util.Objects;

/**
 * Immutable observation recorded by the network. Sealed: the network owns this
 * closed set, so a {@code switch} over it is checked for exhaustiveness and a new
 * event kind cannot be added without updating every consumer.
 */
public sealed interface TraceEvent {
    SimTime time();

    Message message();

    /** A node handed the message to the network. */
    record Sent(SimTime time, Message message) implements TraceEvent {
        public Sent {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(message, "message");
        }
    }

    /** The network delivered the message to its destination's behavior. */
    record Delivered(SimTime time, Message message) implements TraceEvent {
        public Delivered {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(message, "message");
        }
    }

    /** The network discarded the message: no link joins the endpoints, or a seeded loss. */
    record Dropped(SimTime time, Message message, DropReason reason) implements TraceEvent {
        public Dropped {
            Objects.requireNonNull(time, "time");
            Objects.requireNonNull(message, "message");
            Objects.requireNonNull(reason, "reason");
        }
    }
}
