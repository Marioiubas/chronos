package chronos.ui;

import chronos.visualization.LabAction;
import chronos.visualization.NodeView;
import chronos.visualization.TimeAxis;
import java.awt.BasicStroke;
import java.awt.Color;
import java.awt.Dimension;
import java.awt.Font;
import java.awt.Graphics;
import java.awt.Graphics2D;
import java.awt.Rectangle;
import java.awt.RenderingHints;
import java.awt.event.MouseAdapter;
import java.awt.event.MouseEvent;
import java.util.Comparator;
import java.util.List;
import java.util.function.LongConsumer;
import javax.swing.JComponent;
import javax.swing.Scrollable;
import javax.swing.SwingConstants;

/**
 * Draws a {@link TimeAxis} (ADR-0037): a row of the recorded actions, a lane per server colored by its status at the
 * end of each tick (the cluster canvas's colors), a network row with the partitions, a lane per client, the marks, a
 * ruler, and the current tick as a black line. Ticks after the current one belong to a run recorded ahead of it, after
 * a click back, and are drawn faded. It owns its Swing component, as {@link ClusterCanvas} does.
 *
 * <p>The axis shows a window of ticks: by default the whole run (at least {@link #MIN_WHOLE} ticks), or, zoomed in, 20,
 * 40, 80, or more ticks around the current tick, halved by each zoom in and doubled by each zoom out. When a pixel
 * column covers several ticks, the statuses are drawn followers first, then down, leader, pre-candidate, and candidate,
 * so a brief election stays visible.
 *
 * <p>Its component is {@link Scrollable}: in a scroll pane it asks for room for at most {@link #MAX_LANES} lanes and
 * scrolls beyond them, so many clients do not make the window taller than a screen.
 */
final class TimeAxisCanvas {
    /** The column of lane names on the left. */
    static final int LABELS = 56;
    /** The margin on the right. */
    static final int RIGHT = 10;
    /** The ruler's height, at the top. */
    static final int RULER = 18;
    /** The height of each row. */
    static final int ROW = 16;
    /** The whole run shows at least this many ticks, so a short run does not stretch. */
    static final long MIN_WHOLE = 100;
    /** Zooming in stops at this many ticks. */
    static final long MIN_SPAN = 20;
    /** In a scroll pane, the axis asks for room for this many lanes at most, and scrolls beyond them. */
    static final int MAX_LANES = 10;
    static final Color BACKGROUND = Color.WHITE;
    static final Color CUT = new Color(0xC6, 0x28, 0x28);
    static final Color ACTION = new Color(0x37, 0x47, 0x4F);
    static final Color CLIENT_LANE = new Color(0xEC, 0xEF, 0xF1);
    static final Color GRID = new Color(0xE0, 0xE0, 0xE0);

    private final JComponent component = new Surface();
    private TimeAxis axis;
    private long now;
    /** The ticks shown when zoomed in; 0 shows the whole run. */
    private long span;

    TimeAxisCanvas(TimeAxis initial, long current) {
        this.axis = initial;
        this.now = current;
        component.setOpaque(true);
        component.setPreferredSize(new Dimension(900, height(initial)));
    }

    JComponent component() {
        return component;
    }

    /** The axis drawn now. */
    TimeAxis axis() {
        return axis;
    }

    /** Shows another axis with the current tick {@code current}; the zoom is kept. */
    void show(TimeAxis newAxis, long current) {
        if (current < 0 || current > newAxis.end()) {
            throw new IllegalArgumentException("The current tick " + current + " is outside 0.." + newAxis.end());
        }
        axis = newAxis;
        now = current;
        Dimension preferred = new Dimension(component.getPreferredSize().width, height(newAxis));
        if (!preferred.equals(component.getPreferredSize())) {
            component.setPreferredSize(preferred);
            component.revalidate();
        }
        component.repaint();
    }

    /** The height that holds the ruler and every row. */
    static int height(TimeAxis axis) {
        return height(axis.lanes().size());
    }

    /** The height that holds the ruler, the actions and network rows, and {@code lanes} lanes. */
    static int height(int lanes) {
        return RULER + ROW * (lanes + 2) + 4;
    }

    /** Rows: the actions, each server, the network, and each client. */
    static int rows(TimeAxis axis) {
        return axis.lanes().size() + 2;
    }

