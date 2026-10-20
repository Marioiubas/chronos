package chronos.visualization;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.Objects;

/**
 * A message in flight: sent, not yet delivered or dropped. {@code progress} is elapsed
 * ticks over the link latency, clamped to [0, 1]; with jitter the message may still be
 * travelling at 1.
 */
public record MessageView(long id, NodeId source, NodeId destination, String kind, SimTime sentAt,
        double progress) {
    public MessageView {
        Objects.requireNonNull(source, "source");
        Objects.requireNonNull(destination, "destination");
        Objects.requireNonNull(kind, "kind");
        Objects.requireNonNull(sentAt, "sentAt");
        if (!(progress >= 0 && progress <= 1)) {
            throw new IllegalArgumentException("Progress must be within [0, 1]");
        }
    }
}
