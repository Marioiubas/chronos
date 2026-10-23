package chronos.visualization;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.TraceFormat;
import java.util.List;
import java.util.Optional;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The read model against the default five-node run (n1, n4, n5 candidates at t=23-24; n1 leads from t=27). */
public final class ClusterViewTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);

    public static List<TestCase> cases() {
        var suite = new ClusterViewTest();
        return List.of(
                new TestCase("ClusterViewTest.statusesFollowRolesAndCrashes", suite::statusesFollowRolesAndCrashes),
                new TestCase("ClusterViewTest.logsMarkCommittedEntries", suite::logsMarkCommittedEntries),
                new TestCase("ClusterViewTest.logsAfterASnapshotKeepTheirIndexes", suite::logsAfterASnapshotKeepTheirIndexes),
                new TestCase("ClusterViewTest.inFlightMessagesProgressAlongTheirLinks", suite::inFlightMessagesProgressAlongTheirLinks),
                new TestCase("ClusterViewTest.partitionSideAndRecentEventsFollowTheTrace", suite::partitionSideAndRecentEventsFollowTheTrace),
                new TestCase("ClusterViewTest.progressStaysAtOneWhileJitterDelaysAMessage", suite::progressStaysAtOneWhileJitterDelaysAMessage),
                new TestCase("ClusterViewTest.viewValuesRejectInconsistentFields", suite::viewValuesRejectInconsistentFields)
        );
    }

    private static List<NodeView.Status> statuses(ClusterView view) {
        return view.nodes().stream().map(NodeView::status).toList();
    }

    private void statusesFollowRolesAndCrashes() {
        var session = new LabSession(LabSetup.DEFAULT);
        var start = session.view();
        assertEquals(SimTime.ZERO, start.now());
        assertEquals(List.of(NodeView.Status.FOLLOWER, NodeView.Status.FOLLOWER, NodeView.Status.FOLLOWER,
                NodeView.Status.FOLLOWER, NodeView.Status.FOLLOWER), statuses(start));
        assertEquals(Optional.empty(), start.leader());
        session.advanceTo(new SimTime(24));
        assertEquals(List.of(NodeView.Status.CANDIDATE, NodeView.Status.FOLLOWER, NodeView.Status.FOLLOWER,
                NodeView.Status.CANDIDATE, NodeView.Status.CANDIDATE), statuses(session.view()));
        session.advanceTo(new SimTime(30));
        session.crash(N3);
        var view = session.view();
        assertEquals(List.of(NodeView.Status.LEADER, NodeView.Status.FOLLOWER, NodeView.Status.DOWN,
                NodeView.Status.FOLLOWER, NodeView.Status.FOLLOWER), statuses(view));
        assertEquals(Optional.of(N1), view.leader());
        var n1 = view.node(N1);
        assertEquals(1L, n1.term());
        assertEquals(N1, n1.votedFor());
        assertEquals(N1, n1.leader());
        assertEquals(N1, view.node(N2).leader());
        assertFalse(view.failed());
        assertThrows(IllegalArgumentException.class, () -> view.node(new NodeId(6)));
    }

    private void logsMarkCommittedEntries() {
        var session = new LabSession(LabSetup.DEFAULT);
        session.advanceTo(new SimTime(40));
        session.command(N1, "x=1");
        // Appended at the leader, not yet acknowledged by anyone.
        var leader = session.view().node(N1);
        assertEquals(List.of(new EntryView(1, 1, "noop", true), new EntryView(2, 1, "x=1", false)), leader.log());
        assertEquals(1L, leader.commitIndex());
        assertEquals(1, leader.applied());
        // Two ticks to followers and two back: committed at t=44.
        session.advanceTo(new SimTime(44));
        leader = session.view().node(N1);
        assertEquals(List.of(new EntryView(1, 1, "noop", true), new EntryView(2, 1, "x=1", true)), leader.log());
        assertEquals(2, leader.applied());
        // A follower learns the new commit index with the next heartbeat.
        assertEquals(1L, session.view().node(N2).commitIndex());
    }

    private void logsAfterASnapshotKeepTheirIndexes() {
        // ADR-0020, threshold 2: the first acknowledgement commits x=1 and compacts through it (the no-op and x=1);
        // the second commits y=2, one short of the next snapshot. A third command follows.
        var session = new LabSession(LabSetup.DEFAULT.withSnapshotThreshold(2));
        session.advanceTo(new SimTime(40));
        session.command(N1, "x=1");
        session.command(N1, "y=2");
        session.advanceTo(new SimTime(50));
        session.command(N1, "z=3");
        var leader = session.view().node(N1);
        assertEquals(2L, leader.snapshotIndex());
        assertEquals(List.of(new EntryView(3, 1, "y=2", true), new EntryView(4, 1, "z=3", false)), leader.log());
        assertEquals(3L, leader.commitIndex());
        assertEquals(3, leader.applied());
        // Without a snapshot the index is 0, as in every earlier view.
        assertEquals(0L, new LabSession(LabSetup.DEFAULT).view().node(N1).snapshotIndex());
        // The view checks the log against the snapshot: a commit index below the snapshot is inconsistent.
        assertThrows(IllegalArgumentException.class,
                () -> new NodeView(N1, NodeView.Status.FOLLOWER, 1, null, null, List.of(), 2, 0, 3));
        assertThrows(IllegalArgumentException.class,
                () -> new NodeView(N1, NodeView.Status.FOLLOWER, 1, null, null, List.of(new EntryView(1, 1, "noop", false)), 0, 0,
                        -1));
        // A clock reading and a lease end are never negative, and a clock runs at a rate of at least 1 (ADR-0024).
        assertEquals(1000, new NodeView(N1, NodeView.Status.FOLLOWER, 1, null, null, List.of(), 0, 0, 0).rate());
        assertThrows(IllegalArgumentException.class,
                () -> new NodeView(N1, NodeView.Status.FOLLOWER, 1, null, null, List.of(), 0, 0, 0, -1, 1000, 0));
        assertThrows(IllegalArgumentException.class,
                () -> new NodeView(N1, NodeView.Status.FOLLOWER, 1, null, null, List.of(), 0, 0, 0, 5, 0, 0));
        assertThrows(IllegalArgumentException.class,
                () -> new NodeView(N1, NodeView.Status.FOLLOWER, 1, null, null, List.of(), 0, 0, 0, 5, 1000, -1));
    }

    private void inFlightMessagesProgressAlongTheirLinks() {
        var session = new LabSession(LabSetup.DEFAULT);
        session.advanceTo(new SimTime(23));
        var votes = session.view().inFlight();
        // n1 and n5 each ask the other four at t=23.
        assertEquals(8, votes.size());
        assertTrue(votes.stream().allMatch(message -> message.kind().equals("RequestVote") && message.progress() == 0.0));
        assertEquals(N1, votes.getFirst().source());
        session.advanceTo(new SimTime(24));
        var midway = session.view().inFlight().stream().filter(message -> message.sentAt().ticks() == 23).toList();
        assertEquals(8, midway.size());
        assertTrue(midway.stream().allMatch(message -> message.progress() == 0.5));
        session.advanceTo(new SimTime(40));
        session.command(N1, "x=1");
        var appends = session.view().inFlight().stream().map(MessageView::kind).toList();
        assertEquals(List.of("AppendEntries+1", "AppendEntries+1", "AppendEntries+1", "AppendEntries+1"), appends);
        // Delivered or dropped messages leave the view.
        session.advanceTo(new SimTime(42));
        assertTrue(session.view().inFlight().stream().noneMatch(message -> message.kind().startsWith("AppendEntries+")));
    }

    private void partitionSideAndRecentEventsFollowTheTrace() {
        var session = new LabSession(LabSetup.DEFAULT);
        session.advanceTo(new SimTime(30));
        session.partition(List.of(N2, N1));
        assertEquals(List.of(N1, N2), session.view().partitionSide());
        session.advanceTo(new SimTime(200));
        session.heal();
        var view = session.view();
        assertEquals(List.of(), view.partitionSide());
        var trace = session.cluster().network().trace();
        assertTrue(trace.size() > ClusterView.RECENT_EVENTS);
        assertEquals(ClusterView.RECENT_EVENTS, view.recentEvents().size());
        assertEquals(TraceFormat.line(trace.getLast()), view.recentEvents().getLast());
        assertEquals("t=200 HEAL", view.recentEvents().getLast());
    }

    private void progressStaysAtOneWhileJitterDelaysAMessage() {
        // Latency 2 plus up to 6 ticks of jitter: some messages travel longer than their link's latency.
        var session = new LabSession(LabSetup.DEFAULT.with(new NetworkConditions(9, 6, 0)));
        int overdue = 0;
        for (int tick = 1; tick <= 80; tick++) {
            session.advance(1);
            for (MessageView message : session.view().inFlight()) {
                assertTrue(message.progress() >= 0 && message.progress() <= 1);
                if (session.now().ticks() - message.sentAt().ticks() > 2) {
                    assertTrue(message.progress() == 1.0);
                    overdue++;
                }
            }
        }
        assertTrue(overdue > 0);
    }

    private void viewValuesRejectInconsistentFields() {
        var entries = List.of(new EntryView(1, 1, "noop", true));
        assertThrows(IllegalArgumentException.class,
                () -> new NodeView(N1, NodeView.Status.FOLLOWER, 1, null, null, entries, 2, 0, 0));
        assertThrows(IllegalArgumentException.class,
                () -> new NodeView(N1, NodeView.Status.FOLLOWER, 1, null, null, entries, 0, 1, 0));
        assertThrows(IllegalArgumentException.class,
                () -> new NodeView(N1, NodeView.Status.FOLLOWER, -1, null, null, entries, 1, 1, 0));
        assertThrows(IllegalArgumentException.class, () -> new EntryView(0, 1, "x", false));
        assertThrows(IllegalArgumentException.class,
                () -> new MessageView(1, N1, N2, "RequestVote", SimTime.ZERO, 1.5));
        assertThrows(IllegalArgumentException.class,
                () -> new MessageView(1, N1, N2, "RequestVote", SimTime.ZERO, Double.NaN));
    }
}
