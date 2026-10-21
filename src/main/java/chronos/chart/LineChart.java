package chronos.chart;

import java.awt.BasicStroke;
import java.awt.Color;
import java.awt.Font;
import java.awt.FontMetrics;
import java.awt.Graphics2D;
import java.awt.Point;
import java.awt.Rectangle;
import java.awt.RenderingHints;
import java.awt.Stroke;
import java.awt.geom.Path2D;
import java.awt.image.BufferedImage;
import java.util.List;
import java.util.Objects;

/**
 * A line chart of {@link LineData} (ADR-0014): every line in its own color and dash
 * pattern, a grid, axis labels, and a legend on the right in data order. The colors are
 * the Okabe–Ito palette, readable with common color-vision deficiencies, and the dashes
 * keep lines apart in grayscale. Geometry is fixed by the data and the size, so tests can
 * find every point; {@link #render()} draws without a display.
 */
public final class LineChart {
    static final Color BACKGROUND = Color.WHITE;
    static final Color GRID = new Color(0xE2, 0xE2, 0xE2);
    /** Okabe–Ito: blue, vermillion, bluish green, reddish purple, orange, sky blue, black, yellow. */
    static final List<Color> PALETTE = List.of(new Color(0x00, 0x72, 0xB2), new Color(0xD5, 0x5E, 0x00),
            new Color(0x00, 0x9E, 0x73), new Color(0xCC, 0x79, 0xA7), new Color(0xE6, 0x9F, 0x00),
            new Color(0x56, 0xB4, 0xE9), new Color(0x00, 0x00, 0x00), new Color(0xF0, 0xE4, 0x42));
    /** Dash lengths per line; the first line is solid. */
    static final List<float[]> DASHES = List.of(new float[0], new float[] {9, 4}, new float[] {2, 3},
            new float[] {9, 3, 2, 3}, new float[] {15, 5}, new float[] {9, 3, 2, 3, 2, 3}, new float[] {4, 4},
            new float[] {15, 4, 4, 4});
    private static final int LEFT = 72;
    private static final int RIGHT = 24;
    private static final int TOP = 64;
    private static final int BOTTOM = 56;
    private static final int LEGEND = 260;
    private static final int TICKS = 5;

    private final LineData data;
    private final int width;
    private final int height;
    private final double xMin;
    private final double xMax;
    private final double yMin;
    private final double yMax;

    public LineChart(LineData data, int width, int height) {
        this.data = Objects.requireNonNull(data, "data");
        if (width < LEFT + RIGHT + LEGEND + 80 || height < TOP + BOTTOM + 40) {
            throw new IllegalArgumentException("The chart needs at least " + (LEFT + RIGHT + LEGEND + 80) + "x"
                    + (TOP + BOTTOM + 40) + " pixels");
        }
        this.width = width;
        this.height = height;
        var points = data.lines().stream().flatMap(line -> line.points().stream()).toList();
        double left = points.stream().mapToDouble(LineData.Point::x).min().orElseThrow();
        double right = points.stream().mapToDouble(LineData.Point::x).max().orElseThrow();
        this.xMin = left;
        this.xMax = right > left ? right : left + 1;
        double lowest = points.stream().mapToDouble(LineData.Point::y).min().orElseThrow();
        double highest = points.stream().mapToDouble(LineData.Point::y).max().orElseThrow();
        this.yMin = lowest < 0 ? -BarChart.niceCeiling(-lowest) : 0;
        this.yMax = highest > 0 ? BarChart.niceCeiling(highest) : (yMin < 0 ? 0 : 1);
    }

    double yMin() {
        return yMin;
    }

    double yMax() {
        return yMax;
    }

    /** Where line {@code line}'s sample stroke starts in the legend, right of the plot. */
    Point legendSample(int line) {
        Rectangle plot = plot();
        return new Point(plot.x + plot.width + 20, plot.y + 8 + line * 22);
    }

    /** The area between the axes; the legend sits to its right. */
    Rectangle plot() {
        return new Rectangle(LEFT, TOP, width - LEFT - RIGHT - LEGEND, height - TOP - BOTTOM);
    }

    /** The pixel of point {@code index} of line {@code line}. */
    Point point(int line, int index) {
        LineData.Point point = data.lines().get(line).points().get(index);
        return new Point(x(point.x()), y(point.y()));
    }

    static Color color(int line) {
        return PALETTE.get(line);
    }

