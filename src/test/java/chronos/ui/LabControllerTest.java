package chronos.ui;

import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.visualization.LabAction;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import chronos.visualization.NodeView;
import java.util.List;
import java.util.OptionalLong;
import java.util.Set;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The UI state without Swing: selection, enablement, controls, messages, rewind. */
public final class LabControllerTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);

    public static List<TestCase> cases() {
        var suite = new LabControllerTest();
        return List.of(
                new TestCase("LabControllerTest.selectionDecidesWhichControlsApply", suite::selectionDecidesWhichControlsApply),
                new TestCase("LabControllerTest.controlsReachTheSessionAndNotifyListeners", suite::controlsReachTheSessionAndNotifyListeners),
                new TestCase("LabControllerTest.refusalsBecomeMessagesNotExceptions", suite::refusalsBecomeMessagesNotExceptions),
                new TestCase("LabControllerTest.rewindAndResetStartOverDeterministically", suite::rewindAndResetStartOverDeterministically),
                new TestCase("LabControllerTest.clientsTakeOperationsButNeitherCrashesNorTransfers", suite::clientsTakeOperationsButNeitherCrashesNorTransfers),
                new TestCase("LabControllerTest.anAutomaticTransferNeedsOnlyALeader", suite::anAutomaticTransferNeedsOnlyALeader),
                new TestCase("LabControllerTest.aClickBackKeepsTheRunAheadAndAClickForwardReplaysIt", suite::aClickBackKeepsTheRunAheadAndAClickForwardReplaysIt),
                new TestCase("LabControllerTest.stepsFollowTheRunAheadAndControlsBranchFromIt", suite::stepsFollowTheRunAheadAndControlsBranchFromIt),
                new TestCase("LabControllerTest.aClickBackToTickZeroKeepsTheActionsThere", suite::aClickBackToTickZeroKeepsTheActionsThere),
                new TestCase("LabControllerTest.aClickAtTheCurrentTickChangesNothing", suite::aClickAtTheCurrentTickChangesNothing)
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

    /** At t=60, after x=1 to the leader at t=40 and n2 crashed at t=60 (as in rewindAndResetStartOverDeterministically). */
    private static LabController crashedAtSixty() {
        var controller = controller();
        controller.step(40);
        controller.sendToLeader("x=1");
        controller.step(20);
        controller.select(N2, false);
        controller.crashSelected();
        return controller;
    }

    private void aClickBackKeepsTheRunAheadAndAClickForwardReplaysIt() {
        // ADR-0037: back to t=45 re-executes the run to there, as Rewind does, and keeps the run to t=60 ahead.
        var controller = crashedAtSixty();
        var atSixty = controller.view();
        String script = controller.script();
        assertEquals(OptionalLong.empty(), controller.aheadTo());
        assertEquals(60L, controller.axis().end());
        controller.goTo(45);
        assertEquals(45L, controller.view().now().ticks());
        assertEquals("Back at t=45; the run to t=60 is kept ahead", controller.message());
        assertEquals(OptionalLong.of(60), controller.aheadTo());
        assertEquals(LabSession.replay(new LabScript(LabSetup.DEFAULT, LabScript.parse(script).actions().subList(0, 1),
                new SimTime(45))).view(), controller.view());
        assertEquals("t=40 command n1 x=1\nt=45 end\n", controller.script().substring(controller.script().indexOf('\n') + 1));
        // The axis still shows the whole recorded run, crash included; the view shows t=45.
        assertEquals(60L, controller.axis().end());
        assertEquals(NodeView.Status.DOWN, controller.axis().status(N2, 60));
        assertEquals(NodeView.Status.FOLLOWER, controller.view().node(N2).status());
        // Further back: the recording stays the run to t=60, not the session at t=45.
        controller.goTo(30);
        assertEquals("Back at t=30; the run to t=60 is kept ahead", controller.message());
        controller.goTo(50);
        assertEquals("At t=50; the run to t=60 is kept ahead", controller.message());
        // At its end the run is the one left, view and script, and nothing is ahead any more.
        controller.goTo(60);
        assertEquals("At t=60", controller.message());
        assertEquals(atSixty, controller.view());
        assertEquals(script, controller.script());
        assertEquals(OptionalLong.empty(), controller.aheadTo());
        // Beyond the run's end, and without a recording, a click runs on without actions; to the current tick nothing
        // changes.
        controller.goTo(70);
        assertEquals(70L, controller.view().now().ticks());
        assertEquals("At t=70", controller.message());
        controller.goTo(70);
        assertEquals(70L, controller.view().now().ticks());
        assertThrows(IllegalArgumentException.class, () -> controller.goTo(-1));
    }

    private void stepsFollowTheRunAheadAndControlsBranchFromIt() {
        // Back at t=55, ten steps re-execute the crash recorded at t=60: n2 is down again.
        var controller = crashedAtSixty();
        controller.goTo(55);
        controller.step(10);
        assertEquals(65L, controller.view().now().ticks());
        assertEquals(NodeView.Status.DOWN, controller.view().node(N2).status());
        assertTrue(controller.script().contains("t=60 crash n2\n"));
        assertEquals(OptionalLong.empty(), controller.aheadTo());
        // A negative step is refused with the session's message, as before, and keeps the recording.
        controller.goTo(55);
        controller.step(-1);
        assertEquals("Cannot advance by a negative number of ticks", controller.message());
        assertEquals(55L, controller.view().now().ticks());
        assertEquals(OptionalLong.of(65), controller.aheadTo());
        // A refused control keeps the run ahead; one that applies starts a new branch and drops it.
        controller.select(N1, false);
        controller.recoverSelected();
        assertEquals("n1 is not down", controller.message());
        assertEquals(OptionalLong.of(65), controller.aheadTo());
        controller.sendToLeader("y=2");
        assertEquals("Sent y=2 to n1; the run ahead was dropped", controller.message());
        assertEquals(OptionalLong.empty(), controller.aheadTo());
        controller.step(10);
        assertEquals(NodeView.Status.FOLLOWER, controller.view().node(N2).status());
        assertFalse(controller.script().contains("crash"));
        assertEquals(65L, controller.axis().end());
        // Rewind and Reset drop the run ahead too, as before ADR-0037, and say so.
        controller.goTo(50);
        controller.rewind(10);
        assertEquals("Rewound to t=40; the run ahead was dropped", controller.message());
        assertEquals(OptionalLong.empty(), controller.aheadTo());
        assertEquals(40L, controller.axis().end());
        controller.goTo(20);
        controller.reset();
        assertEquals("New run; the run ahead was dropped", controller.message());
        assertEquals(OptionalLong.empty(), controller.aheadTo());
        assertEquals(0L, controller.axis().end());
    }

    private void aClickBackToTickZeroKeepsTheActionsThere() {
        // Two controls at t=0, then a click back to t=0: both are kept, as ADR-0010's rewind keeps actions at the tick.
        var controller = controller();
        controller.select(N3, false);
        controller.crashSelected();
        controller.select(N1, false);
        controller.partitionSelected();
        controller.step(30);
        String script = controller.script();
        controller.goTo(0);
        assertEquals("Back at t=0; the run to t=30 is kept ahead", controller.message());
        assertEquals("t=0 crash n3\nt=0 partition n1\nt=0 end\n",
                controller.script().substring(controller.script().indexOf('\n') + 1));
        assertEquals(NodeView.Status.DOWN, controller.view().node(N3).status());
        assertEquals(List.of(N1), controller.view().partitionSide());
        controller.goTo(30);
        assertEquals(script, controller.script());
        assertEquals(OptionalLong.empty(), controller.aheadTo());
    }

    private void aClickAtTheCurrentTickChangesNothing() {
        // The plan's b.3: a click at the current tick changes nothing, so the message stays what it was (the build
        // audit's BA8), with or without a recording ahead.
        var controller = crashedAtSixty();
        controller.goTo(45);
        controller.select(N1, false);
        assertEquals("", controller.message());
        controller.goTo(45);
        assertEquals("", controller.message());
        assertEquals(45L, controller.view().now().ticks());
        assertEquals(OptionalLong.of(60), controller.aheadTo());
        controller.goTo(60);
        controller.select(N2, false);
        controller.goTo(60);
        assertEquals("", controller.message());
        assertEquals(OptionalLong.empty(), controller.aheadTo());
    }
}
