package chronos.ui;

import chronos.core.NodeId;
import chronos.visualization.ClusterView;
import chronos.visualization.MessageView;
import chronos.visualization.NodeView;
import java.awt.BasicStroke;
import java.awt.Color;
import java.awt.Dimension;
import java.awt.Font;
import java.awt.FontMetrics;
import java.awt.Graphics;
import java.awt.Graphics2D;
import java.awt.Point;
import java.awt.RenderingHints;
import java.awt.Stroke;
import java.awt.event.MouseAdapter;
import java.awt.event.MouseEvent;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.TreeMap;
import java.util.function.BiConsumer;
import javax.swing.JComponent;

/**
 * Draws a {@link ClusterView}: nodes on a circle colored by status, the links, the
 * partition cut, and messages in flight. It owns its Swing component instead of
 * extending one, so it keeps ordinary fields and adds no serializable state.
 */
final class ClusterCanvas {
    static final Color LEADER = new Color(0xE0, 0xA1, 0x00);
    static final Color CANDIDATE = new Color(0xE0, 0x5A, 0x2B);
    static final Color PRE_CANDIDATE = new Color(0x9C, 0x6A, 0xDE);
    static final Color FOLLOWER = new Color(0x3C, 0x7D, 0xD9);
    static final Color DOWN = new Color(0x9A, 0x9A, 0x9A);
    static final Color BACKGROUND = new Color(0xFA, 0xFA, 0xF7);
    private static final Color LINK = new Color(0xD8, 0xD8, 0xD8);
    private static final Color CUT = new Color(0xC6, 0x28, 0x28);
    static final Color VOTE = new Color(0x7B, 0x1F, 0xA2);
    static final Color APPEND = new Color(0x2E, 0x7D, 0x32);
    static final Color REPLY = new Color(0x00, 0x83, 0x8F);
    static final Color INPUT_OTHER = new Color(0x60, 0x60, 0x60);
    private static final int RADIUS = 34;

    private final JComponent component = new JComponent() {
        @Override
        protected void paintComponent(Graphics graphics) {
            draw((Graphics2D) graphics);
        }
    };
    private ClusterView view;
    private Set<NodeId> selection = Set.of();

    ClusterCanvas(ClusterView initial) {
        this.view = initial;
        component.setPreferredSize(new Dimension(640, 520));
        component.setOpaque(true);
    }

    JComponent component() {
        return component;
    }

    /** Calls {@code onClick} with the clicked node and whether the click extends the selection. */
    void onNodeClick(BiConsumer<NodeId, Boolean> onClick) {
        component.addMouseListener(new MouseAdapter() {
            @Override
            public void mouseClicked(MouseEvent event) {
                nodeAt(event.getX(), event.getY()).ifPresent(node -> onClick.accept(node,
                        event.isControlDown() || event.isShiftDown() || event.isMetaDown()));
            }
        });
    }

    void show(ClusterView newView, Set<NodeId> newSelection) {
        view = newView;
        selection = Set.copyOf(newSelection);
        component.repaint();
    }

    /** Node centers on a circle, n1 at the top, clockwise. */
    TreeMap<NodeId, Point> layout() {
        var centers = new TreeMap<NodeId, Point>();
        List<NodeView> nodes = view.nodes();
        int width = Math.max(component.getWidth(), 2 * RADIUS + 20);
        int height = Math.max(component.getHeight(), 2 * RADIUS + 60);
        double cx = width / 2.0;
        double cy = (height - 30) / 2.0 + 10;
        double ring = Math.max(10, Math.min(width, height - 30) / 2.0 - RADIUS - 24);
        for (int i = 0; i < nodes.size(); i++) {
            double angle = -Math.PI / 2 + 2 * Math.PI * i / nodes.size();
            centers.put(nodes.get(i).id(), new Point((int) Math.round(cx + ring * Math.cos(angle)),
                    (int) Math.round(cy + ring * Math.sin(angle))));
        }
        return centers;
    }

    /** The node whose circle contains the point, if any. */
    Optional<NodeId> nodeAt(int x, int y) {
        for (Map.Entry<NodeId, Point> center : layout().entrySet()) {
            if (center.getValue().distanceSq(x, y) <= (double) RADIUS * RADIUS) {
                return Optional.of(center.getKey());
            }
        }
        return Optional.empty();
    }

    /** True when a partition separates the two nodes: exactly one of them is on its side. */
    static boolean isCut(List<NodeId> side, NodeId first, NodeId second) {
        return !side.isEmpty() && side.contains(first) != side.contains(second);
    }

    static Color colorOf(NodeView.Status status) {
        return switch (status) {
            case LEADER -> LEADER;
            case CANDIDATE -> CANDIDATE;
            case PRE_CANDIDATE -> PRE_CANDIDATE;
            case FOLLOWER -> FOLLOWER;
            case DOWN -> DOWN;
        };
    }

