package chronos.chart;

import java.util.List;
import java.util.Objects;

/**
 * What a line chart shows (ADR-0014): a title, a subtitle, the name of the horizontal
 * axis, and one to {@link #MAX_LINES} lines, each a label and points from left to right.
 */
public record LineData(String title, String subtitle, String xLabel, List<Line> lines) {
    /** As many lines as {@link LineChart} has distinct colors and dash patterns. */
    public static final int MAX_LINES = 8;

    /** A point; both coordinates must be finite. */
    public record Point(double x, double y) {
        public Point {
            if (!Double.isFinite(x) || !Double.isFinite(y)) {
                throw new IllegalArgumentException("A point needs finite coordinates");
            }
        }
    }

    /** One line: its legend label and at least one point, with strictly increasing x. */
    public record Line(String label, List<Point> points) {
        public Line {
            Objects.requireNonNull(label, "label");
            points = List.copyOf(points);
            if (points.isEmpty()) {
                throw new IllegalArgumentException("A line needs at least one point");
            }
            for (int i = 1; i < points.size(); i++) {
                if (points.get(i).x() <= points.get(i - 1).x()) {
                    throw new IllegalArgumentException("A line's points must go strictly left to right");
                }
            }
        }
    }

    public LineData {
        Objects.requireNonNull(title, "title");
        Objects.requireNonNull(subtitle, "subtitle");
        Objects.requireNonNull(xLabel, "xLabel");
        lines = List.copyOf(lines);
        if (lines.isEmpty() || lines.size() > MAX_LINES) {
            throw new IllegalArgumentException("A line chart needs 1 to " + MAX_LINES + " lines, not " + lines.size());
        }
    }
}
