package chronos.visualization;

import chronos.consensus.ClientCommand;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The lab session: controls at the current tick, recording, replay parity, and rewind. */
public final class LabSessionTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N5 = new NodeId(5);

    public static List<TestCase> cases() {
        var suite = new LabSessionTest();
        return List.of(
                new TestCase("LabSessionTest.controlsApplyAtTheCurrentTickAndAreRecorded", suite::controlsApplyAtTheCurrentTickAndAreRecorded),
                new TestCase("LabSessionTest.invalidControlsFailAndAreNotRecorded", suite::invalidControlsFailAndAreNotRecorded),
                new TestCase("LabSessionTest.replayingTheScriptReproducesTheTrace", suite::replayingTheScriptReproducesTheTrace),
                new TestCase("LabSessionTest.stepSizeDoesNotChangeTheRun", suite::stepSizeDoesNotChangeTheRun),
                new TestCase("LabSessionTest.rewindReexecutesAndDropsLaterActions", suite::rewindReexecutesAndDropsLaterActions),
                new TestCase("LabSessionTest.aTransferIsRecordedAndReplayed", suite::aTransferIsRecordedAndReplayed)
        );
    }

    /** The fixture story: commit, isolate the leader, crash the new leader, heal, recover. */
    private static LabSession story(long step) {
        var session = new LabSession(LabSetup.DEFAULT);
        advanceInSteps(session, 40, step);
        session.command(session.leader().orElseThrow(), "x=1");
        advanceInSteps(session, 50, step);
        session.partition(List.of(N1, N2));
        advanceInSteps(session, 55, step);
        session.command(N1, "lost=1");
        advanceInSteps(session, 100, step);
        session.command(session.leader().orElseThrow(), "y=2");
        advanceInSteps(session, 110, step);
        session.crash(N5);
        advanceInSteps(session, 120, step);
        session.heal();
        advanceInSteps(session, 150, step);
        session.recover(N5);
        advanceInSteps(session, 200, step);
        return session;
    }

    private static void advanceInSteps(LabSession session, long target, long step) {
        while (session.now().ticks() < target) {
            session.advance(Math.min(step, target - session.now().ticks()));
        }
    }

    private void controlsApplyAtTheCurrentTickAndAreRecorded() {
        var session = new LabSession(LabSetup.DEFAULT);
        session.advanceTo(new SimTime(30));
        session.crash(N2);
        assertEquals(new SimTime(30), session.now());
        assertEquals(NodeView.Status.DOWN, session.view().node(N2).status());
        var last = session.cluster().network().trace().getLast();
        assertEquals(new TraceEvent.Crashed(new SimTime(30), N2), last);
        session.command(N1, "x=1");
        assertEquals(List.of(new LabAction.Crash(new SimTime(30), N2),
                new LabAction.Command(new SimTime(30), N1, "x=1")), session.actions());
        assertEquals(new LabScript(LabSetup.DEFAULT, session.actions(), new SimTime(30)), session.script());
        // n1 leads term 1 from t=27, so it accepts the command at once.
        assertEquals("x=1", session.view().node(N1).log().getLast().command());
    }

    private void invalidControlsFailAndAreNotRecorded() {
        var session = new LabSession(LabSetup.DEFAULT);
        session.advanceTo(new SimTime(30));
        session.crash(N2);
        assertThrows(IllegalStateException.class, () -> session.crash(N2));
        assertThrows(IllegalStateException.class, () -> session.recover(N1));
        assertThrows(IllegalStateException.class, session::heal);
        assertThrows(IllegalArgumentException.class, () -> session.partition(List.of()));
        assertThrows(IllegalArgumentException.class, () -> session.partition(
                List.of(N1, N2, new NodeId(3), new NodeId(4), N5)));
        assertThrows(IllegalArgumentException.class, () -> session.crash(new NodeId(9)));
        assertThrows(IllegalArgumentException.class, () -> session.command(new NodeId(9), "x"));
        assertThrows(IllegalArgumentException.class, () -> session.command(N1, " "));
        assertThrows(IllegalArgumentException.class, () -> session.advance(-1));
        assertThrows(IllegalArgumentException.class, () -> session.advanceTo(new SimTime(29)));
        assertThrows(IllegalArgumentException.class, () -> session.rewoundTo(new SimTime(31)));
        assertEquals(List.of(new LabAction.Crash(new SimTime(30), N2)), session.actions());
        assertFalse(session.failed());
        // A command to a down node is allowed: the client's input is traced but not delivered.
        session.command(N2, "x=1");
        assertEquals(new TraceEvent.Input(new SimTime(30), N2, new ClientCommand("x=1"), false),
                session.cluster().network().trace().getLast());
    }

    private void replayingTheScriptReproducesTheTrace() {
        var interactive = story(1);
        var replayed = LabSession.replay(interactive.script());
        assertEquals(interactive.cluster().network().trace(), replayed.cluster().network().trace());
        assertEquals(interactive.actions(), replayed.actions());
        assertEquals(interactive.view(), replayed.view());
        assertEquals(List.of(), interactive.cluster().violations());
        // Also through the text format: format, parse, replay.
        var reparsed = LabSession.replay(LabScript.parse(interactive.script().format()));
        assertEquals(interactive.cluster().network().trace(), reparsed.cluster().network().trace());
        // Seeded conditions are part of the script too.
        var lossy = new LabSession(LabSetup.DEFAULT.with(new NetworkConditions(4, 3, 100)));
        lossy.advanceTo(new SimTime(60));
        lossy.partition(List.of(N1, N2));
        lossy.advanceTo(new SimTime(90));
        lossy.heal();
        lossy.advance(30);
        assertEquals(lossy.cluster().network().trace(),
                LabSession.replay(LabScript.parse(lossy.script().format())).cluster().network().trace());
    }

    private void stepSizeDoesNotChangeTheRun() {
        var oneTick = story(1);
        var sevenTicks = story(7);
        var jumps = story(1000);
        assertEquals(oneTick.cluster().network().trace(), sevenTicks.cluster().network().trace());
        assertEquals(oneTick.cluster().network().trace(), jumps.cluster().network().trace());
        assertEquals(oneTick.events(), jumps.events());
    }

    private void rewindReexecutesAndDropsLaterActions() {
        var full = story(1000);
        var rewound = full.rewoundTo(new SimTime(60));
        assertEquals(new SimTime(60), rewound.now());
        assertEquals(full.actions().subList(0, 3), rewound.actions());
        var prefix = full.cluster().network().trace().stream()
                .filter(event -> event.time().compareTo(new SimTime(60)) <= 0).toList();
        assertEquals(prefix, rewound.cluster().network().trace());
        // An action exactly at the rewind tick happened "at" that tick, so it is kept.
        var atPartition = full.rewoundTo(new SimTime(50));
        assertEquals(full.actions().subList(0, 2), atPartition.actions());
        assertEquals(List.of(N1, N2), atPartition.view().partitionSide());
        // Re-applying the dropped actions at their ticks rebuilds the identical run.
        for (LabAction action : full.actions().subList(3, full.actions().size())) {
            rewound.advanceTo(action.at());
            switch (action) {
                case LabAction.Command command -> rewound.command(command.node(), command.command());
                case LabAction.Crash crash -> rewound.crash(crash.node());
                case LabAction.Recover recover -> rewound.recover(recover.node());
                case LabAction.Partition partition -> rewound.partition(partition.side());
                case LabAction.Heal _ -> rewound.heal();
                case LabAction.Transfer transfer -> rewound.transfer(transfer.node(), transfer.target());
            }
        }
        rewound.advanceTo(new SimTime(200));
        assertEquals(full.cluster().network().trace(), rewound.cluster().network().trace());
        // The original session is untouched by rewinding.
        assertEquals(new SimTime(200), full.now());
        assertEquals(7, full.actions().size());
    }

    private void aTransferIsRecordedAndReplayed() {
        // n1 leads term 1 from t=27; asked at t=40, it hands over to n3, which leads term 2.
        var session = new LabSession(LabSetup.DEFAULT);
        session.advanceTo(new SimTime(40));
        session.transfer(N1, new NodeId(3));
        assertEquals(List.of(new LabAction.Transfer(new SimTime(40), N1, new NodeId(3))), session.actions());
        session.advanceTo(new SimTime(60));
        assertEquals(java.util.Optional.of(new NodeId(3)), session.leader());
        assertEquals(List.of(), session.cluster().violations());
        assertEquals(session.cluster().network().trace(),
                LabSession.replay(LabScript.parse(session.script().format())).cluster().network().trace());
        // A non-leader rejects it in the trace; an unknown node is refused before anything is recorded.
        session.transfer(N2, N1);
        assertTrue(session.cluster().network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Observed(
                SimTime time, NodeId node, chronos.consensus.TransferRejected rejected) && node.equals(N2)
                && rejected.reason() == chronos.consensus.TransferRejected.Reason.NOT_LEADER));
        assertThrows(IllegalArgumentException.class, () -> session.transfer(N1, new NodeId(9)));
        assertThrows(IllegalArgumentException.class, () -> session.transfer(new NodeId(9), N1));
        assertEquals(2, session.actions().size());
    }
}
