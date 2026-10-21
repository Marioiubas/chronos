package chronos.chart;

import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** Bar geometry and pixels, painted without a display. */
public final class BarChartTest {
    private static final ChartData DATA = new ChartData("t", "v", List.of(
            new ChartData.Bar("a", 2, 1, 4),
            new ChartData.Bar("b\nsecond line", 4, 4, 4),
            new ChartData.Bar("c", 0, 0, 0)));

    public static List<TestCase> cases() {
        var suite = new BarChartTest();
        return List.of(
                new TestCase("BarChartTest.axisEndsOnANiceNumber", suite::axisEndsOnANiceNumber),
                new TestCase("BarChartTest.barsArePlacedAndScaledByValue", suite::barsArePlacedAndScaledByValue),
                new TestCase("BarChartTest.paintsBarsWhiskersAndBackground", suite::paintsBarsWhiskersAndBackground),
                new TestCase("BarChartTest.valuesAreValidated", suite::valuesAreValidated),
                new TestCase("BarChartTest.longLabelsAreShortenedWithAnEllipsis", suite::longLabelsAreShortenedWithAnEllipsis)
        );
    }

    private void axisEndsOnANiceNumber() {
        assertEquals(1.0, BarChart.niceCeiling(1));
        assertEquals(5.0, BarChart.niceCeiling(3));
        assertEquals(10.0, BarChart.niceCeiling(7));
        assertEquals(20.0, BarChart.niceCeiling(12));
        assertEquals(500.0, BarChart.niceCeiling(250));
        assertEquals(0.5, BarChart.niceCeiling(0.3));
        assertThrows(IllegalArgumentException.class, () -> BarChart.niceCeiling(0));
        var chart = new BarChart(DATA, 600, 400);
        assertEquals(0.0, chart.axisMin());
        assertEquals(5.0, chart.axisMax());
        // All-zero data still gets a usable axis; negative values extend it below zero.
        assertEquals(1.0, new BarChart(new ChartData("t", "v", List.of(new ChartData.Bar("z", 0, 0, 0))), 600, 400).axisMax());
        var negative = new BarChart(new ChartData("t", "v", List.of(new ChartData.Bar("n", -3, -4, 2))), 600, 400);
        assertEquals(-5.0, negative.axisMin());
        assertEquals(2.0, negative.axisMax());
        // All below zero: the axis ends at zero, not at 1.
        var below = new BarChart(new ChartData("t", "v", List.of(new ChartData.Bar("n", -3, -4, -1))), 600, 400);
        assertEquals(-5.0, below.axisMin());
        assertEquals(0.0, below.axisMax());
        assertEquals("3", BarChart.number(3.0));
        assertEquals("0.5", BarChart.number(0.5));
        assertEquals("2.25", BarChart.number(2.25));
    }

    private void barsArePlacedAndScaledByValue() {
        var chart = new BarChart(DATA, 600, 400);
        var plot = chart.plot();
        assertEquals(chart.y(0), plot.y + plot.height);
        assertEquals(chart.y(5), plot.y);
        var a = chart.bar(0);
        var b = chart.bar(1);
        var c = chart.bar(2);
        // b's value is twice a's, from the same zero line.
        assertEquals(a.y + a.height, b.y + b.height);
        assertTrue(Math.abs(b.height - 2 * a.height) <= 1);
        assertEquals(0, c.height);
        assertTrue(a.x + a.width < b.x && b.x + b.width < c.x);
        assertEquals(a.width, b.width);
        // Taller labels take room from the plot instead of running off the image.
        var tall = new BarChart(new ChartData("t", "v", List.of(new ChartData.Bar("1\n2\n3\n4\n5\n6", 1, 1, 1))), 600, 400);
        assertEquals(plot.height - (18 + 5 * 15 + 8 - 72), tall.plot().height);
        assertThrows(IllegalArgumentException.class, () -> new BarChart(new ChartData("t", "v",
                List.of(new ChartData.Bar("1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15", 1, 1, 1))), 600, 300));
        // A lone bar in a wide plot is capped at 90 pixels and centered.
        var lone = new BarChart(new ChartData("t", "v", List.of(new ChartData.Bar("x", 1, 1, 1))), 600, 400);
        var bar = lone.bar(0);
        assertEquals(90, bar.width);
        assertEquals(lone.plot().x + lone.plot().width / 2, bar.x + bar.width / 2);
    }

    private void longLabelsAreShortenedWithAnEllipsis() {
        var graphics = new java.awt.image.BufferedImage(10, 10, java.awt.image.BufferedImage.TYPE_INT_RGB).createGraphics();
        try {
            var metrics = graphics.getFontMetrics();
            assertEquals("short", BarChart.fit("short", 200, metrics));
            String fitted = BarChart.fit("partition-minority-leader with a very long suffix", 60, metrics);
            assertTrue(fitted.endsWith("…"));
            assertTrue("partition-minority-leader with a very long suffix".startsWith(fitted.substring(0, fitted.length() - 1)));
            assertTrue(metrics.stringWidth(fitted) <= 60);
        } finally {
            graphics.dispose();
        }
    }

    private void paintsBarsWhiskersAndBackground() {
        var chart = new BarChart(DATA, 600, 400);
        var image = chart.render();
        assertEquals(600, image.getWidth());
        assertEquals(400, image.getHeight());
        var a = chart.bar(0);
        int center = a.x + a.width / 2;
        // Inside bar a, left of its whisker.
        assertEquals(BarChart.BAR.getRGB(), image.getRGB(a.x + 3, a.y + a.height / 2));
        // a's whisker rises from 2 to 4 above the bar.
        assertEquals(BarChart.WHISKER.getRGB(), image.getRGB(center, chart.y(3)));
        // b has no range, so above it there is only background (between grid lines).
        var b = chart.bar(1);
        assertEquals(BarChart.BACKGROUND.getRGB(), image.getRGB(b.x + 3, b.y - 3 - (chart.y(4) - chart.y(5)) / 2));
    }

    private void valuesAreValidated() {
        assertThrows(IllegalArgumentException.class, () -> new ChartData.Bar("x", 5, 1, 4));
        assertThrows(IllegalArgumentException.class, () -> new ChartData.Bar("x", 1, 2, 4));
        assertThrows(IllegalArgumentException.class, () -> new ChartData.Bar("x", Double.NaN, 0, 1));
        assertThrows(IllegalArgumentException.class, () -> new ChartData("t", "v", List.of()));
        assertThrows(IllegalArgumentException.class, () -> new BarChart(DATA, 100, 100));
    }
}
