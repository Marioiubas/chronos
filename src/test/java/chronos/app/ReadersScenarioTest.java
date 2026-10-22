package chronos.app;

import chronos.consensus.QueryReply;
import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.List;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** v1.11 readers demo (ADR-0022): readers at the leader, or at followers through a read index. */
public final class ReadersScenarioTest {
    private static final List<RaftConfig> CONFIGS = List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true),
            RaftScenario.CONFIG.withCheckQuorum(true), RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true));

    public static List<TestCase> cases() {
        var suite = new ReadersScenarioTest();
        return List.of(
                new TestCase("ReadersScenarioTest.followerReadsTakeLongerAndSpareTheLeader", suite::followerReadsTakeLongerAndSpareTheLeader),
                new TestCase("ReadersScenarioTest.noReadIsStaleOverSeedsAndConfigurations", suite::noReadIsStaleOverSeedsAndConfigurations),
                new TestCase("ReadersScenarioTest.runsOnOtherClusterSizesAndParsesItsModes", suite::runsOnOtherClusterSizesAndParsesItsModes),
                new TestCase("ReadersScenarioTest.renderingRepeatsAndSummarizes", suite::renderingRepeatsAndSummarizes)
        );
    }

    private static RunMetrics metrics(ReadersScenario.Run run) {
        return RunMetrics.of(new ScenarioRun(run.cluster(), run.events()));
    }

    /** How many answered reads each server sent. */
    private static TreeMap<NodeId, Long> answeredBy(ReadersScenario.Run run) {
        var answers = new TreeMap<NodeId, Long>();
        for (TraceEvent event : run.cluster().network().trace()) {
            if (event instanceof TraceEvent.Sent(_, var message) && message.body() instanceof QueryReply reply
                    && reply.answered()) {
                answers.merge(message.source(), 1L, Long::sum);
            }
        }
        return answers;
    }

    private void followerReadsTakeLongerAndSpareTheLeader() {
        // n1 leads. At the leader every read takes 8 ticks (four latencies) and n1 answers all 36. At followers each
        // reader's home (n2, n3, n4) answers its twelve; a read takes at least 12 ticks (six latencies), and a read
        // that waits for the next read-index request longer, while n1 handles 18 requests instead of 36 queries.
        var leader = ReadersScenario.run(ReadMode.READ_INDEX, RaftScenario.CONFIG, NetworkConditions.FIXED);
        var followers = ReadersScenario.run(ReadMode.FOLLOWER, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(new TreeMap<>(java.util.Map.of(new NodeId(1), 36L)), answeredBy(leader));
        assertEquals(new TreeMap<>(java.util.Map.of(new NodeId(2), 12L, new NodeId(3), 12L, new NodeId(4), 12L)),
                answeredBy(followers));
        var atLeader = metrics(leader);
        var atFollowers = metrics(followers);
        assertEquals(36L, atLeader.get(Metric.CLIENT_READS).orElseThrow());
        assertEquals(36L, atFollowers.get(Metric.CLIENT_READS).orElseThrow());
        assertEquals(36L * 8, atLeader.get(Metric.READ_TICKS).orElseThrow());
        assertEquals(600L, atFollowers.get(Metric.READ_TICKS).orElseThrow());
        // The last operation: at the leader the fourth write (t=72) after the last reads (t=69); at followers
        // each reader's last three reads, answered at t=97.
        assertEquals(72L, atLeader.get(Metric.CLIENT_FINISH).orElseThrow());
        assertEquals(97L, atFollowers.get(Metric.CLIENT_FINISH).orElseThrow());
        assertEquals(0L, ReadersScenario.readIndexRequests(leader.cluster()));
        assertEquals(18L, ReadersScenario.readIndexRequests(followers.cluster()));
        assertEquals(new NodeId(1), ReadersScenario.busiest(followers.cluster()));
        assertTrue(atFollowers.get(Metric.BUSIEST_MESSAGES).orElseThrow() < atLeader.get(Metric.BUSIEST_MESSAGES).orElseThrow());
        for (var run : List.of(leader, followers)) {
            assertEquals(0L, metrics(run).get(Metric.STALE_READS).orElseThrow());
            assertEquals(List.of(), run.cluster().violations());
        }
    }

    private void noReadIsStaleOverSeedsAndConfigurations() {
        // Development seeds under jitter and loss: the monitor finds nothing in either mode, and no read is stale.
        for (RaftConfig config : CONFIGS) {
            for (long seed = 1; seed <= 5; seed++) {
                for (ReadMode mode : ReadersScenario.MODES) {
                    var run = ReadersScenario.run(mode, config, new NetworkConditions(seed, 1, 50));
                    assertEquals(List.of(), run.cluster().violations());
                    assertEquals(0L, metrics(run).get(Metric.STALE_READS).orElseThrow());
                }
            }
        }
    }

    private void runsOnOtherClusterSizesAndParsesItsModes() {
        // On three servers the third reader's home wraps around to n1.
        var three = ReadersScenario.run(ReadMode.FOLLOWER, 3, RaftScenario.LATENCY, RaftScenario.CONFIG,
                NetworkConditions.FIXED);
        assertEquals(List.of(new NodeId(5), new NodeId(6), new NodeId(7)), three.readers());
        assertEquals(new NodeId(4), three.writer());
        assertEquals(new NodeId(1), three.cluster().clients().get(new NodeId(7)).policy().home());
        assertEquals(36L, metrics(three).get(Metric.CLIENT_READS).orElseThrow());
        var seven = ReadersScenario.run(ReadMode.READ_INDEX, 7, RaftScenario.LATENCY, RaftScenario.CONFIG,
                NetworkConditions.FIXED);
        assertEquals(null, seven.cluster().clients().get(new NodeId(9)).policy().home());
        assertThrows(IllegalArgumentException.class, () -> ReadersScenario.run(ReadMode.FOLLOWER, 2, RaftScenario.LATENCY,
                RaftScenario.CONFIG, NetworkConditions.FIXED));
        assertThrows(IllegalArgumentException.class, () -> ReadersScenario.run(ReadMode.LOCAL, RaftScenario.CONFIG,
                NetworkConditions.FIXED));
        // Before any message every server ties at 0, and the lowest-numbered is the busiest.
        assertEquals(new NodeId(1), ReadersScenario.busiest(new chronos.consensus.RaftCluster(
                chronos.network.Topology.fullMesh(5, 2), RaftScenario.CONFIG, NetworkConditions.FIXED)));
        assertEquals(ReadMode.FOLLOWER, ReadersScenario.mode("follower"));
        assertThrows(IllegalArgumentException.class, () -> ReadersScenario.mode("local"));
        assertThrows(IllegalArgumentException.class, () -> StaleReadScenario.mode("follower"));
    }

    private void renderingRepeatsAndSummarizes() {
        var first = ReadersScenario.render(ReadMode.FOLLOWER, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(first, ReadersScenario.render(ReadMode.FOLLOWER, RaftScenario.CONFIG, NetworkConditions.FIXED));
        assertEquals("# readers mode=follower writer=n6 readers=[n7, n8, n9] writes=4/4 reads=36/36 stale=0 read-ticks=600"
                + " read-index-requests=18 busiest=n1:580 leaders=term1:n1 converged=yes invariants=ok", first.getLast());
    }
}