    private int x(double value) {
        Rectangle plot = plot();
        return (int) Math.round(plot.x + (value - xMin) / (xMax - xMin) * plot.width);
    }

    private int y(double value) {
        Rectangle plot = plot();
        return (int) Math.round(plot.y + plot.height - (value - yMin) / (yMax - yMin) * plot.height);
    }

    private static Stroke stroke(int line) {
        float[] dash = DASHES.get(line);
        return dash.length == 0 ? new BasicStroke(2f)
                : new BasicStroke(2f, BasicStroke.CAP_BUTT, BasicStroke.JOIN_ROUND, 10f, dash, 0f);
    }

    /** Draws the chart into a new RGB image. */
    public BufferedImage render() {
        var image = new BufferedImage(width, height, BufferedImage.TYPE_INT_RGB);
        Graphics2D g = image.createGraphics();
        try {
            g.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON);
            g.setRenderingHint(RenderingHints.KEY_TEXT_ANTIALIASING, RenderingHints.VALUE_TEXT_ANTIALIAS_ON);
            g.setColor(BACKGROUND);
            g.fillRect(0, 0, width, height);
            drawTitle(g);
            drawGrid(g);
            for (int i = 0; i < data.lines().size(); i++) {
                drawLine(g, i);
            }
            drawLegend(g);
        } finally {
            g.dispose();
        }
        return image;
    }

    private void drawTitle(Graphics2D g) {
        g.setColor(Color.BLACK);
        g.setFont(new Font(Font.SANS_SERIF, Font.BOLD, 16));
        g.drawString(data.title(), 12, 26);
        g.setFont(new Font(Font.SANS_SERIF, Font.PLAIN, 12));
        g.setColor(Color.DARK_GRAY);
        g.drawString(data.subtitle(), 12, 48);
    }

    private void drawGrid(Graphics2D g) {
        Rectangle plot = plot();
        g.setFont(new Font(Font.SANS_SERIF, Font.PLAIN, 11));
        FontMetrics metrics = g.getFontMetrics();
        for (int i = 0; i <= TICKS; i++) {
            double value = yMin + (yMax - yMin) * i / TICKS;
            int row = y(value);
            g.setColor(GRID);
            g.drawLine(plot.x, row, plot.x + plot.width, row);
            g.setColor(Color.DARK_GRAY);
            String label = BarChart.number(value);
            g.drawString(label, plot.x - 8 - metrics.stringWidth(label), row + metrics.getAscent() / 2 - 1);
        }
        for (int i = 0; i <= TICKS; i++) {
            double value = xMin + (xMax - xMin) * i / TICKS;
            String label = BarChart.number(value);
            g.drawString(label, x(value) - metrics.stringWidth(label) / 2, plot.y + plot.height + 16);
        }
        g.drawString(data.xLabel(), plot.x + plot.width / 2 - metrics.stringWidth(data.xLabel()) / 2,
                plot.y + plot.height + 36);
        g.setColor(Color.GRAY);
        g.drawLine(plot.x, plot.y, plot.x, plot.y + plot.height);
        g.drawLine(plot.x, y(Math.max(0, yMin)), plot.x + plot.width, y(Math.max(0, yMin)));
    }

    private void drawLine(Graphics2D g, int line) {
        var points = data.lines().get(line).points();
        g.setColor(color(line));
        g.setStroke(stroke(line));
        if (points.size() == 1) {
            Point only = point(line, 0);
            g.fillOval(only.x - 3, only.y - 3, 7, 7);
            return;
        }
        var path = new Path2D.Double();
        for (int i = 0; i < points.size(); i++) {
            Point pixel = point(line, i);
            if (i == 0) {
                path.moveTo(pixel.x, pixel.y);
            } else {
                path.lineTo(pixel.x, pixel.y);
            }
        }
        g.draw(path);
    }

    private void drawLegend(Graphics2D g) {
        g.setFont(new Font(Font.SANS_SERIF, Font.PLAIN, 11));
        FontMetrics metrics = g.getFontMetrics();
        for (int i = 0; i < data.lines().size(); i++) {
            Point sample = legendSample(i);
            g.setColor(color(i));
            g.setStroke(stroke(i));
            g.drawLine(sample.x, sample.y, sample.x + 32, sample.y);
            g.setColor(Color.BLACK);
            String label = BarChart.fit(data.lines().get(i).label(), LEGEND - 60, metrics);
            g.drawString(label, sample.x + 40, sample.y + metrics.getAscent() / 2 - 1);
        }
    }
}
