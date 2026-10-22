package chronos.visualization;

import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import java.util.List;
import java.util.Objects;

/**
 * What the laboratory shows about one client at one tick (ADR-0022): its read mode, its home
 * server for follower reads (null otherwise), its window, and every operation handed to it so
 * far, in order, with what became of it.
 */
public record ClientView(NodeId id, ReadMode reads, NodeId home, int window, List<Operation> operations) {
    /** What became of an operation: a view concept, merging the client's outcome with a read's answer. */
    public enum Status {
        WAITING, OUTSTANDING, DONE, ABANDONED
    }

    /** One operation ({@code x=1}, or {@code ?x} to read), its status, and a completed read's answer, else null. */
    public record Operation(String text, Status status, String answer) {
        public Operation {
            Objects.requireNonNull(text, "text");
            Objects.requireNonNull(status, "status");
            if (answer != null && (status != Status.DONE || !text.startsWith("?"))) {
                throw new IllegalArgumentException("Only a completed read has an answer");
            }
        }
    }

    public ClientView {
        Objects.requireNonNull(id, "id");
        Objects.requireNonNull(reads, "reads");
        operations = List.copyOf(operations);
        if (window < 1 || (reads == ReadMode.FOLLOWER) != (home != null)) {
            throw new IllegalArgumentException("A client has a window of at least 1, and a home exactly for follower reads");
        }
    }

    /** How many operations ended, completed or abandoned. */
    public long finished() {
        return operations.stream().filter(operation -> operation.status() == Status.DONE
                || operation.status() == Status.ABANDONED).count();
    }
}
