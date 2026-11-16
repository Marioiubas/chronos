package chronos.ui;

import chronos.visualization.TimeAxis;
import java.awt.BorderLayout;
import java.awt.Component;
import java.awt.Container;
import java.awt.Dimension;
import java.awt.FlowLayout;
import java.awt.Font;
import java.awt.Graphics2D;
import java.awt.Point;
import java.awt.image.BufferedImage;
import java.util.List;
import javax.swing.BorderFactory;
import javax.swing.JButton;
import javax.swing.JComponent;
import javax.swing.JLabel;
import javax.swing.JPanel;
import javax.swing.JScrollPane;
import javax.swing.JSeparator;
import javax.swing.JTabbedPane;
import javax.swing.JTextArea;
import javax.swing.JTextField;
import javax.swing.ScrollPaneConstants;
import javax.swing.SwingConstants;
import javax.swing.Timer;

/**
 * The whole laboratory view (ADR-0010): toolbar, cluster canvas, inspector, the time axis (ADR-0037) with its
 * readout and zoom, event log, and the current script, all redrawn from the controller's latest view. It does not
 * need a frame, so it can be laid out and painted without a display ({@link #snapshot}).
 *
 * <p>Play is a {@link Timer} on the Event Dispatch Thread that advances one tick per
 * firing: wall-clock time only decides when the next tick is requested.
 */
public final class LabPanel {
    /** Milliseconds between ticks while playing. */
    static final int PLAY_DELAY_MS = 120;
    /** Text rows of the event log and the script, fewer since the time axis sits above them (ADR-0037). */
    static final int EVENT_ROWS = 6;
    /**
     * The time axis asks for room for this many lanes at most and scrolls beyond them, so that many clients do not
     * make the window taller than a screen (ADR-0037).
     */
    static final int AXIS_LANES = 10;

    private final LabController controller;
    private final JPanel root = new JPanel(new BorderLayout());
    private final ClusterCanvas canvas;
    private final Inspector inspector = new Inspector();
    private final JTextArea events = new JTextArea(EVENT_ROWS, 90);
    private final JScrollPane eventsScroll = new JScrollPane(events);
    private final JTextArea script = new JTextArea(EVENT_ROWS, 90);
    /** ADR-0037: the run on a time axis, above the event log; a click moves the run to a tick. */
    private final TimeAxisCanvas axis;
    /** The axis scrolls beyond {@link #AXIS_LANES} lanes. */
    private final JScrollPane axisScroll;
    /** ADR-0037: the tick under the pointer, or the current one, described in one line. */
    private final JLabel readout = new JLabel(" ");
    /** The tick under the pointer, or -1 when the pointer is not over the plot. */
    private long hovered = -1;
    /** The axis drawn last, which the readout describes while the pointer moves. */
    private TimeAxis shownAxis;
    final JButton zoomIn = new JButton("Zoom in");
    final JButton zoomOut = new JButton("Zoom out");
    private final JLabel clock = new JLabel();
    /**
     * The clock, the run's buttons, the faults, and the command; as many rows as they need at the window's width, so a
     * longer clock label wraps the last button onto a row that is shown (the v1.27 build audit's B27-m2).
     */
    private final JPanel toolbar = new JPanel(new ToolbarLayout(6, 4));
    private final JLabel message = new JLabel(" ");
    private final Timer timer = new Timer(PLAY_DELAY_MS, event -> playTick());
    final JButton step = new JButton("Step");
    final JButton stepTen = new JButton("+10");
    final JButton play = new JButton("Play");
    final JButton rewind = new JButton("Rewind 10");
    final JButton reset = new JButton("Reset");
    final JButton crash = new JButton("Crash");
    final JButton recover = new JButton("Recover");
    final JButton partition = new JButton("Partition");
    final JButton heal = new JButton("Heal");
    final JButton transfer = new JButton("Transfer here");
    /** ADR-0033: a transfer to a target the leader chooses, handed to the leader; in the inspector. */
    final JButton transferAuto = new JButton("Transfer (auto)");
    final JTextField command = new JTextField("x=1", 8);
    final JButton toLeader = new JButton("Send to leader");
    final JButton toSelected = new JButton("Send to selected");
    /** ADR-0024: the selected server's clock rate, in parts per thousand, set from the inspector. */
    final JTextField rate = new JTextField("500", 4);
    final JButton setClock = new JButton("Set clock");
    /** ADR-0026: membership changes for the selected server, handed to the leader. */
    final JButton addServer = new JButton("Add to cluster");
    final JButton removeServer = new JButton("Remove from cluster");
    /** ADR-0039: writes the run the window holds as a run file, where {@code lab out=FILE} said. */
    final JButton saveRun = new JButton("Save run");

