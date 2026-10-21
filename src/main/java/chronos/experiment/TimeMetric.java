package chronos.experiment;

import java.util.Locale;

/**
 * Whole-number measurements of how a run unfolded over time (ADR-0014), computed from
 * its {@link Timeline} at every tick. A value is missing only where a metric says so.
 */
public enum TimeMetric {
    /** Ticks without an available leader, from the first available tick to the end; missing if never available. */
    UNAVAILABLE_TICKS,
    /** Ticks in which some up node believes it leads but is not an available leader. */
    STALE_TICKS,
    /** First tick from which the same leader (node and term) stays available to the end; missing if none is at the end. */
    SETTLED_TICK;

    /** The CSV column, for example {@code settled_tick}. */
    public String column() {
        return name().toLowerCase(Locale.ROOT);
    }
}
