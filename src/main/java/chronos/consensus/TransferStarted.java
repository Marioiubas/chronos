package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Observation;
import java.util.Objects;

/** The leader of {@code term} began transferring its leadership to {@code target} (ADR-0019). */
public record TransferStarted(long term, NodeId target) implements Observation {
    public TransferStarted {
        if (term < 1) {
            throw new IllegalArgumentException("Leaders exist only in terms >= 1");
        }
        Objects.requireNonNull(target, "target");
    }
}