    /** Calls {@code onTick} with the tick under a click in the plot; clicks on the lane names do nothing. */
    void onTick(LongConsumer onTick) {
        component.addMouseListener(new MouseAdapter() {
            @Override
            public void mouseClicked(MouseEvent event) {
                if (event.getX() >= LABELS) {
                    onTick.accept(tickAt(event.getX()));
                }
            }
        });
    }

    /** Calls {@code onHover} with the tick under the pointer, or -1 when it leaves the plot. */
    void onHover(LongConsumer onHover) {
        component.addMouseMotionListener(new MouseAdapter() {
            @Override
            public void mouseMoved(MouseEvent event) {
                onHover.accept(event.getX() >= LABELS ? tickAt(event.getX()) : -1);
            }
        });
        component.addMouseListener(new MouseAdapter() {
            @Override
            public void mouseExited(MouseEvent event) {
                onHover.accept(-1);
            }
        });
    }

    /** The last tick of the whole window: the run's end, and at least {@link #MIN_WHOLE} - 1. */
    long wholeEnd() {
        return Math.max(axis.end(), MIN_WHOLE - 1);
    }

    /** The first and last tick shown, both included. */
    long[] window() {
        long last = wholeEnd();
        if (span == 0) {
            return new long[] {0, last};
        }
        long start = Math.max(0, Math.min(now - span / 2, last + 1 - span));
        return new long[] {start, start + span - 1};
    }

    /** The ticks shown when zoomed in, 0 for the whole run. */
    long span() {
        return span;
    }

    /**
     * Shows fewer ticks around the current one: from the whole run, the largest of 20, 40, 80, ... ticks below it; then
     * half as many, down to {@link #MIN_SPAN}. Zooming out undoes it step by step.
     */
    void zoomIn() {
        if (span == 0) {
            long whole = wholeEnd() + 1;
            long largest = MIN_SPAN;
            while (largest * 2 < whole) {
                largest *= 2;
            }
            span = largest;
        } else {
            span = Math.max(MIN_SPAN, span / 2);
        }
        component.repaint();
    }

    /** Shows twice as many ticks, and the whole run once that many would cover it. */
    void zoomOut() {
        if (span != 0) {
            span = span * 2 >= wholeEnd() + 1 ? 0 : span * 2;
        }
        component.repaint();
    }

    /** The width of the plot, right of the lane names. */
    int plotWidth() {
        return Math.max(1, component.getWidth() - LABELS - RIGHT);
    }

    /** The left edge of {@code tick}'s column of pixels; tick {@code end + 1} gives the right edge of the plot. */
    double x(long tick) {
        long[] shown = window();
        return LABELS + (double) (tick - shown[0]) * plotWidth() / (shown[1] - shown[0] + 1);
    }

    /** The tick whose column holds {@code x}, within the window. */
    long tickAt(int x) {
        long[] shown = window();
        long count = shown[1] - shown[0] + 1;
        long tick = shown[0] + (long) Math.floor((x - LABELS) * (double) count / plotWidth());
        return Math.max(shown[0], Math.min(shown[1], tick));
    }

    /** The top of row {@code row}: 0 the actions, then the servers, the network, and the clients. */
    static int rowY(int row) {
        return RULER + ROW * row;
    }

    /** The row of a lane: servers follow the actions row; clients follow the network row. */
    int laneRow(int lane) {
        return axis.lanes().get(lane).server() ? lane + 1 : lane + 2;
    }

    /** The network row, after the servers. */
    int networkRow() {
        return (int) axis.lanes().stream().filter(TimeAxis.Lane::server).count() + 1;
    }

    /** Drawing order: followers first and candidates last, so a brief election stays visible. */
    static int priority(NodeView.Status status) {
        return switch (status) {
            case FOLLOWER -> 0;
            case DOWN -> 1;
            case LEADER -> 2;
            case PRE_CANDIDATE -> 3;
            case CANDIDATE -> 4;
        };
    }

    /** A color washed toward white, for ticks recorded ahead of the current one. */
    static Color faded(Color color) {
        return new Color(color.getRed() + (255 - color.getRed()) * 3 / 5,
                color.getGreen() + (255 - color.getGreen()) * 3 / 5, color.getBlue() + (255 - color.getBlue()) * 3 / 5);
    }

