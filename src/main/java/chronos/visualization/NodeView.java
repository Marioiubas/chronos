package chronos.visualization;

import chronos.core.NodeId;
import java.util.List;
import java.util.Objects;

/**
 * What the laboratory shows about one node at one tick. {@code votedFor} and
 * {@code leader} are null when unknown; {@code applied} counts the commands this
 * incarnation's state machine has executed, those of its snapshot included. The log holds the
 * entries after {@code snapshotIndex} (ADR-0020), 0 without a snapshot, at their absolute
 * indexes.
 */
public record NodeView(NodeId id, Status status, long term, NodeId votedFor, NodeId leader,
        List<EntryView> log, long commitIndex, int applied, long snapshotIndex) {
    /**
     * A view concept, not a Raft role: it merges the role with the crash state,
     * because a crashed node is drawn the same whatever role it last had.
     */
    public enum Status {
        LEADER, CANDIDATE, PRE_CANDIDATE, FOLLOWER, DOWN
    }

    public NodeView {
        Objects.requireNonNull(id, "id");
        Objects.requireNonNull(status, "status");
        log = List.copyOf(log);
        if (term < 0 || snapshotIndex < 0 || commitIndex < snapshotIndex || commitIndex > snapshotIndex + log.size()
                || applied < 0 || applied > commitIndex) {
            throw new IllegalArgumentException(
                    "Require 0 <= applied <= commitIndex, snapshotIndex <= commitIndex <= snapshotIndex + log size, and term >= 0");
        }
    }
}
