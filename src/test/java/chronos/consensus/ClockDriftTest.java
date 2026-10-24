package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceFormat;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** ADR-0029: seeded drift on every server's clock, and a fast follower's clock, on real clusters. */
public final class ClockDriftTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final RaftConfig TIMING = new RaftConfig(20, 40, 8);

    public static List<TestCase> cases() {
        var suite = new ClockDriftTest();
        return List.of(
                new TestCase("ClockDriftTest.everyServersClockDriftsAndNoClientsDoes", suite::everyServersClockDriftsAndNoClientsDoes),
                new TestCase("ClockDriftTest.aFastFollowerDeposesTheLeaderOnlyWithoutPreVote", suite::aFastFollowerDeposesTheLeaderOnlyWithoutPreVote),
                new TestCase("ClockDriftTest.aSpareIsAServerAndItsClockDriftsToo", suite::aSpareIsAServerAndItsClockDriftsToo)
        );
    }

    /** The trace's lines, as {@link TraceFormat#line} prints them. */
    private static List<String> lines(RaftCluster cluster) {
        return cluster.network().trace().stream().map(TraceFormat::line).toList();
    }

    private void everyServersClockDriftsAndNoClientsDoes() {
        // Seed 0, drift 300: the five servers draw 758, 713, 922, 1194, and 1120 (one draw each on its clock stream);
        // the two clients keep exact clocks, so the monitor can date a read's start by its client's reading.
        // n4's first timeout of 24 of its ticks fires at ceil(24000 / 1194) = 21, and n5's of 23 at
        // ceil(23000 / 1120) = 21 too, but after n4's (started later at t=0, in node order): n4 asks first, the
        // others grant it at t=23, and n4 leads term 1 from t=25.
        var servers = List.of(N1, N2, new NodeId(3), new NodeId(4), new NodeId(5));
        var clients = new TreeMap<NodeId, RaftClient>();
        clients.put(new NodeId(6), new RaftClient(servers, List.of("x=1"), RaftClient.Mode.EXACTLY_ONCE, 40, 20));
        clients.put(new NodeId(7), new RaftClient(servers, List.of("?x"), RaftClient.Mode.EXACTLY_ONCE, 50, 20));
        var cluster = RaftCluster.withClients(Topology.fullMesh(7, 2), TIMING, new NetworkConditions(0, 0, 0, 300),
                clients);
        var network = cluster.network();
        assertEquals(List.of("t=0 CLOCK n1 rate=758", "t=0 CLOCK n2 rate=713", "t=0 CLOCK n3 rate=922",
                "t=0 CLOCK n4 rate=1194", "t=0 CLOCK n5 rate=1120"), lines(cluster).subList(0, 5));
        assertEquals(1000, network.clockRate(new NodeId(6)));
        assertEquals(1000, network.clockRate(new NodeId(7)));
        // The clock draws only: no election timer has been drawn before the run.
        assertEquals(5L, network.draws());
        network.runUntil(new SimTime(80), 10_000);
        assertEquals(Map.of(1L, new NodeId(4)), RaftInvariants.leaders(network.trace()));
        assertTrue(lines(cluster).contains("t=25 NOTE n4 RaftState[term=1, role=LEADER, votedFor=n4, leader=n4]"));
        assertEquals(List.of(), cluster.violations());
    }

    private void aSpareIsAServerAndItsClockDriftsToo() {
        // ADR-0029 item 3: RaftCluster names its servers, members and spares. Seed 0, drift 300: n1 to n5 draw 758, 713,
        // 922, 1194, and 1120 as before, and the spare n6 draws 336 of 0..600 on its own stream, so it runs at 1036.
        var cluster = RaftCluster.withSpares(Topology.fullMesh(6, 2), TIMING, new NetworkConditions(0, 0, 0, 300),
                Map.of(), List.of(new NodeId(6)));
        assertEquals(List.of("t=0 CLOCK n1 rate=758", "t=0 CLOCK n2 rate=713", "t=0 CLOCK n3 rate=922",
                "t=0 CLOCK n4 rate=1194", "t=0 CLOCK n5 rate=1120", "t=0 CLOCK n6 rate=1036"), lines(cluster));
        assertEquals(6L, cluster.network().draws());
    }

    private void aFastFollowerDeposesTheLeaderOnlyWithoutPreVote() {
        // Five exact servers at seed 0, latency 2; n1 leads term 1 (from t=27 under the vote lease, from t=31 after
        // the pre-vote round under PreVote). From t=60 n2's clock runs at 4000: its timeouts of 20 to 40 of its ticks
        // last 5 to 10 true ticks, at most the 8 between n1's heartbeats, so it times out while n1 still leads.
        // - With the vote lease alone, n2 raises its term (2 at t=68); nobody grants its vote, but its refusal of
        //   n1's next AppendEntries (sent at t=69) carries term 2 and deposes n1 at t=71. The others still refuse
        //   until 20 of their ticks after n1's last heartbeat; n2 tries terms 3 and 4 and leads term 5 from t=95.
        // - With PreVote, n2 only asks for pre-votes (a pre-candidate at t=72, 79, ...), which servers that hear from
        //   n1 refuse: its term stays 1, and n1 leads throughout.
        for (boolean preVote : List.of(false, true)) {
            RaftConfig config = preVote ? TIMING.withPreVote(true) : TIMING.withVoteLease(true);
            var cluster = new RaftCluster(Topology.fullMesh(5, 2), config, NetworkConditions.FIXED);
            var network = cluster.network();
            network.scheduleClockRate(new SimTime(60), N2, 4000);
            network.runUntil(new SimTime(160), 10_000);
            var lines = lines(cluster);
            if (preVote) {
                assertTrue(lines.contains("t=31 NOTE n1 RaftState[term=1, role=LEADER, votedFor=n1, leader=n1]"));
                assertEquals(Map.of(1L, N1), RaftInvariants.leaders(network.trace()));
                assertEquals(1L, cluster.node(N2).state().term());
                // n2 did time out: it asked for pre-votes at t=72 and was refused.
                assertTrue(lines.contains("t=72 NOTE n2 RaftState[term=1, role=PRE_CANDIDATE, votedFor=n1, leader=null]"));
            } else {
                assertTrue(lines.contains("t=27 NOTE n1 RaftState[term=1, role=LEADER, votedFor=n1, leader=n1]"));
                assertEquals(Map.of(1L, N1, 5L, N2), RaftInvariants.leaders(network.trace()));
                assertTrue(lines.contains("t=71 NOTE n1 RaftState[term=2, role=FOLLOWER, votedFor=null, leader=null]"));
                assertTrue(lines.contains("t=95 NOTE n2 RaftState[term=5, role=LEADER, votedFor=n2, leader=n2]"));
            }
            assertEquals(List.of(), cluster.violations());
        }
    }
}
