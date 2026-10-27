package chronos.ui;

import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.visualization.LabAction;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import chronos.visualization.NodeView;
import java.util.List;
import java.util.Set;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The UI state without Swing: selection, enablement, controls, messages, rewind. */
public final class LabControllerTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);

    public static List<TestCase> cases() {
        var suite = new LabControllerTest();
        return List.of(
                new TestCase("LabControllerTest.selectionDecidesWhichControlsApply", suite::selectionDecidesWhichControlsApply),
                new TestCase("LabControllerTest.controlsReachTheSessionAndNotifyListeners", suite::controlsReachTheSessionAndNotifyListeners),
                new TestCase("LabControllerTest.refusalsBecomeMessagesNotExceptions", suite::refusalsBecomeMessagesNotExceptions),
                new TestCase("LabControllerTest.rewindAndResetStartOverDeterministically", suite::rewindAndResetStartOverDeterministically),
                new TestCase("LabControllerTest.clientsTakeOperationsButNeitherCrashesNorTransfers", suite::clientsTakeOperationsButNeitherCrashesNorTransfers),
                new TestCase("LabControllerTest.anAutomaticTransferNeedsOnlyALeader", suite::anAutomaticTransferNeedsOnlyALeader)
        );
    }

    private static LabController controller() {
        return new LabController(new LabSession(LabSetup.DEFAULT));
    }

    private void selectionDecidesWhichControlsApply() {
        var controller = controller();
        assertFalse(controller.canCrash());
        assertFalse(controller.canPartition());
        assertFalse(controller.canSendToSelected());
        assertFalse(controller.canHeal());
        controller.select(N2, false);
        assertEquals(Set.of(N2), controller.selection());
        assertTrue(controller.canCrash());
        assertFalse(controller.canRecover());
        assertTrue(controller.canPartition());
        assertTrue(controller.canSendToSelected());
        controller.select(N1, true);
        assertEquals(Set.of(N1, N2), controller.selection());
        assertFalse(controller.canCrash());
        assertTrue(controller.canPartition());
        controller.select(N1, true);
        assertEquals(Set.of(N2), controller.selection());
        controller.select(N1, false);
        assertEquals(Set.of(N1), controller.selection());
        for (int i = 2; i <= 5; i++) {
            controller.select(new NodeId(i), true);
        }
        assertFalse(controller.canPartition());
        controller.clearSelection();
        assertEquals(Set.of(), controller.selection());
        // A transfer needs one selected node and a leader to hand over from (ADR-0019).
        controller.select(N2, false);
        assertFalse(controller.canTransferToSelected());
        controller.step(30);
        assertTrue(controller.canTransferToSelected());
        controller.select(N1, true);
        assertFalse(controller.canTransferToSelected());
    }

    private void controlsReachTheSessionAndNotifyListeners() {
        var controller = controller();
        int[] refreshes = {0};
        controller.addListener(() -> refreshes[0]++);
        controller.step(30);
        assertEquals(30L, controller.view().now().ticks());
        assertEquals(1, refreshes[0]);
        controller.select(N2, false);
        controller.crashSelected();
        assertEquals(NodeView.Status.DOWN, controller.view().node(N2).status());
        assertEquals("Crashed n2", controller.message());
        assertTrue(controller.canRecover());
        controller.recoverSelected();
        assertEquals(NodeView.Status.FOLLOWER, controller.view().node(N2).status());
        controller.partitionSelected();
        assertEquals(List.of(N2), controller.view().partitionSide());
        assertTrue(controller.canHeal());
        controller.heal();
        assertEquals(List.of(), controller.view().partitionSide());
        // n1 leads from t=27; surrounding whitespace is not part of the command.
        controller.sendToLeader("  y=2 ");
        assertEquals("Sent y=2 to n1", controller.message());
        controller.sendToSelected("z=3");
        assertTrue(controller.script().endsWith("t=30 command n1 y=2\nt=30 command n2 z=3\nt=30 end\n"));
        assertEquals(8, refreshes[0]);
        // The leader, n1, is asked to hand over to the selected node.
        controller.transferToSelected();
        assertEquals("Asked n1 to transfer to n2", controller.message());
        assertTrue(controller.script().endsWith("t=30 transfer n1 n2\nt=30 end\n"));
        controller.step(20);
        assertEquals(java.util.Optional.of(N2), controller.view().leader());
    }

    private void refusalsBecomeMessagesNotExceptions() {
        var controller = controller();
        controller.sendToLeader("x=1");
        assertEquals("No leader now: select a node to send the command anyway", controller.message());
        controller.sendToSelected("x=1");
        assertEquals("Select exactly one node first", controller.message());
        controller.select(N2, false);
        controller.sendToSelected("   ");
        assertEquals("Type a command first, for example x=1", controller.message());
        controller.recoverSelected();
        assertEquals("n2 is not down", controller.message());
        controller.heal();
        assertEquals("There is no partition to heal", controller.message());
        controller.transferToSelected();
        assertEquals("No leader now to transfer from", controller.message());
        controller.step(30);
        controller.clearSelection();
        controller.transferToSelected();
        assertEquals("Select exactly one node first", controller.message());
        controller.select(N2, false);
        controller.crashSelected();
        controller.crashSelected();
        assertEquals("n2 is already down", controller.message());
        assertEquals(1, LabSession.replay(LabScript.parse(controller.script())).actions().size());
    }

    private void rewindAndResetStartOverDeterministically() {
        var controller = controller();
        controller.step(40);
        controller.sendToLeader("x=1");
        controller.step(20);
        controller.select(N2, false);
        controller.crashSelected();
        String before = controller.script();
        controller.rewind(10);
        assertEquals(50L, controller.view().now().ticks());
        assertEquals("Rewound to t=50", controller.message());
        assertTrue(controller.script().contains("t=40 command n1 x=1"));
        assertFalse(controller.script().contains("crash"));
        // The selection survives a rewind; n2 is up again in the re-executed run.
        assertEquals(Set.of(N2), controller.selection());
        assertTrue(controller.canCrash());
        controller.step(10);
        controller.crashSelected();
        assertEquals(before, controller.script());
        controller.rewind(1000);
        assertEquals(0L, controller.view().now().ticks());
        controller.step(5);
        controller.reset();
        assertEquals(0L, controller.view().now().ticks());
        assertEquals("New run", controller.message());
        assertFalse(controller.script().contains("t=40"));
        assertEquals(List.<LabAction>of(), LabScript.parse(controller.script()).actions());
    }

    private void anAutomaticTransferNeedsOnlyALeader() {
        // ADR-0033: no selection, only a leader; refused visibly without one.
        var controller = controller();
        assertFalse(controller.canTransferAuto());
        controller.transferAuto();
        assertEquals("No leader now to transfer from", controller.message());
        // n1 leads from t=27; at t=30 it has heard from no follower yet, but has led for less than the minimum
        // election timeout, so all qualify, equally caught up: it chooses n2, the first after it.
        controller.step(30);
        controller.select(new NodeId(3), false);
        assertTrue(controller.canTransferAuto());
        controller.transferAuto();
        assertEquals("Asked n1 to transfer to a target it chooses", controller.message());
        assertTrue(controller.script().endsWith("t=30 transfer n1 auto\nt=30 end\n"));
        controller.step(20);
        assertEquals(java.util.Optional.of(N2), controller.view().leader());
        // A failed run takes no control: here n1 fails at t=30 on a transfer to a server that does not exist.
        var session = new LabSession(LabSetup.DEFAULT);
        session.advanceTo(new chronos.core.SimTime(30));
        session.cluster().network().scheduleInput(new chronos.core.SimTime(30), N1,
                new chronos.consensus.TransferLeadership(new NodeId(9)));
        assertThrows(IllegalArgumentException.class,
                () -> session.cluster().network().runUntil(new chronos.core.SimTime(30), 1000));
        var failed = new LabController(session);
        assertTrue(failed.view().failed());
        assertTrue(failed.view().leader().isPresent());
        assertFalse(failed.canTransferAuto());
    }

    private void clientsTakeOperationsButNeitherCrashesNorTransfers() {
        var n6 = new NodeId(6);
        var controller = new LabController(new LabSession(LabSetup.DEFAULT.withClients(2, ReadMode.FOLLOWER, 1)));
        controller.step(50);
        controller.select(n6, false);
        assertFalse(controller.canCrash());
        assertFalse(controller.canRecover());
        assertFalse(controller.canTransferToSelected());
        assertTrue(controller.canSendToSelected());
        assertTrue(controller.canPartition());
        controller.sendToSelected("x=1");
        assertEquals("Handed x=1 to client n6", controller.message());
        // A read goes to a client only; the refusal becomes the message.
        controller.select(N1, false);
        controller.sendToSelected("?x");
        assertEquals("Only a client reads: hand ?x to a client", controller.message());
        assertEquals(1, controller.view().client(n6).operations().size());
        // All five servers are a proper subset when there are clients: they may be cut off from them.
        for (int i = 2; i <= 5; i++) {
            controller.select(new NodeId(i), true);
        }
        assertTrue(controller.canPartition());
        // Every node, clients included, is no proper subset.
        for (int i = 6; i <= 7; i++) {
            controller.select(new NodeId(i), true);
        }
        assertFalse(controller.canPartition());
    }
}
