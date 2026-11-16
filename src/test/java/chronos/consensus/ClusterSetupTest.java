package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Link;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.testing.TestSupport.TestCase;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import static chronos.testing.TestSupport.*;

/** ADR-0039: a cluster keeps how it was built as data, and builds the same cluster again from it. */
public final class ClusterSetupTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N5 = new NodeId(5);

    public static List<TestCase> cases() {
        var suite = new ClusterSetupTest();
        return List.of(
                new TestCase("ClusterSetupTest.aClusterKeepsItsSetupAndIsBuiltAgainFromIt",
                        suite::aClusterKeepsItsSetupAndIsBuiltAgainFromIt),
                new TestCase("ClusterSetupTest.aSetupRefusesWhatNoClusterIs", suite::aSetupRefusesWhatNoClusterIs)
        );
    }

    private void aClusterKeepsItsSetupAndIsBuiltAgainFromIt() {
        Topology topology = Topology.fullMesh(5, 3);
        RaftConfig config = new RaftConfig(20, 40, 8).withPreVote(true).withSessionTimeout(60);
        var conditions = new NetworkConditions(9, 1, 50, 20);
        List<NodeId> servers = List.of(N1, new NodeId(2), new NodeId(3), N4);
        ClientPolicy policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 10, 30).readingAt(N4)
                .withSession(new SessionPolicy(20, SessionPolicy.AfterExpiry.REREGISTER, true)).withSeen(true);
        var cluster = RaftCluster.withSpares(topology, config, conditions,
                Map.of(N5, new RaftClient(servers, List.of("x=1", "?x"), policy)), List.of(N4));
        ClusterSetup setup = cluster.setup();
        assertEquals(topology.nodes(), setup.nodes());
        assertEquals(topology.links(), setup.links());
        assertEquals(20, setup.links().size());
        assertEquals(config, setup.config());
        assertEquals(conditions, setup.conditions());
        assertEquals(List.of(N4), setup.spares());
        assertEquals(servers, setup.servers());
        assertEquals(new ClusterSetup.Client(List.of("x=1", "?x"), policy), setup.clients().get(N5));

        // An operation handed to the client later is an input, not part of the setup.
        cluster.network().scheduleInput(new SimTime(5), N5, new ClientCommand("y=2"));
        cluster.network().runUntil(new SimTime(50), 100_000);
        assertEquals(List.of("x=1", "?x", "y=2"), cluster.clients().get(N5).operations());
        assertEquals(List.of("x=1", "?x"), cluster.setup().clients().get(N5).operations());

        // Built again from the setup, and driven the same way, the cluster gives the same trace.
        RaftCluster again = RaftCluster.of(setup);
        assertEquals(setup, again.setup());
        again.network().scheduleInput(new SimTime(5), N5, new ClientCommand("y=2"));
        again.network().runUntil(new SimTime(50), 100_000);
        assertEquals(cluster.network().trace(), again.network().trace());
        assertEquals(cluster.bootstrap(), again.bootstrap());

        // A cluster started from given logs has no setup to give back.
        var fromLogs = new RaftCluster(Topology.fullMesh(3, 2), new RaftConfig(20, 40, 8), NetworkConditions.FIXED,
                Map.of(N1, List.of(new LogEntry(1, "a"))));
        assertThrows(IllegalStateException.class, fromLogs::setup);
        // An empty map of logs is not a given log.
        var plain = new RaftCluster(Topology.fullMesh(3, 2), new RaftConfig(20, 40, 8), NetworkConditions.FIXED);
        assertEquals(List.of(), plain.setup().spares());
        assertEquals(new TreeMap<NodeId, ClusterSetup.Client>(), new TreeMap<>(plain.setup().clients()));

        // Spares given in any order are kept in node order, so one cluster has one setup (the plan audit's X22).
        var reversed = RaftCluster.withSpares(Topology.fullMesh(5, 2), new RaftConfig(20, 40, 8),
                NetworkConditions.FIXED, Map.of(), List.of(N5, N4));
        assertEquals(List.of(N4, N5), reversed.setup().spares());
        assertEquals(reversed.setup(), RaftCluster.of(reversed.setup()).setup());
    }

    private void aSetupRefusesWhatNoClusterIs() {
        RaftConfig config = new RaftConfig(20, 40, 8);
        List<NodeId> nodes = List.of(N1, new NodeId(2));
        List<Link> links = Topology.fullMesh(2, 1).links();
        var client = new ClusterSetup.Client(List.of(), ClientPolicy.of(RaftClient.Mode.AT_MOST_ONCE, 1, 10));
        assertThrows(IllegalArgumentException.class, () -> new ClusterSetup(List.of(new NodeId(2), N1), links, config,
                NetworkConditions.FIXED, new TreeMap<>(), List.of()));
        assertThrows(IllegalArgumentException.class, () -> new ClusterSetup(nodes, links, config,
                NetworkConditions.FIXED, new TreeMap<>(Map.of(N5, client)), List.of()));
        assertThrows(IllegalArgumentException.class, () -> new ClusterSetup(nodes, links, config,
                NetworkConditions.FIXED, new TreeMap<>(Map.of(N1, client)), List.of(N1)));
        assertThrows(IllegalArgumentException.class, () -> new ClusterSetup(nodes, links, config,
                NetworkConditions.FIXED, new TreeMap<>(), List.of(N5)));
    }
}