    /** The color of a mark of each kind. */
    static Color markColor(TimeAxis.Kind kind) {
        return switch (kind) {
            case TRANSFER -> new Color(0x7B, 0x1F, 0xA2);
            case MEMBERSHIP -> Color.BLACK;
            case SNAPSHOT -> new Color(0x00, 0x83, 0x8F);
            case HELD -> new Color(0xC2, 0x18, 0x5B);
            case REFUSED -> new Color(0xC6, 0x28, 0x28);
            case DONE -> new Color(0x2E, 0x7D, 0x32);
            case ABANDONED -> new Color(0xE6, 0x51, 0x00);
            case SESSION -> new Color(0x45, 0x5A, 0x64);
        };
    }

    private void draw(Graphics2D g) {
        g.setRenderingHint(RenderingHints.KEY_TEXT_ANTIALIASING, RenderingHints.VALUE_TEXT_ANTIALIAS_ON);
        g.setColor(BACKGROUND);
        g.fillRect(0, 0, component.getWidth(), component.getHeight());
        long[] shown = window();
        paintRuler(g, shown);
        g.setFont(g.getFont().deriveFont(Font.PLAIN, 11f));
        label(g, "actions", 0);
        List<TimeAxis.Lane> lanes = axis.lanes();
        for (int i = 0; i < lanes.size(); i++) {
            TimeAxis.Lane lane = lanes.get(i);
            int row = laneRow(i);
            label(g, lane.label(), row);
            if (lane.server()) {
                paintSpans(g, lane, row, shown);
            } else {
                g.setColor(CLIENT_LANE);
                fill(g, shown[0], shown[1], row, 2, ROW - 4);
            }
        }
        label(g, "network", networkRow());
        for (TimeAxis.Cut cut : axis.cuts()) {
            paintPart(g, cut.from(), cut.to(), networkRow(), CUT, shown, 4, ROW - 8);
        }
        for (LabAction action : axis.actions()) {
            paintAction(g, action.at().ticks(), shown);
        }
        for (TimeAxis.Mark mark : axis.marks()) {
            int lane = lanes.indexOf(axis.lane(mark.node()));
            paintMark(g, mark, laneRow(lane), shown);
        }
        // The current tick: a line at the right edge of its column, the end of the tick.
        if (now >= shown[0] && now <= shown[1]) {
            int at = (int) Math.round(x(now + 1)) - 1;
            g.setColor(Color.BLACK);
            g.setStroke(new BasicStroke(2f));
            g.drawLine(at, RULER - 4, at, rowY(rows(axis)));
            g.setStroke(new BasicStroke(1f));
        }
    }

    /** Tick labels every 1, 2, or 5 times a power of ten ticks, at least 50 pixels apart. */
    private void paintRuler(Graphics2D g, long[] shown) {
        double perTick = (double) plotWidth() / (shown[1] - shown[0] + 1);
        long step = 1;
        for (long base = 1; step * perTick < 50; base *= 10) {
            for (long factor : new long[] {1, 2, 5}) {
                step = base * factor;
                if (step * perTick >= 50) {
                    break;
                }
            }
        }
        g.setFont(g.getFont().deriveFont(Font.PLAIN, 10f));
        for (long tick = (shown[0] + step - 1) / step * step; tick <= shown[1]; tick += step) {
            int at = (int) Math.round(x(tick));
            g.setColor(GRID);
            g.drawLine(at, RULER - 3, at, rowY(rows(axis)));
            g.setColor(Color.DARK_GRAY);
            String text = Long.toString(tick);
            int width = g.getFontMetrics().stringWidth(text);
            g.drawString(text, at + 2 + width < component.getWidth() ? at + 2 : at - width - 2, RULER - 6);
        }
    }