    private void draw(Graphics2D g) {
        g.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON);
        g.setRenderingHint(RenderingHints.KEY_TEXT_ANTIALIASING, RenderingHints.VALUE_TEXT_ANTIALIAS_ON);
        g.setColor(BACKGROUND);
        g.fillRect(0, 0, component.getWidth(), component.getHeight());
        TreeMap<NodeId, Point> centers = layout();
        paintLinks(g, centers);
        for (MessageView message : view.inFlight()) {
            paintMessage(g, centers, message);
        }
        for (NodeView node : view.nodes()) {
            paintNode(g, centers.get(node.id()), node);
        }
        paintLegend(g);
    }

    private void paintLinks(Graphics2D g, TreeMap<NodeId, Point> centers) {
        List<NodeId> side = view.partitionSide();
        Stroke solid = new BasicStroke(1.5f);
        Stroke dashed = new BasicStroke(2f, BasicStroke.CAP_BUTT, BasicStroke.JOIN_MITER, 10f, new float[] {6f, 5f}, 0f);
        for (Map.Entry<NodeId, Point> from : centers.entrySet()) {
            for (Map.Entry<NodeId, Point> to : centers.tailMap(from.getKey(), false).entrySet()) {
                boolean cut = isCut(side, from.getKey(), to.getKey());
                g.setColor(cut ? CUT : LINK);
                g.setStroke(cut ? dashed : solid);
                g.drawLine(from.getValue().x, from.getValue().y, to.getValue().x, to.getValue().y);
            }
        }
        g.setStroke(solid);
    }

    private void paintMessage(Graphics2D g, Map<NodeId, Point> centers, MessageView message) {
        Point from = centers.get(message.source());
        Point to = centers.get(message.destination());
        if (from == null || to == null) {
            return;
        }
        // Travel from the edge of the source circle to the edge of the destination circle.
        double dx = to.x - from.x;
        double dy = to.y - from.y;
        double length = Math.max(1, Math.hypot(dx, dy));
        double start = RADIUS / length;
        double t = start + (1 - 2 * start) * message.progress();
        int x = (int) Math.round(from.x + dx * t);
        int y = (int) Math.round(from.y + dy * t);
        g.setColor(messageColor(message.kind()));
        int size = message.kind().startsWith("AppendEntries+") ? 12 : 8;
        g.fillOval(x - size / 2, y - size / 2, size, size);
    }

    /** Message dots by kind: votes (including pre-votes), appends, replies, and anything else. */
    static Color messageColor(String kind) {
        if (kind.startsWith("AppendEntries")) {
            return APPEND;
        }
        return switch (kind) {
            case "RequestVote", "VoteReply", "PreVote", "PreVoteReply" -> VOTE;
            case "AppendReply" -> REPLY;
            default -> INPUT_OTHER;
        };
    }

    private void paintNode(Graphics2D g, Point center, NodeView node) {
        g.setColor(colorOf(node.status()));
        g.fillOval(center.x - RADIUS, center.y - RADIUS, 2 * RADIUS, 2 * RADIUS);
        if (selection.contains(node.id())) {
            g.setColor(Color.BLACK);
            g.setStroke(new BasicStroke(4f));
            g.drawOval(center.x - RADIUS - 4, center.y - RADIUS - 4, 2 * RADIUS + 8, 2 * RADIUS + 8);
            g.setStroke(new BasicStroke(1.5f));
        }
        g.setColor(node.status() == NodeView.Status.LEADER ? Color.BLACK : Color.WHITE);
        g.setFont(g.getFont().deriveFont(Font.BOLD, 15f));
        centered(g, node.id().toString(), center.x, center.y - 4);
        g.setFont(g.getFont().deriveFont(Font.PLAIN, 11f));
        String detail = node.status() == NodeView.Status.DOWN ? "down" : "term " + node.term();
        centered(g, detail, center.x, center.y + 12);
        g.setColor(Color.DARK_GRAY);
        // With a snapshot (ADR-0020): "log 32+5", the snapshot's index plus the entries kept after it.
        String log = (node.snapshotIndex() == 0 ? "" : node.snapshotIndex() + "+") + node.log().size();
        centered(g, "log " + log + " · commit " + node.commitIndex(), center.x, center.y + RADIUS + 16);
    }

    /** The legend's name for a status, for example {@code pre-candidate}. */
    static String legendLabel(NodeView.Status status) {
        return status.name().toLowerCase(Locale.ROOT).replace('_', '-');
    }

    private void paintLegend(Graphics2D g) {
        g.setFont(g.getFont().deriveFont(Font.PLAIN, 11f));
        int x = 10;
        int y = component.getHeight() - 12;
        for (NodeView.Status status : NodeView.Status.values()) {
            g.setColor(colorOf(status));
            g.fillOval(x, y - 9, 10, 10);
            g.setColor(Color.DARK_GRAY);
            String label = legendLabel(status);
            g.drawString(label, x + 14, y);
            x += 24 + g.getFontMetrics().stringWidth(label);
        }
        List<String> kinds = List.of("vote", "append", "reply");
        List<Color> colors = List.of(VOTE, APPEND, REPLY);
        for (int i = 0; i < kinds.size(); i++) {
            g.setColor(colors.get(i));
            g.fillOval(x, y - 7, 7, 7);
            g.setColor(Color.DARK_GRAY);
            g.drawString(kinds.get(i), x + 11, y);
            x += 22 + g.getFontMetrics().stringWidth(kinds.get(i));
        }
        g.setFont(g.getFont().deriveFont(Font.BOLD, 13f));
        g.drawString("t=" + view.now().ticks(), 10, 18);
    }

    private static void centered(Graphics2D g, String text, int x, int y) {
        FontMetrics metrics = g.getFontMetrics();
        g.drawString(text, x - metrics.stringWidth(text) / 2, y + metrics.getAscent() / 2 - 1);
    }
}
