package chronos.visualization;

import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import java.util.List;
import java.util.Objects;

/**
 * What the laboratory shows about one client at one tick (ADR-0022): its read mode, its home
 * server for follower reads and, since ADR-0035, serializable ones (null otherwise), its window, and every
 * operation handed to it so
 * far, in order, with what became of it. Since ADR-0023 also whether it registers, its session
 * now (0 for none), and whether it stopped after its session expired.
 */
public record ClientView(NodeId id, ReadMode reads, NodeId home, int window, List<Operation> operations,
        boolean registers, long session, boolean stopped) {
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
        if (window < 1 || reads.readsAtHome() != (home != null)) {
            throw new IllegalArgumentException("A client has a window of at least 1, and a home exactly for follower"
                    + " and serializable reads");
        }
        if (session < 0 || (!registers && (session != 0 || stopped)) || (stopped && session != 0)) {
            throw new IllegalArgumentException("Only a registering client has a session, and none once it stopped");
        }
    }

    /** A client that never registers (ADR-0022). */
    public ClientView(NodeId id, ReadMode reads, NodeId home, int window, List<Operation> operations) {
        this(id, reads, home, window, operations, false, 0, false);
    }

    /** The session as the laboratory shows it: {@code -} without registration, else its number, {@code none}, or {@code expired}. */
    public String sessionText() {
        return !registers ? "-" : stopped ? "expired" : session == 0 ? "none" : Long.toString(session);
    }

    /** How many operations ended, completed or abandoned. */
    public long finished() {
        return operations.stream().filter(operation -> operation.status() == Status.DONE
                || operation.status() == Status.ABANDONED).count();
    }
}
