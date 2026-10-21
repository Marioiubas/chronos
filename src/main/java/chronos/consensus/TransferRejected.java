package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Observation;
import java.util.Objects;

/** A node refused to transfer its leadership to {@code target} (ADR-0019), for {@code reason}. */
public record TransferRejected(NodeId target, Reason reason) implements Observation {
    /** Why a transfer was refused. */
    public enum Reason {
        /** The node does not lead. */
        NOT_LEADER,
        /** The leader is already transferring, or changing the membership (ADR-0021). */
        BUSY,
        /** The target is the leader itself. */
        SELF,
        /** The target is a server outside the leader's membership (ADR-0021). */
        NOT_MEMBER
    }

    public TransferRejected {
        Objects.requireNonNull(target, "target");
        Objects.requireNonNull(reason, "reason");
    }
}
