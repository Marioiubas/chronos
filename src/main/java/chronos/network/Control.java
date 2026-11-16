package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.List;
import java.util.Objects;
import java.util.TreeSet;

/**
 * One call a run's driver made on the network after the start, from outside every node callback, kept as data in the
 * order it was made (ADR-0039, {@link SimulatedNetwork#controls()}). A {@link Run} ran every event up to a tick. Every
 * other control was <em>given</em> when it was made, at the tick of the latest run (tick 0 before any run), and takes
 * effect at its own tick {@link #at()}, never earlier: the scheduler puts it behind every event already queued for that
 * tick and ahead of every event queued later (ADR-0001). The trace shows when a control took effect; only the order of
 * the calls shows when it was given. Sealed: a run file has a line for each kind, and a later kind must get one.
 */
public sealed interface Control {
    /** The tick the control takes effect, or, for a {@link Run}, the tick the network ran to. */
    SimTime at();

    /** The driver ran every event up to tick {@code at} ({@link SimulatedNetwork#runUntil}); consecutive runs merge. */
    record Run(SimTime at) implements Control {
        public Run {
            Objects.requireNonNull(at, "at");
        }
    }

    /** {@link SimulatedNetwork#scheduleCrash}. */
    record Crash(SimTime at, NodeId node) implements Control {
        public Crash {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
        }
    }

    /** {@link SimulatedNetwork#scheduleRecover}. */
    record Recover(SimTime at, NodeId node) implements Control {
        public Recover {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
        }
    }

    /** {@link SimulatedNetwork#schedulePartition}; the side kept sorted and distinct, as the network keeps it. */
    record Partition(SimTime at, List<NodeId> side) implements Control {
        public Partition {
            Objects.requireNonNull(at, "at");
            side = List.copyOf(new TreeSet<>(side));
        }
    }

    /** {@link SimulatedNetwork#scheduleHeal}. */
    record Heal(SimTime at) implements Control {
        public Heal {
            Objects.requireNonNull(at, "at");
        }
    }

    /** {@link SimulatedNetwork#scheduleClockRate}: a rate in parts per thousand of true time. */
    record Clock(SimTime at, NodeId node, int rate) implements Control {
        public Clock {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
            NodeClock.requireRate(rate);
        }
    }

    /** {@link SimulatedNetwork#scheduleInput}: what a client handed the node, an immutable value. */
    record Input(SimTime at, NodeId node, MessageBody body) implements Control {
        public Input {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
            Objects.requireNonNull(body, "body");
        }
    }
}
