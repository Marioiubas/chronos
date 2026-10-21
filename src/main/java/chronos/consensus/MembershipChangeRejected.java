package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/** A server refused a membership change (ADR-0021), for {@code reason}. */
public record MembershipChangeRejected(MembershipChange change, Reason reason) implements Observation {
    /** Why a change was refused. */
    public enum Reason {
        /** The server does not lead. */
        NOT_LEADER,
        /** A change or a leadership transfer is in progress, or the leader is not in its own membership. */
        BUSY,
        /** Adding a member or removing a non-member. */
        NO_CHANGE,
        /** Removing the only member, which would leave no majority to commit anything. */
        LAST_MEMBER
    }

    public MembershipChangeRejected {
        Objects.requireNonNull(change, "change");
        Objects.requireNonNull(reason, "reason");
    }
}
