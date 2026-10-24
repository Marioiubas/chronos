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

/**
 * v1.11 readers demo (ADR-0022): readers at the leader, or at followers through a read index; since v1.16 with
 * a leader that batches reads (ADR-0027).
 */
public final class ReadersScenarioTest {
    private static final List<RaftConfig> CONFIGS = List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true),
            RaftScenario.CONFIG.withCheckQuorum(true), RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true));

    public static List<TestCase> cases() {
        var suite = new ReadersScenarioTest();
        return List.of(
                new TestCase("ReadersScenarioTest.followerReadsTakeLongerAndSpareTheLeader", suite::followerReadsTakeLongerAndSpareTheLeader),
                new TestCase("ReadersScenarioTest.noReadIsStaleOverSeedsAndConfigurations", suite::noReadIsStaleOverSeedsAndConfigurations),
                new TestCase("ReadersScenarioTest.runsOnOtherClusterSizesAndParsesItsModes", suite::runsOnOtherClusterSizesAndParsesItsModes),
                new TestCase("ReadersScenarioTest.renderingRepeatsAndSummarizes", suite::renderingRepeatsAndSummarizes),
                new TestCase("ReadersScenarioTest.aBatchingLeaderRunsOneRoundForManyReads", suite::aBatchingLeaderRunsOneRoundForManyReads),
                new TestCase("ReadersScenarioTest.batchingFollowsItsMechanismOnDevelopmentSeeds", suite::batchingFollowsItsMechanismOnDevelopmentSeeds),
                new TestCase("ReadersScenarioTest.batchedReadsAreNeverStaleInTheDemos", suite::batchedReadsAreNeverStaleInTheDemos)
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

    private static long value(ReadersScenario.Run run, Metric metric) {
        return metrics(run).get(metric).orElseThrow();
    }

    /** The AppendEntries a server sent. */
    private static long appendEntriesFrom(ReadersScenario.Run run, NodeId server) {
        return run.cluster().network().trace().stream().filter(event -> event instanceof TraceEvent.Sent(_, var message)
                && message.source().equals(server) && message.body() instanceof chronos.consensus.RaftMessage.AppendEntries)
                .count();
    }

    /** The tick at which a server first sent each probe round, in round order. */
    private static List<Long> roundStarts(ReadersScenario.Run run, NodeId server) {
        var starts = new TreeMap<Long, Long>();
        for (TraceEvent event : run.cluster().network().trace()) {
            if (event instanceof TraceEvent.Sent(var time, var message) && message.source().equals(server)
                    && message.body() instanceof chronos.consensus.RaftMessage.AppendEntries append && append.probe() > 0) {
                starts.putIfAbsent(append.probe(), time.ticks());
            }
        }
        return List.copyOf(starts.values());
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

    /**
     * ADR-0027's golden masters at seed 0, where n1 leads from t=27, checked by hand (EXP-0031 derives them).
     * Every message takes 2 ticks; a round started at s is confirmed at s+4, when the second follower's echo
     * arrives, and an answer sent at u reaches its reader at u+2.
     *
     * <p>{@code readers read-index batchreads=on}: the first window, twelve queries (n7's four, then n8's, then
     * n9's), reaches n1 at a=47. n7's first starts round 1; the other eleven wait. At 51 round 1 is confirmed,
     * n7's first is answered, and round 2 starts for the eleven. At 55 n7's fifth arrives and waits, round 2 is
     * confirmed (eleven answers), and round 3 starts for n7's fifth; at 59 the eleven of the second window
     * arrive, round 3 is confirmed, and round 4 starts for them; likewise rounds 5 (63) and 6 (67). The last
     * eleven are answered at 71 and reach the readers at 73. Rounds: 6, against 36. Read ticks: without
     * batching every read takes 8 ticks (288); the first window's eleven waiting reads take 4 more:
     * 288 + 44 = 332. Messages: per window, 12 rounds of 4 AppendEntries, their 48 echoes, 48 resends of the
     * write each echo finds unacknowledged, and their 48 replies, against 1 round, its 4 echoes and 4 resends,
     * the next round for the eleven (4), and their 4 + 4 replies: 168 fewer per window, so n1 handles
     * 976 - 504 = 472 messages and sends 444 - 252 = 192 AppendEntries.
     *
     * <p>{@code readers follower batchreads=on}: the homes' first requests reach n1 at 49 in the order n2, n3,
     * n4. n2's starts round 1; n3's and n4's wait and get round 2 at 53, 4 ticks late. From then on n2's request
     * arrives in the tick the pair's round is confirmed and the pair's in the tick n2's is, so n2's six requests
     * start rounds 1, 3, ..., 11 alone and the pair's six rounds 2, 4, ..., 12 together, one every 4 ticks from
     * 49 to 93. The late grant delays n8's and n9's first four reads by 4 ticks each: 600 + 32 = 632 read ticks;
     * the last answers reach the readers at 101 (97 without). n1 sends 216 AppendEntries (264 without); the
     * busiest count, 484, was counted in the trace, not derived.
     */
    private void aBatchingLeaderRunsOneRoundForManyReads() {
        assertEquals("readers-read-index-prevote-batchreads",
                RaftReport.name("readers-read-index", RaftScenario.CONFIG.withPreVote(true).withBatchReads(true)));
        assertEquals("readers-follower-prevote-leasevote-lease1100-batchreads", RaftReport.name("readers-follower",
                RaftScenario.CONFIG.withPreVote(true).withVoteLease(true).withLeaseBound(1100).withBatchReads(true)));
        RaftConfig batching = RaftScenario.CONFIG.withBatchReads(true);
        NodeId n1 = new NodeId(1);

        var atLeader = ReadersScenario.run(ReadMode.READ_INDEX, batching, NetworkConditions.FIXED);
        var plainAtLeader = ReadersScenario.run(ReadMode.READ_INDEX, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(List.of(47L, 51L, 55L, 59L, 63L, 67L), roundStarts(atLeader, n1));
        assertEquals(6L, value(atLeader, Metric.PROBE_ROUNDS));
        assertEquals(36L, value(plainAtLeader, Metric.PROBE_ROUNDS));
        assertEquals(332L, value(atLeader, Metric.READ_TICKS));
        assertEquals(288L + 44, value(atLeader, Metric.READ_TICKS));
        assertEquals(73L, value(atLeader, Metric.CLIENT_FINISH));
        assertEquals(192L, appendEntriesFrom(atLeader, n1));
        assertEquals(444L, appendEntriesFrom(plainAtLeader, n1));
        assertEquals(472L, value(atLeader, Metric.BUSIEST_MESSAGES));
        assertEquals(value(plainAtLeader, Metric.BUSIEST_MESSAGES) - 504, value(atLeader, Metric.BUSIEST_MESSAGES));
        assertEquals(new TreeMap<>(java.util.Map.of(n1, 36L)), answeredBy(atLeader));
        assertEquals("# readers mode=read-index writer=n6 readers=[n7, n8, n9] writes=4/4 reads=36/36 stale=0 read-ticks=332"
                + " read-index-requests=0 busiest=n1:472 leaders=term1:n1 converged=yes invariants=ok",
                ReadersScenario.render(ReadMode.READ_INDEX, batching, NetworkConditions.FIXED).getLast());

        var atFollowers = ReadersScenario.run(ReadMode.FOLLOWER, batching, NetworkConditions.FIXED);
        var plainAtFollowers = ReadersScenario.run(ReadMode.FOLLOWER, RaftScenario.CONFIG, NetworkConditions.FIXED);
        var starts = new java.util.ArrayList<Long>();
        for (long tick = 49; tick <= 93; tick += 4) {
            starts.add(tick);
        }
        assertEquals(starts, roundStarts(atFollowers, n1));
        assertEquals(12L, value(atFollowers, Metric.PROBE_ROUNDS));
        assertEquals(18L, value(plainAtFollowers, Metric.PROBE_ROUNDS));
        assertEquals(632L, value(atFollowers, Metric.READ_TICKS));
        assertEquals(101L, value(atFollowers, Metric.CLIENT_FINISH));
        assertEquals(216L, appendEntriesFrom(atFollowers, n1));
        assertEquals(264L, appendEntriesFrom(plainAtFollowers, n1));
        assertEquals(484L, value(atFollowers, Metric.BUSIEST_MESSAGES));
        assertEquals(18L, ReadersScenario.readIndexRequests(atFollowers.cluster()));
        assertEquals("# readers mode=follower writer=n6 readers=[n7, n8, n9] writes=4/4 reads=36/36 stale=0 read-ticks=632"
                + " read-index-requests=18 busiest=n1:484 leaders=term1:n1 converged=yes invariants=ok",
                ReadersScenario.render(ReadMode.FOLLOWER, batching, NetworkConditions.FIXED).getLast());
        for (var run : List.of(atLeader, atFollowers)) {
            assertEquals(0L, value(run, Metric.STALE_READS));
            assertEquals(List.of(), run.cluster().violations());
        }
    }

    /**
     * EXP-0031's mechanism at jitter 0 on development seeds 1 to 5, each of which elects its first leader before
     * t=40 and keeps it: in read-index mode 36 rounds become 6, read ticks grow by 44, and the busiest server
     * handles 504 messages fewer; in follower mode 12 rounds, against 18 where no home leads (600 read ticks
     * become 632) and 24 where one does (496 become 540), and a lighter busiest server.
     */
    private void batchingFollowsItsMechanismOnDevelopmentSeeds() {
        for (long seed = 1; seed <= 5; seed++) {
            var conditions = new NetworkConditions(seed, 0, 0);
            var plain = ReadersScenario.run(ReadMode.READ_INDEX, RaftScenario.CONFIG, conditions);
            var batched = ReadersScenario.run(ReadMode.READ_INDEX, RaftScenario.CONFIG.withBatchReads(true), conditions);
            var plainFollowers = ReadersScenario.run(ReadMode.FOLLOWER, RaftScenario.CONFIG, conditions);
            var batchedFollowers = ReadersScenario.run(ReadMode.FOLLOWER, RaftScenario.CONFIG.withBatchReads(true),
                    conditions);
            for (var run : List.of(plain, batched, plainFollowers, batchedFollowers)) {
                assertTrue(value(run, Metric.FIRST_LEADER_TICK) < 40);
                assertEquals(1L, value(run, Metric.LEADER_TERMS));
            }
            assertEquals(36L, value(plain, Metric.PROBE_ROUNDS));
            assertEquals(6L, value(batched, Metric.PROBE_ROUNDS));
            assertEquals(value(plain, Metric.READ_TICKS) + 44, value(batched, Metric.READ_TICKS));
            assertEquals(value(plain, Metric.BUSIEST_MESSAGES) - 504, value(batched, Metric.BUSIEST_MESSAGES));
            long plainTicks = value(plainFollowers, Metric.READ_TICKS);
            assertTrue(plainTicks == 600 || plainTicks == 496);
            assertEquals(plainTicks == 600 ? 18L : 24L, value(plainFollowers, Metric.PROBE_ROUNDS));
            assertEquals(12L, value(batchedFollowers, Metric.PROBE_ROUNDS));
            assertEquals(plainTicks == 600 ? 632L : 540L, value(batchedFollowers, Metric.READ_TICKS));
            assertTrue(value(batchedFollowers, Metric.BUSIEST_MESSAGES) < value(plainFollowers, Metric.BUSIEST_MESSAGES));
        }
    }

    /**
     * With batching: the stale-read demo's read-index reader (which no experiment of ADR-0027 can make stale, see
     * ReadBatchTest for the unsafe join), the drift demo's lease reads at the rates closest to an exact clock, and
     * every batching readers demo of the catalog over seeds and conditions: no violation and no stale read, and
     * without loss every read answered.
     */
    private void batchedReadsAreNeverStaleInTheDemos() {
        for (RaftConfig config : CONFIGS) {
            for (long seed = 1; seed <= 5; seed++) {
                for (int loss : List.of(100, 200)) {
                    var run = StaleReadScenario.run(ReadMode.READ_INDEX, 5, 2, config.withBatchReads(true),
                            new NetworkConditions(seed, 2, loss));
                    assertEquals(List.of(), run.cluster().violations());
                    assertEquals(0L, RunMetrics.of(new ScenarioRun(run.cluster(), run.events())).get(Metric.STALE_READS)
                            .orElseThrow());
                }
            }
        }
        for (RaftConfig config : List.of(DriftScenario.leasing(RaftScenario.CONFIG),
                DriftScenario.leasing(RaftScenario.CONFIG.withPreVote(true)))) {
            for (int rate : List.of(1000, 950)) {
                for (long seed = 1; seed <= 5; seed++) {
                    for (var conditions : List.of(new NetworkConditions(seed, 1, 0), new NetworkConditions(seed, 1, 100))) {
                        var run = DriftScenario.run(ReadMode.LEASE, rate, config.withBatchReads(true), conditions);
                        assertEquals(List.of(), run.cluster().violations());
                        assertEquals(0L, RunMetrics.of(new ScenarioRun(run.cluster(), run.events())).get(Metric.STALE_READS)
                                .orElseThrow());
                    }
                }
            }
        }
        var batching = ScenarioCatalog.demos().stream().filter(demo -> demo.name().startsWith("readers-")
                && demo.name().endsWith("-batchreads")).toList();
        assertEquals(16, batching.size());
        // From the v1.16 probe: a catalog name ending in -batchreads runs the demo with batching, keeping the
        // configuration its other suffixes name.
        var lossy = new NetworkConditions(3, 1, 100);
        assertEquals(ReadersScenario.run(ReadMode.READ_INDEX, RaftScenario.CONFIG.withBatchReads(true), lossy).cluster()
                .network().trace(), batching.stream().filter(demo -> demo.name().equals("readers-read-index-batchreads"))
                .findFirst().orElseThrow().run(lossy, ScenarioCatalog.DEMO_SHAPE).cluster().network().trace());
        assertEquals(ReadersScenario.run(ReadMode.FOLLOWER, RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true)
                .withVoteLease(true).withBatchReads(true), lossy).cluster().network().trace(), batching.stream()
                .filter(demo -> demo.name().equals("readers-follower-prevote-checkquorum-leasevote-batchreads")).findFirst()
                .orElseThrow().run(lossy, ScenarioCatalog.DEMO_SHAPE).cluster().network().trace());
        for (var demo : batching) {
            for (long seed = 1; seed <= 5; seed++) {
                for (var conditions : List.of(new NetworkConditions(seed, 0, 0), new NetworkConditions(seed, 1, 0),
                        new NetworkConditions(seed, 1, 100))) {
                    var run = demo.run(conditions, ScenarioCatalog.DEMO_SHAPE);
                    var metrics = RunMetrics.of(run);
                    assertEquals(0L, metrics.get(Metric.VIOLATIONS).orElseThrow());
                    assertEquals(0L, metrics.get(Metric.STALE_READS).orElseThrow());
                    if (conditions.lossPerMille() == 0) {
                        assertEquals(36L, metrics.get(Metric.CLIENT_READS).orElseThrow());
                    }
                }
            }
        }
    }
}
