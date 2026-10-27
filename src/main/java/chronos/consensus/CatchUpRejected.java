package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Observation;
import java.util.Objects;

/** A server refused to catch {@code server} up (ADR-0032), for {@code reason}. */
public record CatchUpRejected(NodeId server, Reason reason) implements Observation {
    /** Why a catch-up was refused. */
    public enum Reason {
        /** The server does not lead. */
        NOT_LEADER,
        /** The server is itself, a member, or already replicated to. */
        NO_CHANGE
    }

    public CatchUpRejected {
        Objects.requireNonNull(server, "server");
        Objects.requireNonNull(reason, "reason");
    }
}
