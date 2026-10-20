package chronos.chart;

import java.util.List;
import java.util.Objects;

/**
 * What a bar chart shows: a title, the name of the measured value, and one bar per group,
 * each with a value and a range around it (for example mean, minimum, and maximum).
 */
public record ChartData(String title, String valueLabel, List<Bar> bars) {
    /** One group: its label (lines separated by {@code \n}), value, and range. */
    public record Bar(String label, double value, double low, double high) {
        public Bar {
            Objects.requireNonNull(label, "label");
            if (!Double.isFinite(value) || !Double.isFinite(low) || !Double.isFinite(high)
                    || low > value || value > high) {
                throw new IllegalArgumentException("A bar needs finite low <= value <= high");
            }
        }
    }

    public ChartData {
        Objects.requireNonNull(title, "title");
        Objects.requireNonNull(valueLabel, "valueLabel");
        bars = List.copyOf(bars);
        if (bars.isEmpty()) {
            throw new IllegalArgumentException("A chart needs at least one bar");
        }
    }
}
