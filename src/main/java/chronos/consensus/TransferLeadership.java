package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.MessageBody;
import java.util.Objects;

/**
 * A request, handed to a node as scenario input (ADR-0019), to transfer its leadership to
 * {@code target}. Only a leader that is not already transferring accepts it, and only for
 * another member.
 */
public record TransferLeadership(NodeId target) implements MessageBody {
    public TransferLeadership {
        Objects.requireNonNull(target, "target");
    }
}
