package chronos.visualization;

import chronos.core.NodeId;
import java.util.List;
import java.util.Objects;

/**
 * What the laboratory shows about one node at one tick. {@code votedFor} and
 * {@code leader} are null when unknown; {@code applied} counts the commands this
 * incarnation's state machine has executed, those of its snapshot included. The log holds the
 * entries after {@code snapshotIndex} (ADR-0020), 0 without a snapshot, at their absolute
 * indexes. {@code clock} is the node's own clock reading and {@code rate} its rate in parts per
 * thousand; {@code leaseEnd} is the reading before which a leader holds its lease, 0 without one
 * (ADR-0024). {@code members} is the node's own membership, the latest configuration in its log,
 * in node order as {@code Membership} keeps it, empty for a spare (ADR-0026).
 */
public record NodeView(NodeId id, Status status, long term, NodeId votedFor, NodeId leader,
        List<EntryView> log, long commitIndex, int applied, long snapshotIndex, long clock, int rate, long leaseEnd,
        List<NodeId> members) {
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
        if (clock < 0 || rate < 1 || leaseEnd < 0) {
            throw new IllegalArgumentException("Require clock >= 0, rate >= 1, and leaseEnd >= 0");
        }
        members = List.copyOf(members);
    }

    /** A node whose membership is not shown (before ADR-0026). */
    public NodeView(NodeId id, Status status, long term, NodeId votedFor, NodeId leader, List<EntryView> log,
            long commitIndex, int applied, long snapshotIndex, long clock, int rate, long leaseEnd) {
        this(id, status, term, votedFor, leader, log, commitIndex, applied, snapshotIndex, clock, rate, leaseEnd,
                List.of());
    }

    /** A node whose clock reads {@code 0} at the exact rate, holding no lease. */
    public NodeView(NodeId id, Status status, long term, NodeId votedFor, NodeId leader, List<EntryView> log,
            long commitIndex, int applied, long snapshotIndex) {
        this(id, status, term, votedFor, leader, log, commitIndex, applied, snapshotIndex, 0, 1000, 0);
    }
}
