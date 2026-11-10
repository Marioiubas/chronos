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
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N5 = new NodeId(5);

    public static List<TestCase> cases() {
        var suite = new LabSessionTest();
        return List.of(
                new TestCase("LabSessionTest.controlsApplyAtTheCurrentTickAndAreRecorded", suite::controlsApplyAtTheCurrentTickAndAreRecorded),
                new TestCase("LabSessionTest.invalidControlsFailAndAreNotRecorded", suite::invalidControlsFailAndAreNotRecorded),
                new TestCase("LabSessionTest.replayingTheScriptReproducesTheTrace", suite::replayingTheScriptReproducesTheTrace),
                new TestCase("LabSessionTest.stepSizeDoesNotChangeTheRun", suite::stepSizeDoesNotChangeTheRun),
                new TestCase("LabSessionTest.rewindReexecutesAndDropsLaterActions", suite::rewindReexecutesAndDropsLaterActions),
                new TestCase("LabSessionTest.aTransferIsRecordedAndReplayed", suite::aTransferIsRecordedAndReplayed),
                new TestCase("LabSessionTest.anAutomaticTransferIsRecordedAndReplayed", suite::anAutomaticTransferIsRecordedAndReplayed),
                new TestCase("LabSessionTest.aClockIsRecordedReplayedAndShownWithTheLease", suite::aClockIsRecordedReplayedAndShownWithTheLease),
                new TestCase("LabSessionTest.seededDriftShowsEachServersDrawnRate", suite::seededDriftShowsEachServersDrawnRate),
                new TestCase("LabSessionTest.followingARecordedRunInStepsIsReplayingIt", suite::followingARecordedRunInStepsIsReplayingIt),
                new TestCase("LabSessionTest.followRefusesARunTheSessionDoesNotBegin", suite::followRefusesARunTheSessionDoesNotBegin),
                new TestCase("LabSessionTest.actionsAtTickZeroReplayAndSurviveARewindToZero", suite::actionsAtTickZeroReplayAndSurviveARewindToZero)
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
                case LabAction.AutoTransfer transfer -> rewound.autoTransfer(transfer.node());
                case LabAction.Clock clock -> rewound.clock(clock.node(), clock.rate());
                case LabAction.AddServer add -> rewound.addServer(add.node(), add.server());
                case LabAction.RemoveServer remove -> rewound.removeServer(remove.node(), remove.server());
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

    private void anAutomaticTransferIsRecordedAndReplayed() {
        // ADR-0033: n1 leads term 1 from t=27; asked at t=40 to choose, it finds every member caught up and heard
        // from, and hands over to the first after it, n2, which leads term 2. The script line names no target.
        var session = new LabSession(LabSetup.DEFAULT);
        session.advanceTo(new SimTime(40));
        session.autoTransfer(N1);
        assertEquals(List.of(new LabAction.AutoTransfer(new SimTime(40), N1)), session.actions());
        assertEquals("t=40 transfer n1 auto", session.actions().getFirst().line());
        assertTrue(session.cluster().network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Observed(
                SimTime time, NodeId node, chronos.consensus.TransferStarted started) && node.equals(N1)
                && time.ticks() == 40 && started.target().equals(N2)));
        session.advanceTo(new SimTime(60));
        assertEquals(java.util.Optional.of(N2), session.leader());
        assertEquals(List.of(), session.cluster().violations());
        var script = LabScript.parse(session.script().format());
        assertEquals(session.actions(), script.actions());
        assertEquals(session.cluster().network().trace(), LabSession.replay(script).cluster().network().trace());
        // A non-leader refuses it in the trace, with no target named.
        session.autoTransfer(N1);
        assertTrue(session.cluster().network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Observed(
                SimTime time, NodeId node, chronos.consensus.AutoTransferRejected rejected) && node.equals(N1)
                && time.ticks() == 60 && rejected.reason() == chronos.consensus.AutoTransferRejected.Reason.NOT_LEADER));
        assertEquals(2, session.actions().size());
    }

    private void aClockIsRecordedReplayedAndShownWithTheLease() {
        // ADR-0024: with the vote lease and a bound of 1100, n1 leads from t=27 and holds a lease of 18 of its ticks
        // from the latest round a majority echoed. At t=40 its clock halves; the view shows its reading and rate.
        var setup = LabSetup.DEFAULT.withVoteLease(true).withLeaseBound(1100);
        var session = new LabSession(setup);
        session.advanceTo(new SimTime(40));
        NodeView leader = session.view().node(N1);
        assertEquals(NodeView.Status.LEADER, leader.status());
        assertEquals(40L, leader.clock());
        assertEquals(1000, leader.rate());
        assertTrue(leader.leaseEnd() > 40 && leader.leaseEnd() <= 40 + 18);
        assertEquals(0L, session.view().node(N2).leaseEnd());
        session.clock(N1, 500);
        assertEquals(List.of(new LabAction.Clock(new SimTime(40), N1, 500)), session.actions());
        session.advanceTo(new SimTime(60));
        assertEquals(50L, session.view().node(N1).clock());
        assertEquals(500, session.view().node(N1).rate());
        assertEquals(60L, session.view().node(N2).clock());
        // The script keeps the bound in its header and the clock as a line, and replays to the same trace.
        String text = session.script().format();
        assertTrue(text.lines().findFirst().orElseThrow().endsWith(" leasevote=on lease=1100"));
        assertTrue(text.contains("t=40 clock n1 500"));
        assertEquals(session.cluster().network().trace(), LabSession.replay(LabScript.parse(text)).cluster().network().trace());
        // The same rate again, a client, and an unknown node are refused before anything is recorded.
        assertThrows(IllegalStateException.class, () -> session.clock(N1, 500));
        assertThrows(IllegalArgumentException.class, () -> session.clock(new NodeId(9), 500));
        assertThrows(IllegalArgumentException.class, () -> session.clock(N1, 0));
        var withClient = new LabSession(LabSetup.DEFAULT.withClients(1, chronos.consensus.ReadMode.READ_INDEX, 1));
        assertThrows(IllegalArgumentException.class, () -> withClient.clock(new NodeId(6), 500));
        assertEquals(1, session.actions().size());
        // A crashed leader keeps its state, but a node that is down is shown with no lease.
        var crashed = new LabSession(setup);
        crashed.advanceTo(new SimTime(40));
        crashed.crash(N1);
        assertEquals(NodeView.Status.DOWN, crashed.view().node(N1).status());
        assertEquals(0L, crashed.view().node(N1).leaseEnd());
    }

    private void seededDriftShowsEachServersDrawnRate() {
        // ADR-0029: at seed 0 with drift 300 the five servers draw 758, 713, 922, 1194, and 1120; the client keeps an
        // exact clock. n4, the fastest, times out first (ceil(24000 / 1194) = 21) and leads from t=25.
        var setup = LabSetup.DEFAULT.with(new NetworkConditions(0, 0, 0, 300))
                .withClients(1, chronos.consensus.ReadMode.READ_INDEX, 1);
        var session = new LabSession(setup);
        session.advanceTo(new SimTime(26));
        var rates = new java.util.ArrayList<Integer>();
        for (int number = 1; number <= 5; number++) {
            rates.add(session.view().node(new NodeId(number)).rate());
        }
        assertEquals(List.of(758, 713, 922, 1194, 1120), rates);
        assertEquals(1000, session.cluster().network().clockRate(new NodeId(6)));
        assertEquals(NodeView.Status.LEADER, session.view().node(new NodeId(4)).status());
        // n4's reading at t=26 is floor(26 * 1.194) = 31.
        assertEquals(31L, session.view().node(new NodeId(4)).clock());
        session.command(new NodeId(6), "x=1");
        session.advanceTo(new SimTime(60));
        // The script's header carries the drift, and its replay draws the same rates and gives the same trace.
        String text = session.script().format();
        assertTrue(text.lines().findFirst().orElseThrow().endsWith(" loss=0 drift=300 clients=1"));
        assertEquals(session.cluster().network().trace(), LabSession.replay(LabScript.parse(text)).cluster().network().trace());
    }

    private void followingARecordedRunInStepsIsReplayingIt() {
        // ADR-0037: a session rewound to t=50 keeps the partition at t=50; following the run from there re-applies the
        // command at t=55, the crash at t=110, and the rest, to the very trace of the run.
        var full = story(1000);
        LabScript run = full.script();
        var back = full.rewoundTo(new SimTime(50));
        assertEquals(2, back.actions().size());
        back.follow(run, new SimTime(54));
        assertEquals(2, back.actions().size());
        back.follow(run, new SimTime(55)); // the command at exactly t=55 is applied
        assertEquals(full.actions().subList(0, 3), back.actions());
        back.follow(run, new SimTime(55)); // to where it is: nothing more
        assertEquals(3, back.actions().size());
        back.follow(run, new SimTime(130));
        assertEquals(full.actions().subList(0, 6), back.actions());
        assertEquals(new SimTime(130), back.now());
        assertTrue(back.cluster().network().trace().stream()
                .anyMatch(event -> event instanceof TraceEvent.Crashed && event.time().equals(new SimTime(110))));
        back.follow(run, run.end());
        assertEquals(full.cluster().network().trace(), back.cluster().network().trace());
        assertEquals(full.view(), back.view());
        assertEquals(run, back.script());
        // From tick 0 in one call it is the replay.
        var fresh = new LabSession(LabSetup.DEFAULT);
        fresh.follow(run, run.end());
        assertEquals(full.cluster().network().trace(), fresh.cluster().network().trace());
    }

    private void followRefusesARunTheSessionDoesNotBegin() {
        var full = story(1000);
        LabScript run = full.script();
        var back = full.rewoundTo(new SimTime(60));
        // Not past the run's end, and not backwards.
        assertThrows(IllegalArgumentException.class, () -> back.follow(run, new SimTime(201)));
        assertThrows(IllegalArgumentException.class, () -> back.follow(run, new SimTime(59)));
        // Another setup.
        var preVote = new LabScript(LabSetup.DEFAULT.withPreVote(true), run.actions(), run.end());
        assertThrows(IllegalArgumentException.class, () -> back.follow(preVote, new SimTime(100)));
        // A session with an action the run does not have at that place is not its beginning.
        var branched = full.rewoundTo(new SimTime(60));
        branched.command(N1, "other=1");
        assertThrows(IllegalArgumentException.class, () -> branched.follow(run, new SimTime(100)));
        // A run whose next action (x=1 at t=40) is earlier than the session's tick cannot be followed either; follow's
        // own check refuses it, before the scheduler would refuse a horizon in the past with another message.
        var late = new LabSession(LabSetup.DEFAULT);
        late.advanceTo(new SimTime(45));
        assertEquals("This session is not the beginning of the run",
                assertThrows(IllegalArgumentException.class, () -> late.follow(run, new SimTime(100))).getMessage());
        // Refusals change nothing.
        assertEquals(new SimTime(60), back.now());
        assertEquals(3, back.actions().size());
        assertEquals(new SimTime(60), branched.now());
        assertEquals(4, branched.actions().size());
        assertEquals(new SimTime(45), late.now());
        assertEquals(0, late.actions().size());
    }

    private void actionsAtTickZeroReplayAndSurviveARewindToZero() {
        // An action at t=0 comes no earlier than a fresh session's tick, so follow, and with it replay, takes it.
        var session = new LabSession(LabSetup.DEFAULT);
        session.crash(N3);
        session.partition(List.of(N1));
        session.advanceTo(new SimTime(30));
        String text = session.script().format();
        assertTrue(text.contains("\nt=0 crash n3\nt=0 partition n1\nt=30 end\n"));
        var replayed = LabSession.replay(LabScript.parse(text));
        assertEquals(2, replayed.actions().size());
        assertEquals(session.cluster().network().trace(), replayed.cluster().network().trace());
        assertEquals(NodeView.Status.DOWN, replayed.view().node(N3).status());
        // Rewound to t=0, both actions are kept, as ADR-0010's rewind keeps every action at or before the tick.
        var atZero = session.rewoundTo(SimTime.ZERO);
        assertEquals(session.actions(), atZero.actions());
        assertEquals(NodeView.Status.DOWN, atZero.view().node(N3).status());
        assertEquals(List.of(N1), atZero.view().partitionSide());
    }
}
