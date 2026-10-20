package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Observation;
import java.util.Objects;

/**
 * Snapshot a Raft node reports whenever its term, role, vote, or known leader changes.
 * {@code votedFor} and {@code leader} are null when there is none in this term.
 */
public record RaftState(long term, Role role, NodeId votedFor, NodeId leader) implements Observation {
    public RaftState {
        if (term < 0) {
            throw new IllegalArgumentException("Terms are non-negative");
        }
        Objects.requireNonNull(role, "role");
    }
}