    public LabPanel(LabController controller) {
        this.controller = controller;
        this.canvas = new ClusterCanvas(controller.view());
        canvas.onNodeClick(controller::select);
        this.shownAxis = controller.axis();
        this.axis = new TimeAxisCanvas(shownAxis, controller.view().now().ticks());
        // The view fills the viewport's width (it is not Scrollable); the pane asks for at most AXIS_LANES lanes.
        this.axisScroll = new JScrollPane(axis.component(), ScrollPaneConstants.VERTICAL_SCROLLBAR_AS_NEEDED,
                ScrollPaneConstants.HORIZONTAL_SCROLLBAR_NEVER) {
            @Override
            public Dimension getPreferredSize() {
                Dimension preferred = super.getPreferredSize();
                return new Dimension(preferred.width, Math.min(preferred.height, TimeAxisCanvas.height(AXIS_LANES)));
            }
        };
        axisScroll.setBorder(BorderFactory.createEmptyBorder());
        axisScroll.getVerticalScrollBar().setUnitIncrement(TimeAxisCanvas.ROW);
        axis.onTick(controller::goTo);
        axis.onHover(tick -> {
            hovered = tick;
            showReadout();
        });
        zoomIn.addActionListener(event -> axis.zoomIn());
        zoomOut.addActionListener(event -> axis.zoomOut());
        step.addActionListener(event -> controller.step(1));
        stepTen.addActionListener(event -> controller.step(10));
        play.addActionListener(event -> togglePlay());
        rewind.addActionListener(event -> controller.rewind(10));
        reset.addActionListener(event -> controller.reset());
        crash.addActionListener(event -> controller.crashSelected());
        recover.addActionListener(event -> controller.recoverSelected());
        partition.addActionListener(event -> controller.partitionSelected());
        heal.addActionListener(event -> controller.heal());
        transfer.addActionListener(event -> controller.transferToSelected());
        transferAuto.addActionListener(event -> controller.transferAuto());
        toLeader.addActionListener(event -> controller.sendToLeader(command.getText()));
        toSelected.addActionListener(event -> controller.sendToSelected(command.getText()));
        setClock.addActionListener(event -> controller.setClockOfSelected(rate.getText()));
        addServer.addActionListener(event -> controller.addSelected());
        removeServer.addActionListener(event -> controller.removeSelected());
        saveRun.addActionListener(event -> controller.save());
        inspector.addControlRow(new JLabel("rate /1000"), rate, setClock);
        inspector.addControlRow(addServer, removeServer);
        // ADR-0033: beside the membership controls, since the toolbar is full at 1440 pixels.
        inspector.addControlRow(transferAuto);
        // ADR-0039: the run as a whole, beside the other inspector controls.
        inspector.addControlRow(saveRun);
        controller.addListener(this::refresh);

        clock.setFont(clock.getFont().deriveFont(Font.BOLD, 14f));
        toolbar.add(clock);
        for (JComponent control : List.of(step, stepTen, play, rewind, reset, separator(), crash, recover,
                partition, heal, transfer, separator(), new JLabel("command"), command, toLeader, toSelected)) {
            toolbar.add(control);
        }
        for (JTextArea area : List.of(events, script)) {
            area.setEditable(false);
            area.setFont(new Font(Font.MONOSPACED, Font.PLAIN, 12));
        }
        var tabs = new JTabbedPane();
        tabs.addTab("Events", eventsScroll);
        tabs.addTab("Script", new JScrollPane(script));
        var axisBar = new JPanel(new BorderLayout(6, 0));
        readout.setFont(new Font(Font.MONOSPACED, Font.PLAIN, 12));
        readout.setBorder(BorderFactory.createEmptyBorder(0, 8, 0, 0));
        axisBar.add(readout, BorderLayout.CENTER);
        var zoom = new JPanel(new FlowLayout(FlowLayout.RIGHT, 4, 2));
        zoom.add(zoomIn);
        zoom.add(zoomOut);
        axisBar.add(zoom, BorderLayout.EAST);
        var timeline = new JPanel(new BorderLayout());
        timeline.add(axisScroll, BorderLayout.CENTER);
        timeline.add(axisBar, BorderLayout.SOUTH);
        var south = new JPanel(new BorderLayout());
        south.add(timeline, BorderLayout.NORTH);
        south.add(tabs, BorderLayout.CENTER);
        message.setBorder(BorderFactory.createEmptyBorder(3, 8, 3, 8));
        south.add(message, BorderLayout.SOUTH);
        root.add(toolbar, BorderLayout.NORTH);
        root.add(canvas.component(), BorderLayout.CENTER);
        root.add(inspector.component(), BorderLayout.EAST);
        root.add(south, BorderLayout.SOUTH);
        refresh();
    }

