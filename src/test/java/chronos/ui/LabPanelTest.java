package chronos.ui;

import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import chronos.visualization.NodeView;
import java.awt.Color;
import java.awt.Graphics2D;
import java.awt.Point;
import java.awt.image.BufferedImage;
import java.lang.reflect.InvocationTargetException;
import java.util.List;
import java.util.Optional;
import java.util.Set;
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
                new TestCase("LabPanelTest.theAutomaticTransferSitsInTheInspector", () -> onEdt(suite::theAutomaticTransferSitsInTheInspector))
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
}
