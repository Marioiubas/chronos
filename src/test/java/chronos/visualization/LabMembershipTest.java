package chronos.visualization;

import chronos.consensus.MembershipChangeRejected;
import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.TraceEvent;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** ADR-0026: spares in the lab setup, membership changes as script lines, and the membership in the read model. */
public final class LabMembershipTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N6 = new NodeId(6);
    private static final NodeId N7 = new NodeId(7);
    /** Five members and one spare, n6. */
    private static final LabSetup SETUP = LabSetup.DEFAULT.withSpares(1);

    public static List<TestCase> cases() {
        var suite = new LabMembershipTest();
        return List.of(
                new TestCase("LabMembershipTest.sparesComeAfterTheMembersAndBeforeTheClients", suite::sparesComeAfterTheMembersAndBeforeTheClients),
                new TestCase("LabMembershipTest.scriptsCarrySparesAndMembershipChanges", suite::scriptsCarrySparesAndMembershipChanges),
                new TestCase("LabMembershipTest.aSpareIsAddedAndAMemberRemovedAndBothReplay", suite::aSpareIsAddedAndAMemberRemovedAndBothReplay),
                new TestCase("LabMembershipTest.theViewMarksServersOutsideTheMembershipThatCounts", suite::theViewMarksServersOutsideTheMembershipThatCounts)
        );
    }

    private void sparesComeAfterTheMembersAndBeforeTheClients() {
        var withClients = SETUP.withClients(2, ReadMode.READ_INDEX, 1);
        assertEquals(List.of(N6), withClients.spareNodes());
        assertEquals(6, withClients.servers().size());
        assertEquals(List.of(N7, new NodeId(8)), withClients.clientNodes());
        assertEquals(8, withClients.topology().nodes().size());
        // Every other change keeps the spares; on another cluster they stay too.
        for (LabSetup changed : List.of(SETUP.with(new chronos.network.NetworkConditions(7, 1, 0)), SETUP.withPreVote(true),
                SETUP.withCheckQuorum(true), SETUP.withVoteLease(true), SETUP.withSnapshotThreshold(8),
                SETUP.withSessionTimeout(40), SETUP.withVoteLease(true).withLeaseBound(1100),
                SETUP.withClients(1, ReadMode.LOCAL, 1),
                SETUP.on(3, 1, SETUP.config(), SETUP.conditions()))) {
            assertEquals(1, changed.spares());
        }
        // Without spares nothing changes.
        assertEquals(0, LabSetup.DEFAULT.spares());
        assertEquals(List.of(), LabSetup.DEFAULT.spareNodes());
        assertEquals(LabSetup.DEFAULT, LabSetup.DEFAULT.withSpares(0));
        assertThrows(IllegalArgumentException.class, () -> LabSetup.DEFAULT.withSpares(-1));
    }

    private void scriptsCarrySparesAndMembershipChanges() {
        String text = "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 spares=1\n"
                + "t=40 add n1 n6\nt=120 remove n1 n2\nt=200 end\n";
        var script = LabScript.parse(text);
        assertEquals(SETUP, script.setup());
        assertEquals(List.of(new LabAction.AddServer(new SimTime(40), N1, N6),
                new LabAction.RemoveServer(new SimTime(120), N1, N2)), script.actions());
        assertEquals(text, script.format());
        // n6 is a spare with spares=1 and unknown without; the default header has no spares field.
        assertThrows(IllegalArgumentException.class, () -> new LabScript(LabSetup.DEFAULT,
                List.of(new LabAction.AddServer(new SimTime(40), N1, N6)), new SimTime(50)));
        assertThrows(IllegalArgumentException.class, () -> new LabScript(LabSetup.DEFAULT,
                List.of(new LabAction.RemoveServer(new SimTime(40), N1, N6)), new SimTime(50)));
        // Both nodes of either line must exist: the one asked and the one added or removed.
        for (LabAction action : List.<LabAction>of(new LabAction.AddServer(new SimTime(40), new NodeId(9), N6),
                new LabAction.RemoveServer(new SimTime(40), new NodeId(9), N2))) {
            assertThrows(IllegalArgumentException.class, () -> new LabScript(SETUP, List.of(action), new SimTime(50)));
        }
        assertFalse(LabScript.header(LabSetup.DEFAULT).contains("spares"));
        for (String bad : List.of("t=40 add n1", "t=40 remove n1 n2 n3", "t=40 add n1 six")) {
            assertThrows(IllegalArgumentException.class, () -> LabScript.parse(
                    "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 spares=1\n"
                            + bad + "\nt=200 end\n"));
        }
    }

    private void aSpareIsAddedAndAMemberRemovedAndBothReplay() {
        // n1 leads from t=27. Asked at t=40, it adds n6, committed at t=48; asked at t=120, it removes n2, committed
        // at t=124. n3, asked at t=125 to add n2 back, does not lead: it refuses visibly.
        var session = new LabSession(SETUP);
        session.advanceTo(new SimTime(40));
        session.addServer(N1, N6);
        session.advanceTo(new SimTime(50));
        assertEquals(List.of(N1, N2, N3, new NodeId(4), new NodeId(5), N6), session.view().membership());
        session.advanceTo(new SimTime(120));
        session.removeServer(N1, N2);
        session.advanceTo(new SimTime(125));
        assertEquals(List.of(N1, N3, new NodeId(4), new NodeId(5), N6), session.view().membership());
        session.addServer(N3, N2);
        assertTrue(session.cluster().network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Observed(
                SimTime time, NodeId node, MembershipChangeRejected rejected) && time.ticks() == 125 && node.equals(N3)
                && rejected.reason() == MembershipChangeRejected.Reason.NOT_LEADER));
        assertEquals(List.of(new LabAction.AddServer(new SimTime(40), N1, N6),
                new LabAction.RemoveServer(new SimTime(120), N1, N2), new LabAction.AddServer(new SimTime(125), N3, N2)),
                session.actions());
        session.advanceTo(new SimTime(200));
        assertEquals(session.cluster().network().trace(),
                LabSession.replay(LabScript.parse(session.script().format())).cluster().network().trace());
        // Refused before anything is recorded: a client either way, and an unknown server.
        var withClient = new LabSession(SETUP.withClients(1, ReadMode.READ_INDEX, 1));
        assertThrows(IllegalArgumentException.class, () -> withClient.addServer(N1, N7));
        assertThrows(IllegalArgumentException.class, () -> withClient.removeServer(N7, N2));
        assertThrows(IllegalArgumentException.class, () -> withClient.addServer(N1, new NodeId(9)));
        assertEquals(List.of(), withClient.actions());
    }

    private void theViewMarksServersOutsideTheMembershipThatCounts() {
        var session = new LabSession(SETUP);
        // Before anyone leads, the committed membership counts: the spare is outside.
        ClusterView start = session.view();
        assertTrue(start.leader().isEmpty());
        assertTrue(start.outsideMembership(N6));
        assertFalse(start.outsideMembership(N1));
        session.advanceTo(new SimTime(30));
        ClusterView led = session.view();
        assertEquals(List.of(N1, N2, N3, new NodeId(4), new NodeId(5)), led.node(N1).members());
        assertEquals(List.of(), led.node(N6).members());
        assertTrue(led.outsideMembership(N6));
        // A client is not a server, so it is never outside; a view without a membership has everyone inside.
        var withClient = new LabSession(SETUP.withClients(1, ReadMode.READ_INDEX, 1));
        assertFalse(withClient.view().outsideMembership(N7));
        var old = new ClusterView(led.now(), led.nodes(), led.clients(), led.partitionSide(), led.inFlight(),
                led.recentEvents(), java.util.Optional.empty(), false);
        assertFalse(old.outsideMembership(N6));
        // Once n6 is added, the leader's own membership counts it at once, before the change commits: asked at
        // t=30, n1 catches n6 up and appends the configuration at t=34, committed at t=38. At t=35 the committed
        // membership still lacks n6, and the view goes by the leader's own.
        session.addServer(N1, N6);
        session.advanceTo(new SimTime(35));
        assertEquals(List.of(N1, N2, N3, new NodeId(4), new NodeId(5)), session.view().membership());
        assertEquals(List.of(N1, N2, N3, new NodeId(4), new NodeId(5), N6), session.view().node(N1).members());
        assertFalse(session.view().outsideMembership(N6));
        session.advanceTo(new SimTime(40));
        assertEquals(List.of(N1, N2, N3, new NodeId(4), new NodeId(5), N6), session.view().membership());
    }
}
