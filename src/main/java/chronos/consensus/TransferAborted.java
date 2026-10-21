package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Observation;
import java.util.Objects;

/**
 * The leader of {@code term} gave up transferring to {@code target} after the minimum
 * election timeout, and accepts client operations again (ADR-0019).
 */
public record TransferAborted(long term, NodeId target) implements Observation {
    public TransferAborted {
        if (term < 1) {
            throw new IllegalArgumentException("Leaders exist only in terms >= 1");
        }
        Objects.requireNonNull(target, "target");
    }
}