    private void paintSpans(Graphics2D g, TimeAxis.Lane lane, int row, long[] shown) {
        List<TimeAxis.Span> ordered = lane.spans().stream()
                .sorted(Comparator.comparingInt((TimeAxis.Span span) -> priority(span.status()))).toList();
        for (TimeAxis.Span span : ordered) {
            paintPart(g, span.from(), span.to(), row, ClusterCanvas.colorOf(span.status()), shown, 2, ROW - 4);
        }
        // A term change within one status (a candidate standing again) gets a white line, so both spans show.
        g.setColor(BACKGROUND);
        for (int i = 1; i < lane.spans().size(); i++) {
            TimeAxis.Span span = lane.spans().get(i);
            if (span.status() == lane.spans().get(i - 1).status() && span.from() > shown[0] && span.from() <= shown[1]) {
                int at = (int) Math.floor(x(span.from()));
                g.drawLine(at, rowY(row) + 2, at, rowY(row) + ROW - 3);
            }
        }
        // A leader's term, where its span is wide enough to hold it.
        g.setFont(g.getFont().deriveFont(Font.BOLD, 10f));
        for (TimeAxis.Span span : lane.spans()) {
            long from = Math.max(span.from(), shown[0]);
            long to = Math.min(span.to(), shown[1]);
            if (span.status() == NodeView.Status.LEADER && from <= to && x(to + 1) - x(from) >= 22) {
                g.setColor(Color.BLACK);
                g.drawString("t" + span.term(), (int) Math.round(x(from)) + 3, rowY(row) + ROW - 5);
            }
        }
        g.setFont(g.getFont().deriveFont(Font.PLAIN, 11f));
    }

    /**
     * Fills ticks {@code from} to {@code to} of a row, at least one pixel wide, in {@code color} up to the current
     * tick and faded after it.
     */
    private void paintPart(Graphics2D g, long from, long to, int row, Color color, long[] shown, int top, int height) {
        long first = Math.max(from, shown[0]);
        long last = Math.min(to, shown[1]);
        if (first > last) {
            return;
        }
        if (first <= now) {
            g.setColor(color);
            fill(g, first, Math.min(last, now), row, top, height);
        }
        if (last > now) {
            g.setColor(faded(color));
            fill(g, Math.max(first, now + 1), last, row, top, height);
        }
    }

    private void fill(Graphics2D g, long from, long to, int row, int top, int height) {
        int left = (int) Math.floor(x(from));
        int right = Math.max(left + 1, (int) Math.floor(x(to + 1)));
        g.fillRect(left, rowY(row) + top, right - left, height);
    }

    /** An action: a triangle pointing down at the middle of its tick's column. */
    private void paintAction(Graphics2D g, long tick, long[] shown) {
        if (tick < shown[0] || tick > shown[1]) {
            return;
        }
        int middle = (int) Math.round((x(tick) + x(tick + 1)) / 2);
        g.setColor(tick <= now ? ACTION : faded(ACTION));
        int top = rowY(0) + 3;
        g.fillPolygon(new int[] {middle - 5, middle + 5, middle}, new int[] {top, top, top + ROW - 6}, 3);
    }

    /** A mark: a bar three pixels wide over its lane, at the middle of its tick's column. */
    private void paintMark(Graphics2D g, TimeAxis.Mark mark, int row, long[] shown) {
        if (mark.tick() < shown[0] || mark.tick() > shown[1]) {
            return;
        }
        int middle = (int) Math.round((x(mark.tick()) + x(mark.tick() + 1)) / 2);
        Color color = markColor(mark.kind());
        g.setColor(mark.tick() <= now ? color : faded(color));
        g.fillRect(middle - 1, rowY(row), 3, ROW);
    }

    private void label(Graphics2D g, String text, int row) {
        g.setColor(Color.DARK_GRAY);
        g.drawString(text, 4, rowY(row) + ROW - 4);
    }

    /**
     * The drawing surface. As a {@link Scrollable} it fills the viewport's width and asks for the height of at most
     * {@link #MAX_LANES} lanes; a taller axis scrolls one row at a time. Never serialized, like every Swing component
     * here.
     */
    @SuppressWarnings("serial")
    private final class Surface extends JComponent implements Scrollable {
        @Override
        protected void paintComponent(Graphics graphics) {
            draw((Graphics2D) graphics);
        }

        @Override
        public Dimension getPreferredScrollableViewportSize() {
            Dimension preferred = getPreferredSize();
            return new Dimension(preferred.width, Math.min(preferred.height, height(MAX_LANES)));
        }

        @Override
        public int getScrollableUnitIncrement(Rectangle visible, int orientation, int direction) {
            return ROW;
        }

        @Override
        public int getScrollableBlockIncrement(Rectangle visible, int orientation, int direction) {
            int extent = orientation == SwingConstants.VERTICAL ? visible.height : visible.width;
            return Math.max(ROW, extent - ROW);
        }

        @Override
        public boolean getScrollableTracksViewportWidth() {
            return true;
        }

        @Override
        public boolean getScrollableTracksViewportHeight() {
            return false;
        }
    }
}
