package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/** A node refused an {@link AutoTransfer} (ADR-0033), for {@code reason}; no target was chosen. */
public record AutoTransferRejected(Reason reason) implements Observation {
    /** Why an automatic transfer was refused. */
    public enum Reason {
        /** The node does not lead. */
        NOT_LEADER,
        /** The leader is transferring already, or changing the membership (as for a named transfer). */
        BUSY,
        /** No other member was heard from within the minimum election timeout. */
        NO_TARGET
    }

    public AutoTransferRejected {
        Objects.requireNonNull(reason, "reason");
    }
}
