package chronos.visualization;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.List;
import java.util.Objects;
import java.util.TreeSet;
import java.util.stream.Collectors;

/**
 * One control a lab user applied at tick {@link #at()} (ADR-0010). Sealed: a script can
 * contain exactly these, and every consumer's {@code switch} is checked for completeness.
 */
public sealed interface LabAction {
    SimTime at();

    /** The script line for this action, for example {@code t=50 partition n1,n2}. */
    String line();

    record Crash(SimTime at, NodeId node) implements LabAction {
        public Crash {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
        }

        @Override
        public String line() {
            return "t=" + at.ticks() + " crash " + node;
        }
    }

    record Recover(SimTime at, NodeId node) implements LabAction {
        public Recover {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
        }

        @Override
        public String line() {
            return "t=" + at.ticks() + " recover " + node;
        }
    }

    /** Separates {@code side} (kept sorted and distinct) from every other node. */
    record Partition(SimTime at, List<NodeId> side) implements LabAction {
        public Partition {
            Objects.requireNonNull(at, "at");
            side = List.copyOf(new TreeSet<>(side));
            if (side.isEmpty()) {
                throw new IllegalArgumentException("A partition side must not be empty");
            }
        }

        @Override
        public String line() {
            return "t=" + at.ticks() + " partition "
                    + side.stream().map(NodeId::toString).collect(Collectors.joining(","));
        }
    }

    record Heal(SimTime at) implements LabAction {
        public Heal {
            Objects.requireNonNull(at, "at");
        }

        @Override
        public String line() {
            return "t=" + at.ticks() + " heal";
        }
    }

    /** A client command handed to {@code node}; the text has no surrounding whitespace or line breaks. */
    record Command(SimTime at, NodeId node, String command) implements LabAction {
        public Command {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
            Objects.requireNonNull(command, "command");
            if (command.isEmpty() || !command.equals(command.strip()) || command.contains("\n")
                    || command.contains("\r")) {
                throw new IllegalArgumentException("A command is non-empty text without surrounding whitespace or line breaks");
            }
        }

        @Override
        public String line() {
            return "t=" + at.ticks() + " command " + node + " " + command;
        }
    }

    /** {@code node} is asked to transfer its leadership to {@code target} (ADR-0019); only a leader accepts. */
    record Transfer(SimTime at, NodeId node, NodeId target) implements LabAction {
        public Transfer {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
            Objects.requireNonNull(target, "target");
        }

        @Override
        public String line() {
            return "t=" + at.ticks() + " transfer " + node + " " + target;
        }
    }

    /**
     * {@code node} is asked to transfer its leadership to a target it chooses itself (ADR-0033); only a leader
     * accepts. The script line is {@code transfer NODE auto}.
     */
    record AutoTransfer(SimTime at, NodeId node) implements LabAction {
        public AutoTransfer {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
        }

        @Override
        public String line() {
            return "t=" + at.ticks() + " transfer " + node + " auto";
        }
    }

    /** Hands {@code AddServer(server)} to {@code node} (ADR-0026); a server that does not lead refuses it visibly. */
    record AddServer(SimTime at, NodeId node, NodeId server) implements LabAction {
        public AddServer {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
            Objects.requireNonNull(server, "server");
        }

        @Override
        public String line() {
            return "t=" + at.ticks() + " add " + node + " " + server;
        }
    }

    /** Hands {@code RemoveServer(server)} to {@code node} (ADR-0026); a server that does not lead refuses it visibly. */
    record RemoveServer(SimTime at, NodeId node, NodeId server) implements LabAction {
        public RemoveServer {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
            Objects.requireNonNull(server, "server");
        }

        @Override
        public String line() {
            return "t=" + at.ticks() + " remove " + node + " " + server;
        }
    }

    /** From now on {@code node}'s clock runs at {@code rate} parts per thousand of true time (ADR-0024). */
    record Clock(SimTime at, NodeId node, int rate) implements LabAction {
        public Clock {
            Objects.requireNonNull(at, "at");
            Objects.requireNonNull(node, "node");
            if (rate < 1 || rate > 4000) {
                throw new IllegalArgumentException("A clock rate is 1 to 4000 per thousand, not " + rate);
            }
        }

        @Override
        public String line() {
            return "t=" + at.ticks() + " clock " + node + " " + rate;
        }
    }
}
