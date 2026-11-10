package chronos.visualization;

import chronos.consensus.AddServer;
import chronos.consensus.AutoTransferRejected;
import chronos.consensus.CommandAbandoned;
import chronos.consensus.CommandCompleted;
import chronos.consensus.CommandRejected;
import chronos.consensus.EntryAppended;
import chronos.consensus.MembershipChangeAborted;
import chronos.consensus.MembershipChangeRejected;
import chronos.consensus.QueryAnswered;
import chronos.consensus.QueryHeld;
import chronos.consensus.RaftState;
import chronos.consensus.ReadMode;
import chronos.consensus.RemoveServer;
import chronos.consensus.RequestHeld;
import chronos.consensus.RequestId;
import chronos.consensus.Role;
import chronos.consensus.SessionLost;
import chronos.consensus.SessionOpened;
import chronos.consensus.SnapshotInstalled;
import chronos.consensus.SnapshotTaken;
import chronos.consensus.TransferAborted;
import chronos.consensus.TransferRejected;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.TraceEvent;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The time axis (ADR-0037): spans, cuts, marks, and queries, against fixture traces read by hand and built ones. */
public final class TimeAxisTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N5 = new NodeId(5);
    private static final NodeId N6 = new NodeId(6);
    private static final NodeId N7 = new NodeId(7);

    public static List<TestCase> cases() {
        var suite = new TimeAxisTest();
        return List.of(
                new TestCase("TimeAxisTest.lanesFollowTheLabSessionFixture", suite::lanesFollowTheLabSessionFixture),
                new TestCase("TimeAxisTest.theAxisAgreesWithTheViewAtEveryTick", suite::theAxisAgreesWithTheViewAtEveryTick),
                new TestCase("TimeAxisTest.marksSitOnTheLaneOfTheNodeThatNotedThem", suite::marksSitOnTheLaneOfTheNodeThatNotedThem),
                new TestCase("TimeAxisTest.everyKindOfNoteMakesItsMarkAndNoOtherDoes", suite::everyKindOfNoteMakesItsMarkAndNoOtherDoes),
                new TestCase("TimeAxisTest.aHandBuiltTraceShowsTheEndOfEachTick", suite::aHandBuiltTraceShowsTheEndOfEachTick),
                new TestCase("TimeAxisTest.invalidInputFailsExplicitly", suite::invalidInputFailsExplicitly)
        );
    }

    static LabScript fixture(String name) {
        try {
            return LabScript.parse(Files.readString(Path.of("src/test/fixtures", name + ".script")));
        } catch (IOException unreadable) {
            throw new UncheckedIOException(unreadable);
        }
    }

    private static List<String> spans(TimeAxis axis, NodeId node) {
        return axis.lane(node).spans().stream().map(TimeAxis.Span::text).toList();
    }

    private void lanesFollowTheLabSessionFixture() {
        // From lab-session.trace's RaftState notes and faults: n1 stands at t=23 and leads term 1 from t=27; the
        // partition at t=50 leaves it a stale leader; n5 stands at t=67 and leads term 2 from t=71, crashes at t=110,
        // and recovers at t=150 in term 2; the heal at t=120 lets n1 hear term 2 at t=127; n3 leads term 3 from t=132.
        TimeAxis axis = TimeAxis.of(LabSession.replay(fixture("lab-session")));
        assertEquals(200L, axis.end());
        assertEquals(List.of("F0 0-22", "C1 23-26", "L1 27-126", "F2 127-129", "F3 130-200"), spans(axis, N1));
        assertEquals(List.of("F0 0-24", "F1 25-129", "F3 130-200"), spans(axis, N2));
        assertEquals(List.of("F0 0-24", "F1 25-68", "F2 69-127", "C3 128-131", "L3 132-200"), spans(axis, N3));
        assertEquals(List.of("F0 0-23", "C1 24-28", "F1 29-68", "F2 69-127", "C3 128-133", "F3 134-200"),
                spans(axis, N4));
        assertEquals(List.of("F0 0-22", "C1 23-28", "F1 29-66", "C2 67-70", "L2 71-109", "D2 110-149", "F2 150-157",
                "F3 158-200"), spans(axis, N5));
        assertEquals(List.of(new TimeAxis.Cut(50, 119, List.of(N1, N2))), axis.cuts());
        assertEquals(7, axis.actions().size());
        assertEquals(List.of(), axis.marks());
        // A crashed server is down and keeps its term; it recovers as a follower of that term.
        assertEquals(NodeView.Status.LEADER, axis.status(N5, 109));
        assertEquals(NodeView.Status.DOWN, axis.status(N5, 110));
        assertEquals(2L, axis.term(N5, 149));
        assertEquals(NodeView.Status.FOLLOWER, axis.status(N5, 150));
        // The leader by the lab's rule: the up leader of the highest term.
        assertEquals(Optional.empty(), axis.leader(26));
        assertEquals(Optional.of(N1), axis.leader(27));
        assertEquals(Optional.of(N1), axis.leader(70));
        assertEquals(Optional.of(N5), axis.leader(71)); // n1 still leads term 1 on its side
        assertEquals(Optional.of(N1), axis.leader(110)); // n5 is down
        assertEquals(Optional.empty(), axis.leader(127));
        assertEquals(Optional.of(N3), axis.leader(132));
        assertEquals(List.of(), axis.side(49));
        assertEquals(List.of(N1, N2), axis.side(50));
        assertEquals(List.of(N1, N2), axis.side(119));
        assertEquals(List.of(), axis.side(120));
        assertEquals("t=110  leader n1 term 1  down n5  cut n1,n2  crash n5", axis.describe(110));
        assertEquals("t=0  no leader", axis.describe(0));
        assertTrue(axis.format().startsWith("# chronos-axis/1 end=200 servers=5 clients=0\n"
                + "n1 F0 0-22 C1 23-26 L1 27-126 F2 127-129 F3 130-200\n"));
        assertTrue(axis.format().contains("\ncut n1,n2 50-119\naction t=40 command n1 x=1\n"));
        assertTrue(axis.format().endsWith("action t=150 recover n5\n"));
    }

    private void theAxisAgreesWithTheViewAtEveryTick() {
        // The axis is read from the trace, the view from the live nodes: at the end of every tick they agree.
        for (String name : List.of("lab-session", "lab-clients", "lab-membership", "lab-auto-transfer")) {
            LabScript script = fixture(name);
            var session = new LabSession(script.setup());
            var views = new ArrayList<ClusterView>();
            for (long tick = 0; tick <= script.end().ticks(); tick++) {
                session.follow(script, new SimTime(tick));
                views.add(session.view());
            }
            TimeAxis axis = TimeAxis.of(session);
            for (int tick = 0; tick < views.size(); tick++) {
                ClusterView view = views.get(tick);
                for (NodeView node : view.nodes()) {
                    assertEquals(node.status(), axis.status(node.id(), tick));
                    assertEquals(node.term(), axis.term(node.id(), tick));
                }
                assertEquals(view.leader(), axis.leader(tick));
                assertEquals(view.partitionSide(), axis.side(tick));
            }
        }
    }

    private void marksSitOnTheLaneOfTheNodeThatNotedThem() {
        // lab-auto-transfer.trace: n1 hands over to n2 (TransferStarted at t=40), n3 crashes at t=80, n2 hands over to
        // n4 at t=130, and at t=150 n1, a follower, refuses the third request.
        TimeAxis transfers = TimeAxis.of(LabSession.replay(fixture("lab-auto-transfer")));
        assertEquals(List.of(new TimeAxis.Mark(40, N1, TimeAxis.Kind.TRANSFER, "to n2"),
                new TimeAxis.Mark(130, N2, TimeAxis.Kind.TRANSFER, "to n4"),
                new TimeAxis.Mark(150, N1, TimeAxis.Kind.REFUSED, "transfer (auto) (NOT_LEADER)")), transfers.marks());
        assertEquals(List.of("F0 0-24", "F1 25-43", "F2 44-79", "D2 80-200"), spans(transfers, N3));
        assertEquals(List.of("F0 0-24", "F1 25-41", "C2 42-45", "L2 46-133", "F3 134-200"), spans(transfers, N2));
        assertEquals("t=150  leader n4 term 3  down n3  transfer n1 auto  n1: refused transfer (auto) (NOT_LEADER)",
                transfers.describe(150));
        // lab-membership: the spare n6 has a lane like any server; n1 adds it and removes n2; n3 refuses the third change.
        TimeAxis membership = TimeAxis.of(LabSession.replay(fixture("lab-membership")));
        assertEquals(6, membership.lanes().size());
        assertEquals(List.of("F0 0-41", "F1 42-200"), spans(membership, N6));
        assertEquals(List.of(new TimeAxis.Mark(40, N1, TimeAxis.Kind.MEMBERSHIP, "add n6"),
                new TimeAxis.Mark(48, N1, TimeAxis.Kind.MEMBERSHIP, "add n6 committed at 2"),
                new TimeAxis.Mark(120, N1, TimeAxis.Kind.MEMBERSHIP, "remove n2"),
                new TimeAxis.Mark(124, N1, TimeAxis.Kind.MEMBERSHIP, "remove n2 committed at 3"),
                new TimeAxis.Mark(125, N3, TimeAxis.Kind.REFUSED, "add n2 (NOT_LEADER)")), membership.marks());
        // lab-clients: two client lanes after the servers, with no spans; n2 is cut off with the client n7.
        TimeAxis clients = TimeAxis.of(LabSession.replay(fixture("lab-clients")));
        assertEquals(7, clients.lanes().size());
        assertFalse(clients.lane(N6).server());
        assertEquals(List.of(), clients.lane(N7).spans());
        assertEquals(List.of(new TimeAxis.Cut(80, 159, List.of(N2, N7))), clients.cuts());
        assertEquals(List.of(new TimeAxis.Mark(58, N6, TimeAxis.Kind.DONE, "x=1"),
                new TimeAxis.Mark(72, N7, TimeAxis.Kind.DONE, "?x = 1 @2"),
                new TimeAxis.Mark(90, N6, TimeAxis.Kind.DONE, "x=2"),
                new TimeAxis.Mark(210, N7, TimeAxis.Kind.DONE, "?x = 2 @4")), clients.marks());
        assertEquals("done ?x = 2 @4", clients.marks().getLast().describe());
        // A client has no status; asking for one fails.
        assertThrows(IllegalArgumentException.class, () -> clients.status(N6, 10));
        // With regions (ADR-0035) a server's lane carries its letter.
        TimeAxis placed = TimeAxis.of(new LabSession(LabSetup.DEFAULT.withRegions("abbaa", 6)));
        assertEquals("n2 b", placed.lane(N2).label());
        assertEquals("# chronos-axis/1 end=0 servers=5 clients=0\nn1@a F0 0-0\nn2@b F0 0-0\nn3@b F0 0-0\nn4@a F0 0-0\n"
                + "n5@a F0 0-0\n", placed.format());
        assertEquals("n1", TimeAxis.of(new LabSession(LabSetup.DEFAULT)).lane(N1).label());
    }

    private void everyKindOfNoteMakesItsMarkAndNoOtherDoes() {
        var held = new RequestId(N6, 3, 1, 0, 2); // a FIFO write that names write 2 (ADR-0028)
        List<Object[]> expected = List.of(
                new Object[] {new TransferAborted(1, N2), TimeAxis.Kind.TRANSFER, "to n2 aborted"},
                new Object[] {new TransferRejected(N2, TransferRejected.Reason.NOT_LEADER), TimeAxis.Kind.REFUSED,
                        "transfer to n2 (NOT_LEADER)"},
                new Object[] {new AutoTransferRejected(AutoTransferRejected.Reason.NO_TARGET), TimeAxis.Kind.REFUSED,
                        "transfer (auto) (NO_TARGET)"},
                new Object[] {new MembershipChangeAborted(1, new AddServer(N6), MembershipChangeAborted.Reason.TIMEOUT),
                        TimeAxis.Kind.MEMBERSHIP, "add n6 aborted (TIMEOUT)"},
                new Object[] {new MembershipChangeRejected(new RemoveServer(N2), MembershipChangeRejected.Reason.BUSY),
                        TimeAxis.Kind.REFUSED, "remove n2 (BUSY)"},
                new Object[] {new SnapshotTaken(8, 1), TimeAxis.Kind.SNAPSHOT, "taken at 8"},
                new Object[] {new SnapshotInstalled(8, 1), TimeAxis.Kind.SNAPSHOT, "installed at 8"},
                new Object[] {new RequestHeld(held), TimeAxis.Kind.HELD, "n6#3"},
                new Object[] {new QueryHeld(N6, 2, ReadMode.SERIALIZABLE, 7, 5), TimeAxis.Kind.HELD, "read n6#2 until 7"},
                new Object[] {new CommandRejected("x=1", N1), TimeAxis.Kind.REFUSED, "x=1"},
                new Object[] {new CommandCompleted("x=1", 2), TimeAxis.Kind.DONE, "x=1"},
                new Object[] {new QueryAnswered("x", null, 3, ReadMode.READ_INDEX, 10, 1), TimeAxis.Kind.DONE, "?x = - @3"},
                new Object[] {new CommandAbandoned("x=1"), TimeAxis.Kind.ABANDONED, "x=1"},
                new Object[] {new SessionOpened(4, 1), TimeAxis.Kind.SESSION, "4 opened"},
                new Object[] {new SessionLost(4), TimeAxis.Kind.SESSION, "4 lost"});
        for (Object[] row : expected) {
            var mark = TimeAxis.markOf(9, N3, (chronos.network.Observation) row[0]).orElseThrow();
            assertEquals(new TimeAxis.Mark(9, N3, (TimeAxis.Kind) row[1], (String) row[2]), mark);
        }
        assertEquals(Optional.empty(), TimeAxis.markOf(9, N3, new RaftState(1, Role.LEADER, N3, N3)));
        assertEquals(Optional.empty(), TimeAxis.markOf(9, N3, new EntryAppended(1, 1, "x=1", null)));
    }

    private void aHandBuiltTraceShowsTheEndOfEachTick() {
        var trace = new ArrayList<TraceEvent>();
        for (NodeId node : List.of(N1, N2, N3, N4, N5)) {
            trace.add(new TraceEvent.Observed(new SimTime(0), node, new RaftState(0, Role.FOLLOWER, null, null)));
        }
        trace.add(new TraceEvent.Crashed(new SimTime(0), N2)); // down from tick 0: no empty span before it
        // Two notes in one tick: only the second is the end of the tick.
        trace.add(new TraceEvent.Observed(new SimTime(3), N1, new RaftState(1, Role.CANDIDATE, N1, null)));
        trace.add(new TraceEvent.Observed(new SimTime(3), N1, new RaftState(1, Role.LEADER, N1, N1)));
        // A partition healed in its own tick leaves no cut; one replaced by another ends where the next begins.
        trace.add(new TraceEvent.Partitioned(new SimTime(4), List.of(N1), List.of(N2, N3, N4, N5)));
        trace.add(new TraceEvent.Healed(new SimTime(4)));
        trace.add(new TraceEvent.Partitioned(new SimTime(5), List.of(N1), List.of(N2, N3, N4, N5)));
        trace.add(new TraceEvent.Partitioned(new SimTime(7), List.of(N3), List.of(N1, N2, N4, N5)));
        trace.add(new TraceEvent.Recovered(new SimTime(8), N2));
        trace.add(new TraceEvent.Observed(new SimTime(8), N2, new RaftState(0, Role.FOLLOWER, null, null)));
        TimeAxis axis = TimeAxis.of(LabSetup.DEFAULT, trace, List.of(), 10);
        assertEquals(List.of("F0 0-2", "L1 3-10"), spans(axis, N1));
        assertEquals(List.of("D0 0-7", "F0 8-10"), spans(axis, N2));
        assertEquals(List.of("F0 0-10"), spans(axis, N3));
        assertEquals(List.of(new TimeAxis.Cut(5, 6, List.of(N1)), new TimeAxis.Cut(7, 10, List.of(N3))), axis.cuts());
        // A run with no event after tick 0 still covers every tick to its end.
        assertEquals(List.of("F0 0-0"), spans(TimeAxis.of(new LabSession(LabSetup.DEFAULT)), N1));
    }

    private void invalidInputFailsExplicitly() {
        var late = List.<TraceEvent>of(new TraceEvent.Crashed(new SimTime(11), N2));
        assertThrows(IllegalArgumentException.class, () -> TimeAxis.of(LabSetup.DEFAULT, late, List.of(), 10));
        // A late note that changes no span fails too, by the trace check itself (found by the probe: TA11).
        var lateNote = List.<TraceEvent>of(new TraceEvent.Observed(new SimTime(11), N1, new SnapshotTaken(1, 1)));
        assertThrows(IllegalArgumentException.class, () -> TimeAxis.of(LabSetup.DEFAULT, lateNote, List.of(), 10));
        var unordered = List.<TraceEvent>of(new TraceEvent.Crashed(new SimTime(5), N2),
                new TraceEvent.Recovered(new SimTime(4), N2));
        assertThrows(IllegalArgumentException.class, () -> TimeAxis.of(LabSetup.DEFAULT, unordered, List.of(), 10));
        var stranger = List.<TraceEvent>of(new TraceEvent.Observed(new SimTime(1), new NodeId(9), new SnapshotTaken(1, 1)));
        assertThrows(IllegalArgumentException.class, () -> TimeAxis.of(LabSetup.DEFAULT, stranger, List.of(), 10));
        var crashedClient = List.<TraceEvent>of(new TraceEvent.Crashed(new SimTime(1), N6));
        assertThrows(IllegalArgumentException.class, () -> TimeAxis.of(LabSetup.DEFAULT.withClients(1, ReadMode.READ_INDEX, 1),
                crashedClient, List.of(), 10));
        var action = List.<LabAction>of(new LabAction.Heal(new SimTime(11)));
        assertThrows(IllegalArgumentException.class, () -> TimeAxis.of(LabSetup.DEFAULT, List.of(), action, 10));
        TimeAxis axis = TimeAxis.of(new LabSession(LabSetup.DEFAULT));
        assertThrows(IllegalArgumentException.class, () -> axis.status(N1, 1));
        assertThrows(IllegalArgumentException.class, () -> axis.side(-1));
        assertThrows(IllegalArgumentException.class, () -> axis.lane(N6));
    }
}
