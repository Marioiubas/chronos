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
    UNCONFIRMED_TICKS,
    /**
     * Ticks without a {@link Series#COMMITTING} leader, from the first committing tick to the end; missing if
     * never committing (ADR-0031). Reported only by plans with {@code series committing}.
     */
    STALLED_TICKS,
    /**
     * The most consecutive ticks without a {@link Series#COMMITTING} leader after the first committing tick;
     * missing if never committing (ADR-0031). Reported only by plans with {@code series committing}.
     */
    LONGEST_STALL;

    /**
     * The time metrics a plan with these series reports: {@link #UNCONFIRMED_TICKS} only with {@code confirmed},
     * {@link #STALLED_TICKS} and {@link #LONGEST_STALL} only with {@code committing}; the others always.
     */
    public static List<TimeMetric> reported(Collection<Series> series) {
        return Arrays.stream(values()).filter(metric -> switch (metric) {
            case UNCONFIRMED_TICKS -> series.contains(Series.CONFIRMED);
            case STALLED_TICKS, LONGEST_STALL -> series.contains(Series.COMMITTING);
            default -> true;
        }).toList();
    }

    /** The CSV column, for example {@code settled_tick}. */
    public String column() {
        return name().toLowerCase(Locale.ROOT);
    }
}
