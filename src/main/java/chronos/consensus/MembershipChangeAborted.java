package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/** The leader of {@code term} gave up a membership change it had started (ADR-0021), for {@code reason}. */
public record MembershipChangeAborted(long term, MembershipChange change, Reason reason) implements Observation {
    /** Why a change was given up. */
    public enum Reason {
        /** The new server made no progress for an election timeout, or did not catch up in the allowed rounds. */
        TIMEOUT,
        /** The leader stopped leading before the change committed. */
        LEADERSHIP_LOST
    }

    public MembershipChangeAborted {
        if (term < 1) {
            throw new IllegalArgumentException("Only a leader of a term >= 1 changes the membership");
        }
        Objects.requireNonNull(change, "change");
        Objects.requireNonNull(reason, "reason");
    }
}
