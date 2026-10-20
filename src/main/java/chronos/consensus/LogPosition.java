package chronos.consensus;

import java.util.List;

/**
 * Index and term of a log's last entry. Indexes start at 1, so an empty log is
 * {@code (0, 0)}. Used for the vote rule that protects committed entries.
 */
public record LogPosition(long index, long term) {
    public static final LogPosition EMPTY = new LogPosition(0, 0);

    public LogPosition {
        if (index < 0 || term < 0) {
            throw new IllegalArgumentException("Log index and term must be non-negative");
        }
        if ((index == 0) != (term == 0)) {
            throw new IllegalArgumentException("Only an empty log has index 0 and term 0");
        }
    }

    /** Position of the last entry of {@code log}, or {@link #EMPTY}. */
    public static LogPosition lastOf(List<LogEntry> log) {
        return log.isEmpty() ? EMPTY : new LogPosition(log.size(), log.get(log.size() - 1).term());
    }

    /**
     * Raft section 5.4.1: the log whose last entry has the later term is more up to
     * date; with equal last terms, the longer log is. Equal logs count as up to date.
     */
    public boolean isAtLeastAsUpToDateAs(LogPosition other) {
        if (term != other.term) {
            return term > other.term;
        }
        return index >= other.index;
    }
}
