package chronos.chart;

import java.awt.BasicStroke;
import java.awt.Color;
import java.awt.Font;
import java.awt.FontMetrics;
import java.awt.Graphics2D;
import java.awt.Rectangle;
import java.awt.RenderingHints;
import java.awt.image.BufferedImage;
import java.util.List;
import java.util.Locale;
import java.util.Objects;

/**
 * A bar chart of {@link ChartData}: one bar per group at its value, a whisker over its
 * range, the value written above, and the label below (ADR-0011). The geometry is fixed
 * by the data and the size, so tests can find every bar; {@link #render()} draws it into
 * a new image without a display.
 */
public final class BarChart {
    static final Color BACKGROUND = Color.WHITE;
    static final Color BAR = new Color(0x3C, 0x7D, 0xD9);
    static final Color WHISKER = new Color(0x30, 0x30, 0x30);
    static final Color GRID = new Color(0xE2, 0xE2, 0xE2);
    private static final int LEFT = 72;
    private static final int RIGHT = 24;
    private static final int TOP = 64;
    /** The least room under the axis; more label lines get more (see {@link #plot()}). */
    private static final int BOTTOM = 72;
    private static final int LABEL_FIRST_LINE = 18;
    private static final int LABEL_LINE_HEIGHT = 15;
    private static final int TICKS = 5;

    private final ChartData data;
    private final int width;
    private final int height;
    private final int bottom;
    private final double axisMin;
    private final double axisMax;

    public BarChart(ChartData data, int width, int height) {
        this.data = Objects.requireNonNull(data, "data");
        if (width < LEFT + RIGHT + 40 || height < TOP + BOTTOM + 40) {
            throw new IllegalArgumentException("The chart needs at least " + (LEFT + RIGHT + 40) + "x"
                    + (TOP + BOTTOM + 40) + " pixels");
        }
        this.width = width;
        this.height = height;
        int lines = data.bars().stream().mapToInt(bar -> (int) bar.label().lines().count()).max().orElse(1);
        this.bottom = Math.max(BOTTOM, LABEL_FIRST_LINE + (lines - 1) * LABEL_LINE_HEIGHT + 8);
        if (height - TOP - bottom < 40) {
            throw new IllegalArgumentException("The chart is too short for " + lines + " label lines");
        }
        double lowest = data.bars().stream().mapToDouble(ChartData.Bar::low).min().orElse(0);
        double highest = data.bars().stream().mapToDouble(ChartData.Bar::high).max().orElse(0);
        this.axisMin = lowest < 0 ? -niceCeiling(-lowest) : 0;
        this.axisMax = highest > 0 ? niceCeiling(highest) : (axisMin < 0 ? 0 : 1);
    }

    /** The smallest of 1, 2, or 5 times a power of ten that is at least {@code value} (positive). */
    static double niceCeiling(double value) {
        if (!(value > 0) || !Double.isFinite(value)) {
            throw new IllegalArgumentException("Expected a positive finite value");
        }
        double magnitude = StrictMath.pow(10, StrictMath.floor(StrictMath.log10(value)));
        for (double step : new double[] {1, 2, 5}) {
            if (step * magnitude >= value) {
                return step * magnitude;
            }
        }
        return 10 * magnitude;
    }

    double axisMin() {
        return axisMin;
    }

    double axisMax() {
        return axisMax;
    }

    /** The area between the axes; the room below it grows with the longest label. */
    Rectangle plot() {
        return new Rectangle(LEFT, TOP, width - LEFT - RIGHT, height - TOP - bottom);
    }

    /** The pixel row of a value on the vertical axis. */
    int y(double value) {
        Rectangle plot = plot();
        double fraction = (value - axisMin) / (axisMax - axisMin);
        return (int) Math.round(plot.y + plot.height - fraction * plot.height);
    }

    /** The rectangle of bar {@code index}, from the zero line to its value. */
    Rectangle bar(int index) {
        Rectangle plot = plot();
        int slot = plot.width / data.bars().size();
        int barWidth = Math.max(4, Math.min(90, slot * 3 / 5));
        int x = plot.x + slot * index + (slot - barWidth) / 2;
        int top = y(Math.max(0, data.bars().get(index).value()));
        int bottom = y(Math.min(0, data.bars().get(index).value()));
        return new Rectangle(x, top, barWidth, Math.max(0, bottom - top));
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
            for (int i = 0; i < data.bars().size(); i++) {
                drawBar(g, i);
            }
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
        g.drawString(data.valueLabel(), 12, 48);
    }

    private void drawGrid(Graphics2D g) {
        Rectangle plot = plot();
        g.setFont(new Font(Font.SANS_SERIF, Font.PLAIN, 11));
        FontMetrics metrics = g.getFontMetrics();
        for (int i = 0; i <= TICKS; i++) {
            double value = axisMin + (axisMax - axisMin) * i / TICKS;
            int row = y(value);
            g.setColor(GRID);
            g.drawLine(plot.x, row, plot.x + plot.width, row);
            g.setColor(Color.DARK_GRAY);
            String label = number(value);
            g.drawString(label, plot.x - 8 - metrics.stringWidth(label), row + metrics.getAscent() / 2 - 1);
        }
        g.setColor(Color.GRAY);
        g.drawLine(plot.x, plot.y, plot.x, plot.y + plot.height);
        g.drawLine(plot.x, y(0), plot.x + plot.width, y(0));
    }

    private void drawBar(Graphics2D g, int index) {
        ChartData.Bar bar = data.bars().get(index);
        Rectangle box = bar(index);
        g.setColor(BAR);
        g.fillRect(box.x, box.y, box.width, Math.max(box.height, 1));
        int center = box.x + box.width / 2;
        if (bar.high() > bar.low()) {
            g.setColor(WHISKER);
            g.setStroke(new BasicStroke(1.5f));
            g.drawLine(center, y(bar.low()), center, y(bar.high()));
            g.drawLine(center - 6, y(bar.low()), center + 6, y(bar.low()));
            g.drawLine(center - 6, y(bar.high()), center + 6, y(bar.high()));
        }
        g.setFont(new Font(Font.SANS_SERIF, Font.BOLD, 11));
        g.setColor(Color.BLACK);
        String value = String.format(Locale.ROOT, "%.2f", bar.value());
        FontMetrics metrics = g.getFontMetrics();
        int top = Math.min(box.y, y(bar.high()));
        g.drawString(value, center - metrics.stringWidth(value) / 2, top - 5);
        g.setFont(new Font(Font.SANS_SERIF, Font.PLAIN, 11));
        metrics = g.getFontMetrics();
        int slot = plot().width / data.bars().size();
        List<String> lines = bar.label().lines().toList();
        for (int i = 0; i < lines.size(); i++) {
            String line = fit(lines.get(i), slot - 6, metrics);
            g.drawString(line, center - metrics.stringWidth(line) / 2, y(axisMin) + LABEL_FIRST_LINE + i * LABEL_LINE_HEIGHT);
        }
    }

    /** Shortens text with an ellipsis until it fits the width. */
    static String fit(String text, int width, FontMetrics metrics) {
        if (metrics.stringWidth(text) <= width) {
            return text;
        }
        String shortened = text;
        while (!shortened.isEmpty() && metrics.stringWidth(shortened + "…") > width) {
            shortened = shortened.substring(0, shortened.length() - 1);
        }
        return shortened + "…";
    }

    /** Axis labels: at most two decimals, without trailing zeros (so whole numbers have none). */
    static String number(double value) {
        String text = String.format(Locale.ROOT, "%.2f", value);
        return text.replaceAll("0+$", "").replaceAll("\\.$", "");
    }
}
