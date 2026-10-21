package chronos.chart;

import java.awt.Color;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.TreeSet;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** Line geometry, palette, and pixels, painted without a display (ADR-0014). */
public final class LineChartTest {
    private static final LineData DATA = new LineData("t", "s", "tick", List.of(
            line("flat", 0, 3, 20, 3),
            line("rising", 0, 0, 10, 2, 20, 1)));

    public static List<TestCase> cases() {
        var suite = new LineChartTest();
        return List.of(
                new TestCase("LineChartTest.pointsAreScaledToTheData", suite::pointsAreScaledToTheData),
                new TestCase("LineChartTest.everyLineHasItsOwnColorAndDash", suite::everyLineHasItsOwnColorAndDash),
                new TestCase("LineChartTest.paintsLinesWithoutADisplay", suite::paintsLinesWithoutADisplay),
                new TestCase("LineChartTest.dataAndSizeAreValidated", suite::dataAndSizeAreValidated)
        );
    }

    /** A line through (x, y) pairs. */
    private static LineData.Line line(String label, double... xy) {
        var points = new ArrayList<LineData.Point>();
        for (int i = 0; i < xy.length; i += 2) {
            points.add(new LineData.Point(xy[i], xy[i + 1]));
        }
        return new LineData.Line(label, points);
    }

    private void pointsAreScaledToTheData() {
        var chart = new LineChart(DATA, 900, 400);
        var plot = chart.plot();
        // The vertical axis ends on a nice number above the highest point (3 -> 5).
        assertEquals(5.0, chart.yMax());
        assertEquals(new java.awt.Point(plot.x, plot.y + plot.height), chart.point(1, 0));
        assertEquals(plot.x + plot.width, chart.point(0, 1).x);
        assertEquals(plot.x + plot.width / 2, chart.point(1, 1).x);
        assertEquals(chart.point(0, 0).y, chart.point(0, 1).y);
        // y=2 is twice as far above the axis as y=1.
        int base = plot.y + plot.height;
        assertTrue(Math.abs((base - chart.point(1, 1).y) - 2 * (base - chart.point(1, 2).y)) <= 1);
        // A single x value still gets a usable axis, and all-zero data an axis up to 1.
        var single = new LineChart(new LineData("t", "s", "x", List.of(line("only", 5, 0))), 900, 400);
        assertEquals(1.0, single.yMax());
        assertEquals(single.plot().x, single.point(0, 0).x);
        // Negative values extend the axis below zero, to a nice number.
        var negative = new LineChart(new LineData("t", "s", "x", List.of(line("dip", 0, -3, 1, 2))), 900, 400);
        assertEquals(-5.0, negative.yMin());
        assertEquals(2.0, negative.yMax());
        assertEquals(negative.plot().y, negative.point(0, 1).y);
        assertEquals(0.0, chart.yMin());
    }

    private void everyLineHasItsOwnColorAndDash() {
        assertEquals(LineData.MAX_LINES, LineChart.PALETTE.size());
        assertEquals(LineData.MAX_LINES, new TreeSet<>(LineChart.PALETTE.stream().map(Color::getRGB).toList()).size());
        assertEquals(LineData.MAX_LINES, LineChart.DASHES.size());
        assertEquals(LineData.MAX_LINES, new TreeSet<>(LineChart.DASHES.stream().map(Arrays::toString).toList()).size());
        assertEquals(0, LineChart.DASHES.getFirst().length);
        // The first two colors are Okabe-Ito blue and vermillion.
        assertEquals(new Color(0x00, 0x72, 0xB2), LineChart.color(0));
        assertEquals(new Color(0xD5, 0x5E, 0x00), LineChart.color(1));
    }

    private void paintsLinesWithoutADisplay() {
        var chart = new LineChart(DATA, 900, 400);
        var image = chart.render();
        assertEquals(900, image.getWidth());
        assertEquals(400, image.getHeight());
        assertEquals(LineChart.BACKGROUND.getRGB(), image.getRGB(2, image.getHeight() - 2));
        // The flat, solid first line is drawn in the first color along its row.
        var middle = new java.awt.Point((chart.point(0, 0).x + chart.point(0, 1).x) / 2, chart.point(0, 0).y);
        boolean found = false;
        for (int dy = -1; dy <= 1; dy++) {
            found |= image.getRGB(middle.x, middle.y + dy) == LineChart.color(0).getRGB();
        }
        assertTrue(found);
        // The legend shows each line's own stroke, in data order.
        assertTrue(hasColorNear(image, chart.legendSample(0), LineChart.color(0)));
        assertTrue(hasColorNear(image, chart.legendSample(1), LineChart.color(1)));
        // A line of one point is drawn as a dot.
        var dot = new LineChart(new LineData("t", "s", "x", List.of(line("one", 3, 1))), 900, 400);
        assertTrue(hasColorNear(dot.render(), dot.point(0, 0), LineChart.color(0)));
    }

    /** True if a pixel of exactly this color lies within two pixels of the point, along its row. */
    private static boolean hasColorNear(java.awt.image.BufferedImage image, java.awt.Point point, Color color) {
        for (int dx = 0; dx <= 4; dx++) {
            for (int dy = -1; dy <= 1; dy++) {
                if (image.getRGB(point.x + dx, point.y + dy) == color.getRGB()) {
                    return true;
                }
            }
        }
        return false;
    }

    private void dataAndSizeAreValidated() {
        assertThrows(IllegalArgumentException.class, () -> new LineData("t", "s", "x", List.of()));
        var nine = new ArrayList<LineData.Line>();
        for (int i = 0; i < 9; i++) {
            nine.add(line("l" + i, 0, i));
        }
        assertThrows(IllegalArgumentException.class, () -> new LineData("t", "s", "x", nine));
        assertEquals(8, new LineData("t", "s", "x", nine.subList(0, 8)).lines().size());
        assertThrows(IllegalArgumentException.class, () -> line("back", 2, 0, 1, 0));
        assertThrows(IllegalArgumentException.class, () -> line("same", 1, 0, 1, 0));
        assertThrows(IllegalArgumentException.class, () -> new LineData.Line("empty", List.of()));
        assertThrows(IllegalArgumentException.class, () -> new LineData.Point(Double.NaN, 0));
        assertThrows(IllegalArgumentException.class, () -> new LineData.Point(0, Double.POSITIVE_INFINITY));
        assertThrows(NullPointerException.class, () -> new LineData.Line(null, List.of(new LineData.Point(0, 0))));
        assertThrows(IllegalArgumentException.class, () -> new LineChart(DATA, 300, 400));
        assertThrows(IllegalArgumentException.class, () -> new LineChart(DATA, 900, 100));
    }
}
