package chronos.ui;

import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import chronos.visualization.NodeView;
import chronos.visualization.TimeAxis;
import java.awt.Color;
import java.awt.Graphics2D;
import java.awt.Dimension;
import java.awt.Point;
import java.awt.Rectangle;
import java.awt.event.MouseEvent;
import java.awt.image.BufferedImage;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.lang.reflect.InvocationTargetException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.List;
import java.util.Optional;
import java.util.OptionalLong;
import java.util.Set;
import javax.swing.JComponent;
import javax.swing.SwingUtilities;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** Swing components on the Event Dispatch Thread, painted into images: no display needed. */
public final class LabPanelTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);

    public static List<TestCase> cases() {
        var suite = new LabPanelTest();
        return List.of(
                new TestCase("LabPanelTest.canvasPaintsEachStatusAndFindsNodes", () -> onEdt(suite::canvasPaintsEachStatusAndFindsNodes)),
                new TestCase("LabPanelTest.eachStatusHasItsOwnColorAndCutsSeparateSides", () -> onEdt(suite::eachStatusHasItsOwnColorAndCutsSeparateSides)),
                new TestCase("LabPanelTest.buttonsDriveTheControllerAndRefreshEveryPart", () -> onEdt(suite::buttonsDriveTheControllerAndRefreshEveryPart)),
                new TestCase("LabPanelTest.playAdvancesOneTickPerTimerFiring", () -> onEdt(suite::playAdvancesOneTickPerTimerFiring)),
                new TestCase("LabPanelTest.inspectorShowsTheSelectedLog", () -> onEdt(suite::inspectorShowsTheSelectedLog)),
                new TestCase("LabPanelTest.snapshotLaysOutAndPaintsWithoutADisplay", () -> onEdt(suite::snapshotLaysOutAndPaintsWithoutADisplay)),
                new TestCase("LabPanelTest.clientsAreSquaresAndTheInspectorListsTheirOperations", () -> onEdt(suite::clientsAreSquaresAndTheInspectorListsTheirOperations)),
                new TestCase("LabPanelTest.aClientsSessionAndItsExpiryAreShown", () -> onEdt(suite::aClientsSessionAndItsExpiryAreShown)),
                new TestCase("LabPanelTest.aServersClockAndLeaseAreShownAndSet", () -> onEdt(suite::aServersClockAndLeaseAreShownAndSet)),
                new TestCase("LabPanelTest.theMembershipIsShownAndChangedFromTheInspector", () -> onEdt(suite::theMembershipIsShownAndChangedFromTheInspector)),
                new TestCase("LabPanelTest.theAutomaticTransferSitsInTheInspector", () -> onEdt(suite::theAutomaticTransferSitsInTheInspector)),
                new TestCase("LabPanelTest.theTimeAxisPaintsLanesCutsActionsMarksAndTheCurrentTick", () -> onEdt(suite::theTimeAxisPaintsLanesCutsActionsMarksAndTheCurrentTick)),
                new TestCase("LabPanelTest.aClickOnTheAxisMovesTheRunAndTheReadoutDescribesTheTick", () -> onEdt(suite::aClickOnTheAxisMovesTheRunAndTheReadoutDescribesTheTick)),
                new TestCase("LabPanelTest.zoomShowsFewerTicksAroundTheCurrentOneAndBack", () -> onEdt(suite::zoomShowsFewerTicksAroundTheCurrentOneAndBack)),
                new TestCase("LabPanelTest.theAxisScrollsBeyondTenLanesAndTheWindowFitsTheScreen", () -> onEdt(suite::theAxisScrollsBeyondTenLanesAndTheWindowFitsTheScreen)),
                new TestCase("LabPanelTest.theAxisEdgesFadeMarksAndLabelTermsAsTheAdrSays", () -> onEdt(suite::theAxisEdgesFadeMarksAndLabelTermsAsTheAdrSays)),
                new TestCase("LabPanelTest.theToolbarGrowsARowWhenItsClockNoLongerFits", () -> onEdt(suite::theToolbarGrowsARowWhenItsClockNoLongerFits))
        );
    }

    /** Runs a test body on the Event Dispatch Thread and rethrows its failure here. */
    private static void onEdt(Runnable body) {
        try {
            SwingUtilities.invokeAndWait(body);
        } catch (InvocationTargetException failed) {
            if (failed.getCause() instanceof RuntimeException runtime) {
                throw runtime;
            }
            if (failed.getCause() instanceof Error error) {
                throw error;
            }
            throw new IllegalStateException(failed.getCause());
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
            throw new IllegalStateException(interrupted);
        }
    }

    /** n1 leads term 1 from t=27; at t=30 n3 is crashed and n2 selected. */
    private static LabController atThirtyWithN3Down() {
        var controller = new LabController(new LabSession(LabSetup.DEFAULT));
        controller.step(30);
        controller.select(N3, false);
        controller.crashSelected();
        controller.select(N2, false);
        return controller;
    }

    private static BufferedImage paint(ClusterCanvas canvas, int width, int height) {
        canvas.component().setSize(width, height);
        var image = new BufferedImage(width, height, BufferedImage.TYPE_INT_RGB);
        Graphics2D graphics = image.createGraphics();
        canvas.component().paint(graphics);
        graphics.dispose();
        return image;
    }

    private void canvasPaintsEachStatusAndFindsNodes() {
        var controller = atThirtyWithN3Down();
        var canvas = new ClusterCanvas(controller.view());
        canvas.show(controller.view(), controller.selection());
        var image = paint(canvas, 640, 520);
        var centers = canvas.layout();
        for (NodeView node : controller.view().nodes()) {
            Point center = centers.get(node.id());
            // Inside the circle, above the label text.
            assertEquals(ClusterCanvas.colorOf(node.status()).getRGB(), image.getRGB(center.x, center.y - 24));
            assertEquals(Optional.of(node.id()), canvas.nodeAt(center.x + 20, center.y + 20));
        }
        assertEquals(ClusterCanvas.LEADER.getRGB(), image.getRGB(centers.get(N1).x, centers.get(N1).y - 24));
        assertEquals(ClusterCanvas.DOWN.getRGB(), image.getRGB(centers.get(N3).x, centers.get(N3).y - 24));
        // The selected node (n2) gets a black ring just outside its circle.
        Point n2 = centers.get(N2);
        assertEquals(Color.BLACK.getRGB(), image.getRGB(n2.x, n2.y - 38));
        assertEquals(ClusterCanvas.BACKGROUND.getRGB(), image.getRGB(n2.x, n2.y - 60));
        assertEquals(Optional.empty(), canvas.nodeAt(2, 2));
        // n1 sits at the top of the circle, the others clockwise.
        assertTrue(centers.get(N1).y < centers.get(N2).y && centers.get(N2).x > centers.get(N1).x);
    }

    private void eachStatusHasItsOwnColorAndCutsSeparateSides() {
        assertEquals(ClusterCanvas.LEADER, ClusterCanvas.colorOf(NodeView.Status.LEADER));
        assertEquals(ClusterCanvas.CANDIDATE, ClusterCanvas.colorOf(NodeView.Status.CANDIDATE));
        assertEquals(ClusterCanvas.FOLLOWER, ClusterCanvas.colorOf(NodeView.Status.FOLLOWER));
        assertEquals(ClusterCanvas.DOWN, ClusterCanvas.colorOf(NodeView.Status.DOWN));
        assertEquals(ClusterCanvas.PRE_CANDIDATE, ClusterCanvas.colorOf(NodeView.Status.PRE_CANDIDATE));
        assertEquals(5, Set.of(ClusterCanvas.LEADER, ClusterCanvas.CANDIDATE, ClusterCanvas.PRE_CANDIDATE,
                ClusterCanvas.FOLLOWER, ClusterCanvas.DOWN).size());
        // With PreVote, n1 is still a pre-candidate at t=24 (it asked at t=23; replies arrive at t=27).
        var preVote = new LabController(new LabSession(LabSetup.DEFAULT.withPreVote(true)));
        preVote.step(24);
        assertEquals(NodeView.Status.PRE_CANDIDATE, preVote.view().node(N1).status());
        var preVoteCanvas = new ClusterCanvas(preVote.view());
        var preVoteImage = paint(preVoteCanvas, 640, 520);
        var preVoteCenter = preVoteCanvas.layout().get(N1);
        assertEquals(ClusterCanvas.PRE_CANDIDATE.getRGB(), preVoteImage.getRGB(preVoteCenter.x, preVoteCenter.y - 24));
        // At t=24 n1, n4, and n5 are candidates and n2, n3 followers: the pixels use the fixed colors.
        var controller = new LabController(new LabSession(LabSetup.DEFAULT));
        controller.step(24);
        var canvas = new ClusterCanvas(controller.view());
        var image = paint(canvas, 640, 520);
        var centers = canvas.layout();
        assertEquals(ClusterCanvas.CANDIDATE.getRGB(), image.getRGB(centers.get(N1).x, centers.get(N1).y - 24));
        assertEquals(ClusterCanvas.FOLLOWER.getRGB(), image.getRGB(centers.get(N2).x, centers.get(N2).y - 24));
        assertEquals("pre-candidate", ClusterCanvas.legendLabel(NodeView.Status.PRE_CANDIDATE));
        assertEquals("leader", ClusterCanvas.legendLabel(NodeView.Status.LEADER));
        // Message dots: pre-votes are vote traffic like real votes (ADR-0012).
        for (String kind : List.of("RequestVote", "VoteReply", "PreVote", "PreVoteReply")) {
            assertEquals(ClusterCanvas.VOTE, ClusterCanvas.messageColor(kind));
        }
        assertEquals(ClusterCanvas.APPEND, ClusterCanvas.messageColor("AppendEntries"));
        assertEquals(ClusterCanvas.APPEND, ClusterCanvas.messageColor("AppendEntries+3"));
        assertEquals(ClusterCanvas.REPLY, ClusterCanvas.messageColor("AppendReply"));
        assertEquals(ClusterCanvas.INPUT_OTHER, ClusterCanvas.messageColor("Rumor"));
        assertEquals(4, Set.of(ClusterCanvas.VOTE, ClusterCanvas.APPEND, ClusterCanvas.REPLY,
                ClusterCanvas.INPUT_OTHER).size());
        // A partition cuts exactly the links between its sides.
        var side = List.of(N1, N2);
        assertTrue(ClusterCanvas.isCut(side, N1, N3));
        assertTrue(ClusterCanvas.isCut(side, N3, N2));
        assertFalse(ClusterCanvas.isCut(side, N1, N2));
        assertFalse(ClusterCanvas.isCut(side, N3, new NodeId(4)));
        assertFalse(ClusterCanvas.isCut(List.of(), N1, N3));
    }

    private void buttonsDriveTheControllerAndRefreshEveryPart() {
        var controller = new LabController(new LabSession(LabSetup.DEFAULT));
        var panel = new LabPanel(controller);
        assertFalse(panel.crash.isEnabled());
        assertFalse(panel.toLeader.isEnabled());
        panel.step.doClick();
        assertEquals(1L, controller.view().now().ticks());
        panel.stepTen.doClick();
        panel.stepTen.doClick();
        panel.stepTen.doClick();
        assertEquals(31L, controller.view().now().ticks());
        assertTrue(panel.toLeader.isEnabled());
        controller.select(N2, false);
        assertTrue(panel.crash.isEnabled());
        assertFalse(panel.recover.isEnabled());
        panel.crash.doClick();
        assertEquals(NodeView.Status.DOWN, controller.view().node(N2).status());
        assertEquals("Node n2", panel.inspector().heading());
        assertEquals("down", panel.inspector().value("status"));
        assertEquals("Crashed n2", panel.messageText());
        assertTrue(panel.scriptText().contains("t=31 crash n2\nt=31 end"));
        assertTrue(panel.eventsText().endsWith("t=31 CRASH n2"));
        assertTrue(panel.recover.isEnabled());
        assertFalse(panel.crash.isEnabled());
        panel.command.setText("x=1");
        panel.toLeader.doClick();
        assertEquals("Sent x=1 to n1", panel.messageText());
        assertTrue(panel.partition.isEnabled());
        panel.partition.doClick();
        assertTrue(panel.heal.isEnabled());
        panel.heal.doClick();
        assertFalse(panel.heal.isEnabled());
        // ADR-0019: with n2 selected and n1 leading, the leader hands over to it.
        controller.select(N2, false);
        panel.recover.doClick();
        assertTrue(panel.transfer.isEnabled());
        panel.transfer.doClick();
        assertEquals("Asked n1 to transfer to n2", panel.messageText());
        assertTrue(panel.scriptText().contains("t=31 transfer n1 n2\nt=31 end"));
        // n2 has just recovered, so n1 starts by catching it up: the event log shows both.
        assertTrue(panel.eventsText().contains("t=31 NOTE n1 TransferStarted[term=1, target=n2]\nt=31 SENT"));
        panel.rewind.doClick();
        assertEquals(21L, controller.view().now().ticks());
        assertFalse(panel.transfer.isEnabled());
        panel.reset.doClick();
        assertEquals(0L, controller.view().now().ticks());
    }

    private void theAutomaticTransferSitsInTheInspector() {
        // ADR-0033: enabled once a node leads; it hands the leader an automatic transfer, recorded as transfer NODE auto.
        var controller = new LabController(new LabSession(LabSetup.DEFAULT));
        var panel = new LabPanel(controller);
        assertFalse(panel.transferAuto.isEnabled());
        controller.step(30);
        assertTrue(panel.transferAuto.isEnabled());
        panel.transferAuto.doClick();
        assertEquals("Asked n1 to transfer to a target it chooses", panel.messageText());
        assertTrue(panel.scriptText().contains("t=30 transfer n1 auto\nt=30 end"));
        assertTrue(panel.eventsText().contains("t=30 NOTE n1 TransferStarted[term=1, target=n2]"));
        // In the inspector beside the membership controls: the toolbar is full at 1440 pixels.
        assertTrue(SwingUtilities.isDescendingFrom(panel.transferAuto, panel.inspector().component()));
    }

    private void playAdvancesOneTickPerTimerFiring() {
        var controller = new LabController(new LabSession(LabSetup.DEFAULT));
        var panel = new LabPanel(controller);
        assertFalse(panel.playing());
        panel.play.doClick();
        assertTrue(panel.playing());
        assertEquals("Pause", panel.play.getText());
        panel.playTick();
        panel.playTick();
        panel.playTick();
        assertEquals(3L, controller.view().now().ticks());
        panel.play.doClick();
        assertFalse(panel.playing());
        assertEquals("Play", panel.play.getText());
    }

    private void inspectorShowsTheSelectedLog() {
        var controller = new LabController(new LabSession(LabSetup.DEFAULT));
        var panel = new LabPanel(controller);
        assertEquals("Select a node", panel.inspector().heading());
        controller.step(40);
        controller.sendToLeader("x=1");
        controller.step(5);
        controller.select(N1, false);
        var inspector = panel.inspector();
        assertEquals("leader", inspector.value("status"));
        assertEquals("1", inspector.value("term"));
        assertEquals("2", inspector.value("commit"));
        assertEquals(2, inspector.rows());
        assertEquals(List.of(2L, 1L, "x=1", "yes"),
                List.of(inspector.cell(1, 0), inspector.cell(1, 1), inspector.cell(1, 2), inspector.cell(1, 3)));
        assertEquals("-", inspector.value("snapshot"));
        // ADR-0020: with a threshold of 1 the leader has compacted both entries; the rows keep absolute indexes.
        var compacting = new LabController(new LabSession(LabSetup.DEFAULT.withSnapshotThreshold(1)));
        var compactingPanel = new LabPanel(compacting);
        compacting.step(40);
        compacting.sendToLeader("x=1");
        compacting.step(5);
        compacting.sendToLeader("y=2");
        compacting.select(N1, false);
        assertEquals("2", compactingPanel.inspector().value("snapshot"));
        assertEquals("2", compactingPanel.inspector().value("applied"));
        assertEquals(List.of(3L, "y=2"), List.of(compactingPanel.inspector().cell(0, 0), compactingPanel.inspector().cell(0, 2)));
        controller.select(N2, true);
        assertEquals("2 nodes selected", inspector.heading());
        assertEquals(0, inspector.rows());
        assertEquals("", inspector.value("term"));
    }

    private void snapshotLaysOutAndPaintsWithoutADisplay() {
        var controller = atThirtyWithN3Down();
        var panel = new LabPanel(controller);
        var image = panel.snapshot(1280, 800);
        assertEquals(1280, image.getWidth());
        assertEquals(800, image.getHeight());
        // The canvas got a real place in the layout, so its leader is painted where expected.
        var canvas = panel.canvas().component();
        assertTrue(canvas.getWidth() > 400 && canvas.getHeight() > 300);
        Point n1 = panel.canvas().layout().get(N1);
        assertEquals(ClusterCanvas.LEADER.getRGB(), image.getRGB(canvas.getX() + n1.x, canvas.getY() + n1.y - 24));
        // The inspector sits to the right of the canvas.
        assertTrue(panel.inspector().component().getX() >= canvas.getX() + canvas.getWidth());
    }

    private void clientsAreSquaresAndTheInspectorListsTheirOperations() {
        // As in the lab-clients script: n6 writes x=1 at t=50, and n7 reads x at its home n2 at t=60 (answered t=72).
        var n6 = new NodeId(6);
        var n7 = new NodeId(7);
        var controller = new LabController(new LabSession(LabSetup.DEFAULT.withClients(2, ReadMode.FOLLOWER, 1)));
        var panel = new LabPanel(controller);
        controller.step(50);
        controller.select(n6, false);
        controller.sendToSelected("x=1");
        controller.step(10);
        controller.select(n7, false);
        controller.sendToSelected("?x");
        controller.step(20);
        var canvas = new ClusterCanvas(controller.view());
        canvas.show(controller.view(), controller.selection());
        var image = paint(canvas, 640, 520);
        var centers = canvas.layout();
        for (NodeId client : List.of(n6, n7)) {
            Point center = centers.get(client);
            // Inside the square, beside its text; every client sits below every server.
            assertEquals(ClusterCanvas.CLIENT.getRGB(), image.getRGB(center.x - 16, center.y - 16));
            assertEquals(Optional.of(client), canvas.nodeAt(center.x + 18, center.y + 18));
            for (NodeView node : controller.view().nodes()) {
                assertTrue(centers.get(node.id()).y < center.y);
            }
            // The square (half side 22) and the line 12 pixels under it stay above the legend's strip, the bottom 30.
            assertTrue(center.y + 22 + 12 < 520 - 30);
        }
        assertEquals("?x = 1 @2", ClusterCanvas.clientLine(controller.view().client(n7)));
        // The inspector shows the client's fields and operations, and the server's again once one is selected.
        var inspector = panel.inspector();
        assertEquals("Client n7", inspector.heading());
        assertEquals("n2", inspector.value("home"));
        assertEquals("follower", inspector.value("reads"));
        assertEquals("1", inspector.value("done"));
        assertEquals(List.of("0", "0", "1"), List.of(inspector.value("outstanding"), inspector.value("abandoned"),
                inspector.value("window")));
        assertEquals(List.of("#", "operation", "status", "answer"), inspector.columns());
        assertEquals("?x", inspector.cell(0, 1));
        assertEquals("done", inspector.cell(0, 2));
        assertEquals("1 @2", inspector.cell(0, 3));
        assertThrows(IllegalArgumentException.class, () -> inspector.value("term"));
        controller.select(N1, false);
        assertEquals("1", inspector.value("term"));
        assertEquals(List.of("#", "term", "command", "committed"), inspector.columns());
        // Reads have their own color; other client messages keep the default one.
        assertEquals(ClusterCanvas.READ, ClusterCanvas.messageColor("ReadIndex"));
        assertEquals(ClusterCanvas.READ, ClusterCanvas.messageColor("QueryReply"));
        assertEquals(ClusterCanvas.INPUT_OTHER, ClusterCanvas.messageColor("ClientRequest"));
    }

    private void aClientsSessionAndItsExpiryAreShown() {
        // ADR-0023, as in the lab session test: n6 registers (session 2), is cut off from t=70 to t=160, and finds
        // its session expired after the heal; the inspector and the line under its square say so.
        var n6 = new NodeId(6);
        var controller = new LabController(new LabSession(LabSetup.DEFAULT.withClients(1, ReadMode.READ_INDEX, 1)
                .withSessionTimeout(40)));
        var panel = new LabPanel(controller);
        var inspector = panel.inspector();
        controller.step(60);
        controller.select(n6, false);
        assertEquals("2", inspector.value("session"));
        controller.step(10);
        controller.partitionSelected();
        controller.step(90);
        controller.heal();
        controller.step(40);
        assertEquals("expired", inspector.value("session"));
        assertEquals("session expired", ClusterCanvas.clientLine(controller.view().client(n6)));
        // A server shows its nine fields, a client its eight.
        controller.select(N1, false);
        assertEquals("1", inspector.value("term"));
        assertThrows(IllegalArgumentException.class, () -> inspector.value("session"));
        // A client that never registers shows no session.
        var plain = new LabController(new LabSession(LabSetup.DEFAULT.withClients(1, ReadMode.READ_INDEX, 1)));
        var plainPanel = new LabPanel(plain);
        plain.select(n6, false);
        assertEquals("-", plainPanel.inspector().value("session"));
        assertEquals("read-index", ClusterCanvas.clientLine(plain.view().client(n6)));
    }

    private void aServersClockAndLeaseAreShownAndSet() {
        // ADR-0024: n1 leads from t=27; its round of t=35 is echoed by t=39, so at t=40 its lease runs until its
        // reading 35 + 18 = 53. A follower holds none.
        var controller = new LabController(new LabSession(LabSetup.DEFAULT.withVoteLease(true).withLeaseBound(1100)));
        var panel = new LabPanel(controller);
        var inspector = panel.inspector();
        controller.step(40);
        assertFalse(panel.setClock.isEnabled());
        controller.select(N1, false);
        assertTrue(panel.setClock.isEnabled());
        assertEquals("40 at 1000/1000", inspector.value("clock"));
        assertEquals("until 53", inspector.value("lease"));
        controller.select(N2, false);
        assertEquals("-", inspector.value("lease"));
        // The control sets the selected server's rate: n2's clock at half speed reads 50 at t=60.
        panel.rate.setText("500");
        panel.setClock.doClick();
        assertEquals("n2's clock runs at 500/1000", panel.messageText());
        controller.step(20);
        assertEquals("50 at 500/1000", inspector.value("clock"));
        assertTrue(controller.script().contains("t=40 clock n2 500"));
        panel.rate.setText("fast");
        panel.setClock.doClick();
        assertEquals("Type a rate from 1 to 4000 per thousand, for example 500", panel.messageText());
        panel.rate.setText("500");
        panel.setClock.doClick();
        assertEquals("n2's clock already runs at 500", panel.messageText());
        // A lease that ran out shows when it ended: n1 cut off alone, its lease is not renewed.
        controller.select(N1, false);
        controller.partitionSelected();
        controller.step(30);
        assertTrue(inspector.value("lease").startsWith("ended at "));
        // Clients run on clocks too, but the control sets only a server's.
        var withClient = new LabController(new LabSession(LabSetup.DEFAULT.withClients(1, ReadMode.READ_INDEX,
                1)));
        var clientPanel = new LabPanel(withClient);
        withClient.select(new NodeId(6), false);
        assertFalse(withClient.canSetClock());
        assertFalse(clientPanel.setClock.isEnabled());
    }

    /** Whether a dark gray dashed ring runs around {@code center} at the outside ring's radius, seen at any of 72 angles. */
    private static boolean outsideRing(BufferedImage image, Point center) {
        for (int step = 0; step < 72; step++) {
            double angle = Math.toRadians(step * 5);
            int x = (int) Math.round(center.x + 43 * Math.cos(angle));
            int y = (int) Math.round(center.y + 43 * Math.sin(angle));
            if (image.getRGB(x, y) == Color.DARK_GRAY.getRGB()) {
                return true;
            }
        }
        return false;
    }

    private void theMembershipIsShownAndChangedFromTheInspector() {
        // ADR-0026: five members and the spare n6; n1 leads from t=27.
        var controller = new LabController(new LabSession(LabSetup.DEFAULT.withSpares(1)));
        var panel = new LabPanel(controller);
        var inspector = panel.inspector();
        var n6 = new NodeId(6);
        controller.select(n6, false);
        assertFalse(panel.addServer.isEnabled()); // nobody leads yet
        assertFalse(ClusterCanvas.legendShowsOutside(new LabController(new LabSession(LabSetup.DEFAULT)).view()));
        assertTrue(ClusterCanvas.legendShowsOutside(controller.view())); // the spare
        controller.addSelected();
        assertEquals("No leader now to change the membership", panel.messageText());
        assertFalse(controller.script().contains(" add "));
        controller.step(30);
        assertEquals("-", inspector.value("members"));
        assertTrue(panel.addServer.isEnabled());
        assertFalse(panel.removeServer.isEnabled());
        panel.addServer.doClick();
        assertEquals("Asked n1 to add n6", panel.messageText());
        assertTrue(controller.script().contains("t=30 add n1 n6"));
        controller.step(20);
        assertEquals("n1,n2,n3,n4,n5,n6", inspector.value("members"));
        assertFalse(panel.addServer.isEnabled());
        assertTrue(panel.removeServer.isEnabled());
        controller.select(N2, false);
        panel.removeServer.doClick();
        assertEquals("Asked n1 to remove n2", panel.messageText());
        controller.step(10);
        // n2 keeps its own membership until it learns of its removal; the leader's no longer has it.
        assertTrue(panel.addServer.isEnabled());
        assertFalse(panel.removeServer.isEnabled());
        // The canvas rings n2, outside the leader's membership, and not n3.
        var canvas = new ClusterCanvas(controller.view());
        canvas.show(controller.view(), Set.of());
        var image = paint(canvas, 640, 520);
        assertTrue(outsideRing(image, canvas.layout().get(N2)));
        assertFalse(outsideRing(image, canvas.layout().get(new NodeId(3))));
        // A client is never added or removed.
        var withClient = new LabController(new LabSession(LabSetup.DEFAULT.withSpares(1).withClients(1,
                ReadMode.READ_INDEX, 1)));
        withClient.step(30);
        withClient.select(new NodeId(7), false);
        assertFalse(withClient.canAddSelected());
        assertFalse(withClient.canRemoveSelected());
    }

    /** Width at which the plot holds 1005 pixels: 5 per tick for a run to t=200 (ticks 0 to 200). */
    private static final int AXIS_WIDTH = TimeAxisCanvas.LABELS + 1005 + TimeAxisCanvas.RIGHT;

    private static LabController replayed(String fixture) {
        try {
            return new LabController(LabSession.replay(LabScript.parse(
                    Files.readString(Path.of("src/test/fixtures", fixture + ".script")))));
        } catch (IOException unreadable) {
            throw new UncheckedIOException(unreadable);
        }
    }

    private static BufferedImage paint(TimeAxisCanvas axis) {
        int height = TimeAxisCanvas.height(axis.axis());
        axis.component().setSize(AXIS_WIDTH, height);
        var image = new BufferedImage(AXIS_WIDTH, height, BufferedImage.TYPE_INT_RGB);
        Graphics2D graphics = image.createGraphics();
        axis.component().paint(graphics);
        graphics.dispose();
        return image;
    }

    private static TimeAxisCanvas canvasFor(LabController controller) {
        return new TimeAxisCanvas(controller.axis(), controller.view().now().ticks());
    }

    /** The middle of a row's band, where a span is drawn (rows: actions, then servers, then the network). */
    private static int middleOf(int row) {
        return TimeAxisCanvas.rowY(row) + TimeAxisCanvas.ROW / 2;
    }

    /** Two pixels into a tick's column of five. */
    private static int at(long tick) {
        return TimeAxisCanvas.LABELS + 5 * (int) tick + 2;
    }

    /** Sends a mouse event at {@code x} in the first server's lane, as the window would. */
    private static void mouse(JComponent surface, int id, int x) {
        surface.dispatchEvent(new MouseEvent(surface, id, 0, 0, x, middleOf(1), id == MouseEvent.MOUSE_CLICKED ? 1 : 0,
                false));
    }

    private void theTimeAxisPaintsLanesCutsActionsMarksAndTheCurrentTick() {
        // The lab-session fixture at t=200 (spans read from its trace in TimeAxisTest): ticks 0-200 at 5 pixels each.
        var controller = replayed("lab-session");
        var axis = canvasFor(controller);
        var image = paint(axis);
        assertEquals(1005, axis.plotWidth());
        assertEquals(ClusterCanvas.LEADER.getRGB(), image.getRGB(at(80), middleOf(1))); // n1 L1 27-126
        assertEquals(ClusterCanvas.CANDIDATE.getRGB(), image.getRGB(at(25), middleOf(4))); // n4 C1 24-28
        assertEquals(ClusterCanvas.DOWN.getRGB(), image.getRGB(at(130), middleOf(5))); // n5 D2 110-149
        assertEquals(ClusterCanvas.FOLLOWER.getRGB(), image.getRGB(at(130), middleOf(2))); // n2 F1 25-129
        assertEquals(TimeAxisCanvas.CUT.getRGB(), image.getRGB(at(80), middleOf(6))); // cut 50-119
        assertEquals(TimeAxisCanvas.BACKGROUND.getRGB(), image.getRGB(at(130), middleOf(6)));
        // The crash at t=110: a triangle in the actions row, at the middle of its column.
        assertEquals(TimeAxisCanvas.ACTION.getRGB(), image.getRGB(TimeAxisCanvas.LABELS + 5 * 110 + 3, TimeAxisCanvas.rowY(0) + 5));
        assertEquals(TimeAxisCanvas.BACKGROUND.getRGB(), image.getRGB(TimeAxisCanvas.LABELS + 5 * 111 + 3, TimeAxisCanvas.rowY(0) + 5));
        // The current tick: a black line at the end of tick 200, the plot's right edge.
        assertEquals(Color.BLACK.getRGB(), image.getRGB(TimeAxisCanvas.LABELS + 1005 - 1, middleOf(3)));
        // After a click back to t=100 the run to t=200 is ahead: its ticks are faded, and the line moves to the end of
        // tick 100. Tick 100 itself is the current tick's own column, drawn plain (the plan audit's X8).
        controller.goTo(100);
        axis.show(controller.axis(), controller.view().now().ticks());
        var back = paint(axis);
        assertEquals(ClusterCanvas.LEADER.getRGB(), back.getRGB(at(80), middleOf(1)));
        assertEquals(ClusterCanvas.LEADER.getRGB(), back.getRGB(at(100), middleOf(1)));
        assertEquals(TimeAxisCanvas.faded(ClusterCanvas.LEADER).getRGB(), back.getRGB(at(101), middleOf(1)));
        assertEquals(TimeAxisCanvas.faded(ClusterCanvas.LEADER).getRGB(), back.getRGB(at(105), middleOf(5)));
        assertEquals(TimeAxisCanvas.faded(ClusterCanvas.DOWN).getRGB(), back.getRGB(at(130), middleOf(5)));
        assertEquals(TimeAxisCanvas.faded(TimeAxisCanvas.CUT).getRGB(), back.getRGB(at(110), middleOf(6)));
        assertEquals(TimeAxisCanvas.faded(TimeAxisCanvas.ACTION).getRGB(),
                back.getRGB(TimeAxisCanvas.LABELS + 5 * 110 + 3, TimeAxisCanvas.rowY(0) + 5));
        assertEquals(Color.BLACK.getRGB(), back.getRGB(TimeAxisCanvas.LABELS + 5 * 101 - 1, middleOf(3)));
        assertEquals(new Color(0xE0 + (255 - 0xE0) * 3 / 5, 0xA1 + (255 - 0xA1) * 3 / 5, 0x00 + 255 * 3 / 5),
                TimeAxisCanvas.faded(ClusterCanvas.LEADER));
        // A mark: the transfer n1 starts at t=40 in lab-auto-transfer, a bar over n1's lane.
        var marked = paint(canvasFor(replayed("lab-auto-transfer")));
        assertEquals(TimeAxisCanvas.markColor(TimeAxis.Kind.TRANSFER).getRGB(),
                marked.getRGB(TimeAxisCanvas.LABELS + 5 * 40 + 3, middleOf(1)));
        assertEquals(9L, Arrays.stream(TimeAxis.Kind.values()).map(kind -> TimeAxisCanvas.markColor(kind).getRGB())
                .distinct().count());
        // The drawing order: followers, down, leader, pre-candidate, candidate.
        assertEquals(4, TimeAxisCanvas.priority(NodeView.Status.CANDIDATE));
        assertTrue(TimeAxisCanvas.priority(NodeView.Status.FOLLOWER) < TimeAxisCanvas.priority(NodeView.Status.DOWN)
                && TimeAxisCanvas.priority(NodeView.Status.DOWN) < TimeAxisCanvas.priority(NodeView.Status.LEADER)
                && TimeAxisCanvas.priority(NodeView.Status.LEADER) < TimeAxisCanvas.priority(NodeView.Status.PRE_CANDIDATE)
                && TimeAxisCanvas.priority(NodeView.Status.PRE_CANDIDATE) < TimeAxisCanvas.priority(NodeView.Status.CANDIDATE));
        // Compressed: 1000 ticks in 200 pixels, five ticks a pixel; a candidate's single tick still shows.
        var n1 = new NodeId(1);
        var brief = new TimeAxis(999, List.of(new TimeAxis.Lane(n1, true, "",
                List.of(new TimeAxis.Span(0, 500, NodeView.Status.FOLLOWER, 0),
                        new TimeAxis.Span(501, 501, NodeView.Status.CANDIDATE, 1),
                        new TimeAxis.Span(502, 999, NodeView.Status.FOLLOWER, 1)))),
                List.of(), List.of(), List.of());
        var compressed = new TimeAxisCanvas(brief, 999);
        compressed.component().setSize(TimeAxisCanvas.LABELS + 200 + TimeAxisCanvas.RIGHT, TimeAxisCanvas.height(brief));
        var small = new BufferedImage(compressed.component().getWidth(), compressed.component().getHeight(),
                BufferedImage.TYPE_INT_RGB);
        Graphics2D smallGraphics = small.createGraphics();
        compressed.component().paint(smallGraphics);
        smallGraphics.dispose();
        assertEquals(ClusterCanvas.CANDIDATE.getRGB(), small.getRGB(TimeAxisCanvas.LABELS + 100, middleOf(1)));
        assertEquals(ClusterCanvas.FOLLOWER.getRGB(), small.getRGB(TimeAxisCanvas.LABELS + 99, middleOf(1)));
        assertEquals(ClusterCanvas.FOLLOWER.getRGB(), small.getRGB(TimeAxisCanvas.LABELS + 101, middleOf(1)));
        // Clients have lanes after the network row.
        var withClients = canvasFor(replayed("lab-clients"));
        assertEquals(6, withClients.networkRow()); // rows: the actions, five servers, the network, then two clients
        assertEquals(7, withClients.laneRow(5));
        assertEquals(TimeAxisCanvas.RULER + TimeAxisCanvas.ROW * 9 + 4, TimeAxisCanvas.height(withClients.axis()));
    }

    private void aClickOnTheAxisMovesTheRunAndTheReadoutDescribesTheTick() {
        var controller = replayed("lab-session");
        var panel = new LabPanel(controller);
        var surface = panel.axis().component();
        surface.setSize(AXIS_WIDTH, TimeAxisCanvas.height(controller.axis()));
        assertEquals("t=200  leader n3 term 3", panel.readoutText());
        mouse(surface, MouseEvent.MOUSE_MOVED, at(100));
        assertEquals("t=100  leader n5 term 2  cut n1,n2  command n5 y=2", panel.readoutText());
        mouse(surface, MouseEvent.MOUSE_EXITED, 0);
        assertEquals("t=200  leader n3 term 3", panel.readoutText());
        // A click on the lane names does nothing; a click in the plot moves the run to that tick.
        mouse(surface, MouseEvent.MOUSE_CLICKED, 10);
        assertEquals(200L, controller.view().now().ticks());
        mouse(surface, MouseEvent.MOUSE_CLICKED, at(100));
        assertEquals(100L, controller.view().now().ticks());
        assertEquals(OptionalLong.of(200), controller.aheadTo());
        assertEquals("Back at t=100; the run to t=200 is kept ahead", panel.messageText());
        assertEquals("t=100  leader n5 term 2  cut n1,n2  command n5 y=2", panel.readoutText());
        assertTrue(panel.scriptText().endsWith("t=100 command n5 y=2\nt=100 end\n"));
        // A tick of the recording ahead is marked as such (the plan audit's m2).
        mouse(surface, MouseEvent.MOUSE_MOVED, at(150));
        assertEquals("ahead t=150  leader n3 term 3  recover n5", panel.readoutText());
        // tickAt maps every pixel of a column to its tick and clamps to the window.
        assertEquals(0L, panel.axis().tickAt(TimeAxisCanvas.LABELS + 4));
        assertEquals(1L, panel.axis().tickAt(TimeAxisCanvas.LABELS + 5));
        assertEquals(200L, panel.axis().tickAt(TimeAxisCanvas.LABELS + 1004));
        assertEquals(200L, panel.axis().tickAt(5000));
        // A short run shows 100 ticks; hovering past its last tick describes the current tick (the audit's X11).
        var young = new LabController(new LabSession(LabSetup.DEFAULT));
        young.step(40);
        var youngPanel = new LabPanel(young);
        var youngSurface = youngPanel.axis().component();
        youngSurface.setSize(AXIS_WIDTH, TimeAxisCanvas.height(young.axis()));
        int eighty = TimeAxisCanvas.LABELS + (int) Math.round(80.5 * 1005 / 100);
        assertEquals(80L, youngPanel.axis().tickAt(eighty));
        mouse(youngSurface, MouseEvent.MOUSE_MOVED, eighty);
        assertEquals(young.axis().describe(40), youngPanel.readoutText());
        // The axis sits between the cluster canvas and the event log.
        var laidOut = new LabPanel(replayed("lab-session"));
        laidOut.snapshot(1280, 800);
        var canvas = laidOut.canvas().component();
        var axisBox = SwingUtilities.convertRectangle(laidOut.axis().component().getParent(),
                laidOut.axis().component().getBounds(), laidOut.component());
        var canvasBox = SwingUtilities.convertRectangle(canvas.getParent(), canvas.getBounds(), laidOut.component());
        assertTrue(axisBox.y >= canvasBox.y + canvasBox.height);
        assertEquals(TimeAxisCanvas.height(laidOut.axis().axis()), axisBox.height);
        var events = laidOut.eventsArea();
        var eventsBox = SwingUtilities.convertRectangle(events.getParent(), events.getBounds(), laidOut.component());
        assertTrue(eventsBox.y >= axisBox.y + axisBox.height);
        assertTrue(canvas.getHeight() > 300);
    }

    private void zoomShowsFewerTicksAroundTheCurrentOneAndBack() {
        var controller = replayed("lab-session");
        var panel = new LabPanel(controller);
        var axis = panel.axis();
        axis.component().setSize(AXIS_WIDTH, 200);
        assertEquals(List.of(0L, 200L), window(axis));
        panel.zoomIn.doClick(); // the largest of 20, 40, 80, 160, ... below 201 ticks
        assertEquals(List.of(41L, 200L), window(axis));
        panel.zoomIn.doClick();
        assertEquals(List.of(121L, 200L), window(axis));
        panel.zoomIn.doClick();
        panel.zoomIn.doClick();
        assertEquals(List.of(181L, 200L), window(axis));
        panel.zoomIn.doClick(); // at 20 ticks it stops
        assertEquals(20L, axis.span());
        // Around the current tick: back at t=100, 20 ticks from 90 to 109.
        controller.goTo(100);
        assertEquals(List.of(90L, 109L), window(axis));
        for (int i = 0; i < 3; i++) {
            panel.zoomOut.doClick();
        }
        assertEquals(List.of(20L, 179L), window(axis));
        panel.zoomOut.doClick();
        assertEquals(List.of(0L, 200L), window(axis));
        assertEquals(0L, axis.span());
        // A short run still shows 100 ticks.
        var fresh = new LabPanel(new LabController(new LabSession(LabSetup.DEFAULT)));
        assertEquals(List.of(0L, 99L), window(fresh.axis()));
        // A run of exactly 160 ticks (0 to 159) zooms in to 80, not to all 160.
        var exact = new LabController(new LabSession(LabSetup.DEFAULT));
        exact.step(159);
        var exactPanel = new LabPanel(exact);
        exactPanel.zoomIn.doClick();
        assertEquals(List.of(80L, 159L), window(exactPanel.axis()));
    }

    private static List<Long> window(TimeAxisCanvas axis) {
        long[] shown = axis.window();
        return List.of(shown[0], shown[1]);
    }

    private void theAxisScrollsBeyondTenLanesAndTheWindowFitsTheScreen() {
        // The plan audit's M2: each lane adds a row to the axis up to ten lanes; beyond, the axis scrolls, so the
        // panel's preferred height, what a frame packs to, stops growing. (Each run is at t=60, where the event log
        // has lines in all three.)
        var plainPanel = panelWith(0);
        var fivePanel = panelWith(5);
        var eightPanel = panelWith(8);
        assertEquals(TimeAxisCanvas.height(5), plainPanel.axisScroll().getPreferredSize().height);
        assertEquals(TimeAxisCanvas.height(LabPanel.AXIS_LANES), fivePanel.axisScroll().getPreferredSize().height);
        assertEquals(TimeAxisCanvas.height(LabPanel.AXIS_LANES), eightPanel.axisScroll().getPreferredSize().height);
        int plain = plainPanel.component().getPreferredSize().height;
        int five = fivePanel.component().getPreferredSize().height;
        assertEquals(5 * TimeAxisCanvas.ROW, five - plain);
        assertEquals(five, eightPanel.component().getPreferredSize().height);
        // Laid out, the eight clients' axis keeps its full height inside the scroll pane, and the canvas keeps its room.
        eightPanel.snapshot(1280, 800);
        assertEquals(TimeAxisCanvas.height(13), eightPanel.axis().component().getHeight());
        assertEquals(TimeAxisCanvas.height(LabPanel.AXIS_LANES), eightPanel.axisScroll().getViewport().getHeight());
        assertTrue(eightPanel.canvas().component().getHeight() > 250);
        // In a window narrower than before, the axis is as wide as its viewport, so the run's last tick and the
        // current-tick line stay in view (the build audit: a plain view of 900 pixels was cut at 800).
        plainPanel.snapshot(800, 700);
        var narrow = plainPanel.axis();
        assertEquals(800, plainPanel.axisScroll().getViewport().getWidth());
        assertEquals(800, narrow.component().getWidth());
        assertEquals(800 - TimeAxisCanvas.RIGHT, (int) narrow.x(narrow.wholeEnd() + 1)); // ticks 0-99 end inside
        // A packed frame larger than the screen's usable area is clamped to it, at its corner; one that fits is not.
        assertEquals(Optional.empty(), LabWindow.clamped(new Dimension(1359, 952), new Rectangle(0, 0, 1440, 960)));
        assertEquals(Optional.of(new Rectangle(0, 24, 1359, 700)),
                LabWindow.clamped(new Dimension(1359, 952), new Rectangle(0, 24, 1366, 700)));
        assertEquals(Optional.of(new Rectangle(0, 0, 1280, 800)),
                LabWindow.clamped(new Dimension(1359, 952), new Rectangle(0, 0, 1280, 800)));
    }

    private void theAxisEdgesFadeMarksAndLabelTermsAsTheAdrSays() {
        // The build audit's mutants BA1-BA4, BA9, BA10: the readout at the recording's last tick and over the lane
        // names, a click on the plot's first pixel, a mark of the recording drawn faded, the white line between two
        // spans of one status, and a leader's term written in its span. lab-session, 5 pixels a tick (ticks 0-200).
        var controller = replayed("lab-session");
        var panel = new LabPanel(controller);
        var surface = panel.axis().component();
        surface.setSize(AXIS_WIDTH, TimeAxisCanvas.height(controller.axis()));
        controller.goTo(100);
        // t=200, the recording's last tick, is on the axis: the readout describes it, marked ahead.
        mouse(surface, MouseEvent.MOUSE_MOVED, at(200));
        assertEquals("ahead t=200  leader n3 term 3", panel.readoutText());
        // Over the lane names the pointer is on no tick: the readout describes the current one.
        mouse(surface, MouseEvent.MOUSE_MOVED, 10);
        assertEquals("t=100  leader n5 term 2  cut n1,n2  command n5 y=2", panel.readoutText());
        // The plot's first pixel is in tick 0's column: a click there goes back to t=0, keeping the run to t=200.
        mouse(surface, MouseEvent.MOUSE_CLICKED, TimeAxisCanvas.LABELS);
        assertEquals(0L, controller.view().now().ticks());
        assertEquals("Back at t=0; the run to t=200 is kept ahead", panel.messageText());
        // n1's spans F2 127-129 and F3 130-200 have one status: a white line at the left edge of tick 130 (x = 706)
        // separates them; the next pixel is the follower's. n1's L1 27-126 is wide enough for its term, "t1",
        // written from x(27) + 3 = 194: some pixel there is not the leader's color.
        var image = paint(canvasFor(replayed("lab-session")));
        assertEquals(TimeAxisCanvas.BACKGROUND.getRGB(), image.getRGB(TimeAxisCanvas.LABELS + 5 * 130, middleOf(1)));
        assertEquals(ClusterCanvas.FOLLOWER.getRGB(), image.getRGB(TimeAxisCanvas.LABELS + 5 * 130 + 1, middleOf(1)));
        boolean written = false;
        for (int x = TimeAxisCanvas.LABELS + 5 * 27 + 3; x < TimeAxisCanvas.LABELS + 5 * 27 + 20; x++) {
            for (int y = TimeAxisCanvas.rowY(1) + 3; y < TimeAxisCanvas.rowY(1) + TimeAxisCanvas.ROW - 3; y++) {
                written |= image.getRGB(x, y) != ClusterCanvas.LEADER.getRGB();
            }
        }
        assertTrue(written);
        // lab-auto-transfer back at t=100: the transfer mark at t=40 (n1's lane) stays plain; the one at t=130 (n2's
        // lane, row 2) belongs to the recording ahead and is faded, as its spans are.
        var transfers = replayed("lab-auto-transfer");
        transfers.goTo(100);
        var back = paint(canvasFor(transfers));
        assertEquals(TimeAxisCanvas.markColor(TimeAxis.Kind.TRANSFER).getRGB(),
                back.getRGB(TimeAxisCanvas.LABELS + 5 * 40 + 3, middleOf(1)));
        assertEquals(TimeAxisCanvas.faded(TimeAxisCanvas.markColor(TimeAxis.Kind.TRANSFER)).getRGB(),
                back.getRGB(TimeAxisCanvas.LABELS + 5 * 130 + 3, middleOf(2)));
    }

    /**
     * The v1.27 build audit's B27-m2: a window packed at t=0 is exactly as wide as its toolbar's one row. With the
     * leader and two more servers down, the clock label "t=101   leader none" no longer fits that row, and the last
     * button (Send to selected) wraps onto a second row. The toolbar takes both rows, so every button lies inside it
     * and is shown; the canvas below gives up the row. Where the row fits, every component sits where a left-aligned
     * FlowLayout with the same gaps puts it, and the packed size is the same.
     */
    private void theToolbarGrowsARowWhenItsClockNoLongerFits() {
        var controller = new LabController(new LabSession(LabSetup.DEFAULT));
        var panel = new LabPanel(controller);
        JComponent toolbar = panel.toolbar();
        var flow = new java.awt.FlowLayout(java.awt.FlowLayout.LEFT, 6, 4);
        // Before the first layout the toolbar has no width: one row, as FlowLayout reports it.
        assertEquals(flow.preferredLayoutSize(toolbar), toolbar.getPreferredSize());
        Dimension packed = panel.component().getPreferredSize();
        assertEquals(toolbar.getPreferredSize().width, packed.width);
        panel.snapshot(packed.width, packed.height);
        int oneRow = toolbar.getHeight();
        assertEquals(flow.preferredLayoutSize(toolbar).height, oneRow);
        assertEquals(flowBounds(toolbar, flow), bounds(toolbar));
        assertEquals(0, panel.toSelected.getY() - panel.step.getY());
        // One pixel narrower the row still fits, as FlowLayout counts it (not the gap before a component): one row, and
        // the last button where FlowLayout puts it (the builder's probe, B7).
        panel.snapshot(packed.width - 1, packed.height);
        assertEquals(oneRow, toolbar.getHeight());
        assertEquals(flowBounds(toolbar, flow), bounds(toolbar));
        assertEquals(0, panel.toSelected.getY() - panel.step.getY());
        panel.snapshot(packed.width, packed.height);
        int canvasHeight = panel.canvas().component().getHeight();

        controller.step(100);
        NodeId leader = controller.view().leader().orElseThrow();
        assertEquals(N1, leader);
        for (NodeId node : List.of(N1, N2, N3)) {
            controller.select(node, false);
            controller.crashSelected();
        }
        controller.clearSelection();
        controller.step(1);
        panel.snapshot(packed.width, packed.height);
        var clock = (javax.swing.JLabel) toolbar.getComponent(0);
        assertEquals("t=101   leader none", clock.getText());
        assertTrue(toolbar.getPreferredSize().width > packed.width);
        // Two rows: Send to selected starts the second, where FlowLayout puts it too, and the toolbar holds both.
        assertEquals(flowBounds(toolbar, flow), bounds(toolbar));
        assertTrue(panel.toSelected.getY() > panel.step.getY() + panel.step.getHeight());
        assertEquals(oneRow + panel.toSelected.getHeight() + 4, toolbar.getHeight());
        for (java.awt.Component component : toolbar.getComponents()) {
            Rectangle box = component.getBounds();
            assertTrue(component.isVisible() && box.x >= 0 && box.y >= 0 && box.x + box.width <= toolbar.getWidth()
                    && box.y + box.height <= toolbar.getHeight());
        }
        assertEquals(canvasHeight - (toolbar.getHeight() - oneRow), panel.canvas().component().getHeight());
    }

    private static List<Rectangle> bounds(JComponent container) {
        return Arrays.stream(container.getComponents()).map(java.awt.Component::getBounds).toList();
    }

    /** Where FlowLayout puts the components at the container's size; then lays them out again as the panel does. */
    private static List<Rectangle> flowBounds(JComponent container, java.awt.FlowLayout flow) {
        flow.layoutContainer(container);
        List<Rectangle> placed = bounds(container);
        container.getLayout().layoutContainer(container);
        return placed;
    }

    /** A panel over a run at t=60 with {@code clients} clients (none for 0). */
    private static LabPanel panelWith(int clients) {
        LabSetup setup = clients == 0 ? LabSetup.DEFAULT : LabSetup.DEFAULT.withClients(clients, ReadMode.READ_INDEX, 1);
        var controller = new LabController(new LabSession(setup));
        controller.step(60);
        return new LabPanel(controller);
    }
}
