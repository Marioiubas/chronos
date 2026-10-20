package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Observation;
import java.util.Objects;

/** A non-leader refused a client command; {@code leaderHint} is the leader it knows, or null. */
public record CommandRejected(String command, NodeId leaderHint) implements Observation {
    public CommandRejected {
        Objects.requireNonNull(command, "command");
    }
}