    public JComponent component() {
        return root;
    }

    /** Lays the panel out at the given size and paints it into an image; needs no display. */
    public BufferedImage snapshot(int width, int height) {
        root.setSize(width, height);
        layOut(root);
        // Without a display nothing scrolls by itself: show the newest events, as the window does.
        var viewport = eventsScroll.getViewport();
        viewport.setViewPosition(new Point(0, Math.max(0,
                viewport.getViewSize().height - viewport.getExtentSize().height)));
        var image = new BufferedImage(width, height, BufferedImage.TYPE_INT_RGB);
        Graphics2D graphics = image.createGraphics();
        try {
            root.paint(graphics);
        } finally {
            graphics.dispose();
        }
        return image;
    }

    boolean playing() {
        return timer.isRunning();
    }

    void togglePlay() {
        if (timer.isRunning()) {
            timer.stop();
        } else {
            timer.start();
        }
        refresh();
    }

    /** One timer firing: one tick. Playing stops by itself if the run fails. */
    void playTick() {
        controller.step(1);
        if (controller.view().failed() && timer.isRunning()) {
            togglePlay();
        }
    }

    ClusterCanvas canvas() {
        return canvas;
    }

    Inspector inspector() {
        return inspector;
    }

    TimeAxisCanvas axis() {
        return axis;
    }

    /** The toolbar, for layout checks. */
    JComponent toolbar() {
        return toolbar;
    }

    /** The scroll pane around the time axis, for layout checks. */
    JScrollPane axisScroll() {
        return axisScroll;
    }

    String readoutText() {
        return readout.getText();
    }

    String eventsText() {
        return events.getText();
    }

    /** The event log's scroll pane, for layout checks. */
    JComponent eventsArea() {
        return eventsScroll;
    }

    String scriptText() {
        return script.getText();
    }

    String messageText() {
        return message.getText();
    }

    private void refresh() {
        var view = controller.view();
        canvas.show(view, controller.selection());
        shownAxis = controller.axis();
        axis.show(shownAxis, view.now().ticks());
        showReadout();
        inspector.show(view, controller.selection());
        clock.setText("t=" + view.now().ticks() + "   leader " + view.leader().map(Object::toString).orElse("none"));
        events.setText(String.join("\n", view.recentEvents()));
        events.setCaretPosition(events.getDocument().getLength());
        script.setText(controller.script());
        String text = view.failed() ? "The run failed: rewind or reset. " + controller.message() : controller.message();
        message.setText(text.isEmpty() ? " " : text);
        boolean running = !view.failed();
        step.setEnabled(running);
        stepTen.setEnabled(running);
        play.setEnabled(running || timer.isRunning());
        play.setText(timer.isRunning() ? "Pause" : "Play");
        crash.setEnabled(controller.canCrash());
        recover.setEnabled(controller.canRecover());
        partition.setEnabled(controller.canPartition());
        heal.setEnabled(controller.canHeal());
        transfer.setEnabled(controller.canTransferToSelected());
        transferAuto.setEnabled(controller.canTransferAuto());
        toLeader.setEnabled(running && view.leader().isPresent());
        toSelected.setEnabled(controller.canSendToSelected());
        setClock.setEnabled(controller.canSetClock());
        addServer.setEnabled(controller.canAddSelected());
        removeServer.setEnabled(controller.canRemoveSelected());
        saveRun.setEnabled(controller.canSave());
    }

    /**
     * The readout describes the tick under the pointer, or the current tick when the pointer is elsewhere or past the
     * axis's last tick; a tick of the recording ahead is marked {@code ahead} (ADR-0037).
     */
    private void showReadout() {
        long now = controller.view().now().ticks();
        long tick = hovered >= 0 && hovered <= shownAxis.end() ? hovered : now;
        readout.setText((tick > now ? "ahead " : "") + shownAxis.describe(tick));
    }

    private static JComponent separator() {
        var separator = new JSeparator(SwingConstants.VERTICAL);
        separator.setPreferredSize(new Dimension(2, 22));
        return separator;
    }

    /** Headless layout: every container lays out its children at their assigned sizes. */
    private static void layOut(Component component) {
        if (component instanceof Container container) {
            container.doLayout();
            for (Component child : container.getComponents()) {
                layOut(child);
            }
        }
    }
}
