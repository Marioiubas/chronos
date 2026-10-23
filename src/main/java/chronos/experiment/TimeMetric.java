package chronos.experiment;

import java.util.Arrays;
import java.util.Collection;
import java.util.List;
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
    SETTLED_TICK,
    /**
     * Ticks without a {@link Series#CONFIRMED} leader, from the first confirmed tick to the end; missing if
     * never confirmed (ADR-0025). Reported only by plans with {@code series confirmed}.
     */
    UNCONFIRMED_TICKS;

    /** The time metrics a plan with these series reports: {@link #UNCONFIRMED_TICKS} only with {@code confirmed}. */
    public static List<TimeMetric> reported(Collection<Series> series) {
        return Arrays.stream(values()).filter(metric -> metric != UNCONFIRMED_TICKS || series.contains(Series.CONFIRMED))
                .toList();
    }

    /** The CSV column, for example {@code settled_tick}. */
    public String column() {
        return name().toLowerCase(Locale.ROOT);
    }
}
