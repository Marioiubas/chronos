package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Observation;
import java.util.Objects;

/** The leader of {@code term} began replicating to {@code server} as a learner, ahead of any change (ADR-0032). */
public record CatchUpStarted(long term, NodeId server) implements Observation {
    public CatchUpStarted {
        if (term < 1) {
            throw new IllegalArgumentException("Only a leader of a term >= 1 catches a server up");
        }
        Objects.requireNonNull(server, "server");
    }
}
