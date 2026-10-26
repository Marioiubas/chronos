package chronos.experiment;

import java.util.Locale;

/**
 * What a {@link Timeline} records at the end of every tick (ADR-0014), each a whole
 * number. "Up" means not crashed; "side" means a side of the current partition, or the
 * whole cluster when there is none.
 */
public enum Series {
    /**
     * 1 when an up leader could commit now: the up nodes on its side, counting itself,
     * are a majority of all members, and none of them has a higher term.
     */
    AVAILABLE,
    /** Up nodes that believe they lead; more than {@link #AVAILABLE} means a stale leader. */
    LEADERS,
    /** The highest term any node has reached so far; it ends at {@code final_term}. */
    TERM,
    /** The highest applied index minus the lowest among up nodes; 0 when they agree. */
    APPLIED_SPREAD,
    /**
     * 1 when the {@link #AVAILABLE} leader has heard, within the last minimum election timeout,
     * from members that with itself are a majority of its membership: replies and granted votes
     * delivered in its term (ADR-0025). Message loss lowers it; {@link #AVAILABLE} sees only partitions.
     */
    CONFIRMED,
    /**
     * 1 when the {@link #AVAILABLE} leader has, within the last minimum election timeout and in its current
     * term, committed a client command: applied an entry that is not a no-op, a configuration entry, a
     * registration, or a keep-alive (ADR-0031). A leader applies an entry of its term exactly when it commits
     * it, so without client load this is always 0.
     */
    COMMITTING;

    /** The CSV value and plan name, for example {@code applied_spread}. */
    public String column() {
        return name().toLowerCase(Locale.ROOT);
    }

    /** The series with this name. */
    public static Series parse(String column) {
        for (Series series : values()) {
            if (series.column().equals(column)) {
                return series;
            }
        }
        throw new IllegalArgumentException("Unknown series " + column);
    }
}
