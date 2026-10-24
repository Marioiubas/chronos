package chronos.app;

import chronos.consensus.QueryAnswered;
import chronos.consensus.RaftConfig;
import chronos.consensus.RaftState;
import chronos.consensus.ReadMode;
import chronos.consensus.Role;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.NetworkConditions;
import chronos.network.Observation;
import chronos.network.TraceEvent;
import chronos.network.TraceFormat;
import java.util.ArrayList;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/**
 * v1.13 drift demo (ADR-0024): lease reads from a leader cut off with the reader, its clock slowed at the cut; since
 * v1.18 (ADR-0029) the followers' clocks sped up instead, the fault scaling drawn rates, and lease overlaps.
 */
public final class DriftScenarioTest {
    private static final NodeId N7 = new NodeId(7);
    private static final RaftConfig LEASING = DriftScenario.leasing(RaftScenario.CONFIG);

    public static List<TestCase> cases() {
        var suite = new DriftScenarioTest();
        return List.of(
                new TestCase("DriftScenarioTest.anExactClockEndsTheLeaseBeforeTheNewLeaderWrites", suite::anExactClockEndsTheLeaseBeforeTheNewLeaderWrites),
                new TestCase("DriftScenarioTest.aSlowClockServesStaleReadsUntilTheHeal", suite::aSlowClockServesStaleReadsUntilTheHeal),
                new TestCase("DriftScenarioTest.theRateDecidesHowLongTheLeaseOutlivesTheCut", suite::theRateDecidesHowLongTheLeaseOutlivesTheCut),
                new TestCase("DriftScenarioTest.faultsAndInputsComeAtFixedTicksInEveryRun", suite::faultsAndInputsComeAtFixedTicksInEveryRun),
                new TestCase("DriftScenarioTest.runsOnOtherClusterSizesAndTakesTwoModes", suite::runsOnOtherClusterSizesAndTakesTwoModes),
                new TestCase("DriftScenarioTest.renderingRepeatsAndSummarizes", suite::renderingRepeatsAndSummarizes),
                new TestCase("DriftScenarioTest.fastFollowersMakeNoReadStaleHereAndTheirLeaderHoldsLittleLease", suite::fastFollowersMakeNoReadStaleHereAndTheirLeaderHoldsLittleLease),
                new TestCase("DriftScenarioTest.theFaultScalesTheClocksItFindsUnderDrift", suite::theFaultScalesTheClocksItFindsUnderDrift),
                new TestCase("DriftScenarioTest.overlapsCountLeaseAnswersAfterANewerLeader", suite::overlapsCountLeaseAnswersAfterANewerLeader),
                new TestCase("DriftScenarioTest.insideTheBoundSeededDriftNeverOverlaps", suite::insideTheBoundSeededDriftNeverOverlaps)
        );
    }

    private static DriftScenario.Run run(ReadMode mode, int rate) {
        return DriftScenario.run(mode, rate, RaftScenario.CONFIG, NetworkConditions.FIXED);
    }

    private static long value(DriftScenario.Run run, Metric metric) {
        return RunMetrics.of(new ScenarioRun(run.cluster(), run.events())).get(metric).orElseThrow();
    }

    /** The server whose latest observed state before {@code tick} says it leads, in the highest term; null if none. */
    private static NodeId leaderBefore(DriftScenario.Run run, long tick) {
        var latest = new java.util.TreeMap<NodeId, RaftState>();
        for (TraceEvent event : run.cluster().network().trace()) {
            if (event.time().ticks() < tick && event instanceof TraceEvent.Observed(SimTime time, NodeId node,
                    RaftState state)) {
                latest.put(node, state);
            }
        }
        NodeId leader = null;
        long term = -1;
        for (var entry : latest.entrySet()) {
            if (entry.getValue().role() == Role.LEADER && entry.getValue().term() > term) {
                leader = entry.getKey();
                term = entry.getValue().term();
            }
        }
        return leader;
    }

    /** The reader's answers, as {@code t=T x=VALUE asked=INVOKED lease}. */
    private static List<String> answers(DriftScenario.Run run) {
        var lines = new ArrayList<String>();
        for (TraceEvent event : run.cluster().network().trace()) {
            if (event instanceof TraceEvent.Observed(SimTime time, NodeId node, Observation observation)
                    && node.equals(N7) && observation instanceof QueryAnswered answered) {
                lines.add("t=" + time.ticks() + " x=" + answered.value() + " asked=" + answered.invokedAt()
                        + (answered.lease() ? " lease" : ""));
            }
        }
        return lines;
    }

    private void anExactClockEndsTheLeaseBeforeTheNewLeaderWrites() {
        // Without jitter n1 leads; its last round echoed before the cut started at t=75, so its lease ends at
        // 75 + 18 = 93. The reads at 55 and 85 are answered under it. The read at 95 finds it over and waits
        // for a round no majority can echo; n3 leads term 2 and acknowledges x=2 at t=122, out of n1's sight.
        // After the heal the waiting reads go to n3, which answers them under its own lease, with x=3.
        var run = run(ReadMode.LEASE, 1000);
        assertEquals(new NodeId(1), run.cutOff());
        assertEquals(List.of("t=59 x=1 asked=55 lease", "t=89 x=1 asked=85 lease"), answers(run).subList(0, 2));
        assertEquals("t=213 x=3 asked=95 lease", answers(run).get(2));
        assertEquals(15, answers(run).size());
        assertEquals(0L, value(run, Metric.STALE_READS));
        assertEquals(15L, value(run, Metric.LEASE_READS));
        assertEquals(0L, value(run, Metric.LEASE_FALLBACKS));
        assertEquals(List.of(), run.cluster().violations());
        assertEquals(1000, run.cluster().network().clockRate(new NodeId(1)));
    }

    private void aSlowClockServesStaleReadsUntilTheHeal() {
        // At a tenth of its speed from t=80, n1's clock reads 93, the end of its lease, only at t=210: it answers
        // every read handed to the reader before the heal at once, with x=1. The eight from t=125 began after x=2
        // was acknowledged (t=122): stale, and each a violation.
        var run = run(ReadMode.LEASE, 100);
        var answered = answers(run);
        // Fifteen reads: at t=55, twelve from t=85 to t=195, and two after the heal.
        assertEquals(15, answered.size());
        assertEquals("t=199 x=1 asked=195 lease", answered.get(12));
        assertEquals(List.of("t=223 x=3 asked=215 lease", "t=239 x=3 asked=235 lease"), answered.subList(13, 15));
        assertEquals(8L, value(run, Metric.STALE_READS));
        assertEquals(8, run.cluster().violations().size());
        assertEquals("t=129 n7: linearizable read of x at index 2 missed a write acknowledged at index 4 before it began",
                run.cluster().violations().getFirst());
        assertEquals(100, run.cluster().network().clockRate(new NodeId(1)));
        // After the heal n1 follows n3: its lease is gone, though its slow clock has not yet reached 93.
        assertEquals(0L, run.cluster().node(new NodeId(1)).leaseEnd());
        // ReadIndex reads are never stale, whatever the clock: they wait for a round the cut leader cannot get.
        var safe = run(ReadMode.READ_INDEX, 100);
        assertEquals(0L, value(safe, Metric.STALE_READS));
        assertEquals(0L, value(safe, Metric.LEASE_READS));
        assertEquals(List.of(), safe.cluster().violations());
    }

    private void theRateDecidesHowLongTheLeaseOutlivesTheCut() {
        // The lease ends at n1's reading 93: at t=80 + 13000 / rate. Inside the bound (950) at t=94, at half speed
        // at t=106, both before x=2 is acknowledged; at a quarter at t=132, after the read handed at t=125.
        for (int rate : List.of(950, 500)) {
            var run = run(ReadMode.LEASE, rate);
            assertEquals(0L, value(run, Metric.STALE_READS));
            assertEquals(List.of(), run.cluster().violations());
        }
        var quarter = run(ReadMode.LEASE, 250);
        assertEquals(1L, value(quarter, Metric.STALE_READS));
        assertTrue(answers(quarter).contains("t=129 x=1 asked=125 lease"));
    }

    private void faultsAndInputsComeAtFixedTicksInEveryRun() {
        // Development seeds (ADR-0024, item 11): the leader at t=79 and the reader are cut off at t=80, the leader's
        // clock changes then (since ADR-0029, or every other server's clock, in ascending order), and the cut heals at
        // t=200, whatever the clients have done.
        var expectedInputs = new ArrayList<String>();
        for (long tick : DriftScenario.WRITES_AT) {
            expectedInputs.add("t=" + tick + " n6");
        }
        for (long tick : DriftScenario.READS_AT) {
            expectedInputs.add("t=" + tick + " n7");
        }
        expectedInputs.sort(java.util.Comparator.comparingLong(line -> Long.parseLong(line.substring(2, line.indexOf(' ')))));
        var targets = new java.util.TreeSet<NodeId>();
        for (RaftConfig config : List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true),
                RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true))) {
            for (long seed = 1; seed <= 2; seed++) {
                for (var conditions : List.of(new NetworkConditions(seed, 1, 0), new NetworkConditions(seed, 1, 100))) {
                    for (ReadMode mode : DriftScenario.MODES) {
                        for (int rate : DriftScenario.RATES) {
                            var run = DriftScenario.run(mode, rate, config, conditions);
                            targets.add(run.cutOff());
                            assertFixedTicks(run, DriftScenario.Clock.LEADER, rate, expectedInputs);
                            // Inside the bound, and with ReadIndex at any rate, no read is stale.
                            if (mode == ReadMode.READ_INDEX || rate >= 950) {
                                assertEquals(List.of(), run.cluster().violations());
                            }
                        }
                        for (int rate : DriftScenario.FOLLOWER_RATES) {
                            var run = DriftScenario.run(mode, DriftScenario.Clock.FOLLOWERS, rate, RaftScenario.NODES,
                                    RaftScenario.LATENCY, config, conditions);
                            assertFixedTicks(run, DriftScenario.Clock.FOLLOWERS, rate, expectedInputs);
                            // Fast followers make no read stale here at any rate (ADR-0029): the exact cut-off leader's
                            // lease ends by t=94, and x=2, handed at t=90, cannot be acknowledged before t=98.
                            assertEquals(0L, value(run, Metric.STALE_READS));
                            assertEquals(List.of(), run.cluster().violations());
                        }
                    }
                }
            }
        }
        // Not always n1: the seed sets the election timeouts.
        assertTrue(targets.size() > 1);
    }

    /**
     * The run's faults are the cut of the leader at t=79 with the reader, the clock changes {@code clock} names at
     * t=80 (none for the leader at 1000), and the heal at t=200; its inputs are the demo's, at their ticks.
     */
    private static void assertFixedTicks(DriftScenario.Run run, DriftScenario.Clock clock, int rate,
            List<String> expectedInputs) {
        // The cut takes the server leading at t=79.
        assertEquals(leaderBefore(run, DriftScenario.CUT_AT.ticks()), run.cutOff());
        var faults = new ArrayList<String>();
        var inputs = new ArrayList<String>();
        for (TraceEvent event : run.cluster().network().trace()) {
            switch (event) {
                case TraceEvent.Partitioned(SimTime time, List<NodeId> side, List<NodeId> rest) ->
                        faults.add("t=" + time.ticks() + " cut " + side);
                case TraceEvent.Healed(SimTime time) -> faults.add("t=" + time.ticks() + " heal");
                case TraceEvent.ClockChanged(SimTime time, NodeId node, int changed) ->
                        faults.add("t=" + time.ticks() + " clock " + node + " " + changed);
                case TraceEvent.Input(SimTime time, NodeId node, var input, boolean delivered) ->
                        inputs.add("t=" + time.ticks() + " " + node);
                default -> { }
            }
        }
        var expected = new ArrayList<String>(List.of("t=80 cut [" + run.cutOff() + ", n7]"));
        if (clock == DriftScenario.Clock.LEADER && rate != 1000) {
            expected.add("t=80 clock " + run.cutOff() + " " + rate);
        }
        if (clock == DriftScenario.Clock.FOLLOWERS) {
            for (NodeId server : run.cluster().members()) {
                if (!server.equals(run.cutOff())) {
                    expected.add("t=80 clock " + server + " " + rate);
                }
            }
        }
        expected.add("t=200 heal");
        assertEquals(expected, faults);
        assertEquals(expectedInputs, inputs);
    }

    private void runsOnOtherClusterSizesAndTakesTwoModes() {
        for (int nodes : List.of(3, 7)) {
            var run = DriftScenario.run(ReadMode.LEASE, 100, nodes, RaftScenario.LATENCY, RaftScenario.CONFIG,
                    NetworkConditions.FIXED);
            assertEquals(nodes, run.cluster().members().size());
            assertEquals(new NodeId(nodes + 1), run.writer());
            assertEquals(new NodeId(nodes + 2), run.reader());
            assertTrue(value(run, Metric.STALE_READS) > 0);
        }
        assertThrows(IllegalArgumentException.class, () -> DriftScenario.run(ReadMode.LEASE, 100, 2, RaftScenario.LATENCY,
                RaftScenario.CONFIG, NetworkConditions.FIXED));
        assertThrows(IllegalArgumentException.class, () -> run(ReadMode.LOCAL, 100));
        assertThrows(IllegalArgumentException.class, () -> run(ReadMode.FOLLOWER, 100));
        // A configuration's own vote rule and bound stay; without them the demo adds the vote lease and its bound.
        assertEquals(RaftScenario.CONFIG.withVoteLease(true).withLeaseBound(1100), LEASING);
        var preVote = RaftScenario.CONFIG.withPreVote(true).withLeaseBound(1300);
        assertEquals(preVote, DriftScenario.leasing(preVote));
    }

    private void renderingRepeatsAndSummarizes() {
        var first = DriftScenario.render(ReadMode.LEASE, 100, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(first, DriftScenario.render(ReadMode.LEASE, 100, RaftScenario.CONFIG, NetworkConditions.FIXED));
        assertTrue(first.getFirst().contains("scenario=raft-drift-lease-100-leasevote-lease1100 "));
        assertEquals("# drift reads=lease rate=100 bound=1100 lease=18 cut=n1 reads=15 under-lease=15 fallbacks=0 stale=8"
                + " writes=x=1:completed,x=2:completed,x=3:completed leaders=term1:n1,term2:n3 converged=yes"
                + " invariants=8-violations", first.getLast());
        assertTrue(DriftScenario.render(ReadMode.READ_INDEX, 1000, RaftScenario.CONFIG, NetworkConditions.FIXED).getLast()
                .contains(" stale=0 "));
    }

    /** The run's fault lines, as the trace prints them. */
    private static List<String> faults(DriftScenario.Run run) {
        var lines = new ArrayList<String>();
        for (TraceEvent event : run.cluster().network().trace()) {
            if (event instanceof TraceEvent.FaultEvent) {
                lines.add(TraceFormat.line(event));
            }
        }
        return lines;
    }

    private void fastFollowersMakeNoReadStaleHereAndTheirLeaderHoldsLittleLease() {
        // ADR-0029, seed 0: at t=80 n1 is cut off with the reader and n2..n5 run at 4000. Their timers were last reset
        // by n1's round at t=75, which reached them at t=77 (reading 77); from t=80 their readings run 80 + 4 (t - 80):
        // 104 at t=86, 112 at t=88. n3, n4, and n5 (due at readings 101 to 104) fire at t=86 and split term 2; n2 (due
        // at 109 to 112) fires at t=88. n5 fires again at t=92 and leads term 3 at t=96. n1's lease, from its round at
        // t=75, ended at t=75 + 18 = 93, before any newer leader: the reads handed at t=55 and t=85 are answered under
        // it, and no later one; the read handed at t=95 waits at n1 until the heal and is answered at t=214. After the
        // heal n5's lease, 18 of its ticks (4.5 true ticks), barely outlasts a round trip: every later read at n5 takes
        // a ReadIndex round.
        var run = DriftScenario.run(ReadMode.LEASE, DriftScenario.Clock.FOLLOWERS, 4000, RaftScenario.NODES,
                RaftScenario.LATENCY, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(new NodeId(1), run.cutOff());
        assertEquals(List.of("t=80 PARTITION n1,n7 | n2,n3,n4,n5,n6", "t=80 CLOCK n2 rate=4000", "t=80 CLOCK n3 rate=4000",
                "t=80 CLOCK n4 rate=4000", "t=80 CLOCK n5 rate=4000", "t=200 HEAL"), faults(run));
        assertEquals(java.util.Map.of(1L, new NodeId(1), 3L, new NodeId(5)),
                chronos.consensus.RaftInvariants.leaders(run.cluster().network().trace()));
        assertEquals(new NodeId(1), leaderBefore(run, 96));
        assertEquals(new NodeId(5), leaderBefore(run, 97));
        assertEquals(List.of("t=59 x=1 asked=55 lease", "t=89 x=1 asked=85 lease", "t=214 x=3 asked=95"),
                answers(run).subList(0, 3));
        assertEquals(13L, value(run, Metric.CLIENT_READS));
        assertEquals(2L, value(run, Metric.LEASE_READS));
        assertEquals(11L, value(run, Metric.LEASE_FALLBACKS));
        assertEquals(0L, value(run, Metric.STALE_READS));
        assertEquals(0L, value(run, Metric.LEASE_OVERLAPS));
        assertEquals(4000L, value(run, Metric.CLOCK_SPREAD));
        assertEquals(List.of(), run.cluster().violations());
        var rendered = DriftScenario.render(ReadMode.LEASE, DriftScenario.Clock.FOLLOWERS, 4000, RaftScenario.CONFIG,
                NetworkConditions.FIXED);
        assertTrue(rendered.getFirst().contains("scenario=raft-drift-lease-followers-4000-leasevote-lease1100 "));
        assertTrue(rendered.getLast().startsWith("# drift reads=lease clock=followers rate=4000 bound=1100 "));
        // The leader's clock, the default, renders as before ADR-0029.
        assertEquals(DriftScenario.render(ReadMode.LEASE, 100, RaftScenario.CONFIG, NetworkConditions.FIXED),
                DriftScenario.render(ReadMode.LEASE, DriftScenario.Clock.LEADER, 100, RaftScenario.CONFIG,
                        NetworkConditions.FIXED));
    }

    private void theFaultScalesTheClocksItFindsUnderDrift() {
        // ADR-0029, seed 0, drift 300: the servers draw 758, 713, 922, 1194, and 1120; n4, the fastest, leads from t=25
        // and is cut off. At a quarter of its speed its clock runs at floor(1194 * 250 / 1000) = floor(298.5) = 298; at
        // 1000 it keeps 1194 and no clock changes at the cut. Followers at twice their speed: 1516, 1426, 1844, 2240.
        var drift = new NetworkConditions(0, 0, 0, 300);
        var quarter = DriftScenario.run(ReadMode.LEASE, DriftScenario.Clock.LEADER, 250, 5, 2, RaftScenario.CONFIG, drift);
        assertEquals(new NodeId(4), quarter.cutOff());
        assertTrue(faults(quarter).contains("t=80 CLOCK n4 rate=298"));
        var same = DriftScenario.run(ReadMode.LEASE, DriftScenario.Clock.LEADER, 1000, 5, 2, RaftScenario.CONFIG, drift);
        assertEquals(List.of("t=0 CLOCK n1 rate=758", "t=0 CLOCK n2 rate=713", "t=0 CLOCK n3 rate=922",
                "t=0 CLOCK n4 rate=1194", "t=0 CLOCK n5 rate=1120", "t=80 PARTITION n4,n7 | n1,n2,n3,n5,n6",
                "t=200 HEAL"), faults(same));
        // ceil(1194000 / 713) = 1675; n4 is the fastest server, so its rank is 1.
        assertEquals(1675L, value(same, Metric.CLOCK_SPREAD));
        assertEquals(1L, value(same, Metric.FIRST_LEADER_RANK));
        var doubled = DriftScenario.run(ReadMode.LEASE, DriftScenario.Clock.FOLLOWERS, 2000, 5, 2, RaftScenario.CONFIG,
                drift);
        assertEquals(List.of("t=80 CLOCK n1 rate=1516", "t=80 CLOCK n2 rate=1426", "t=80 CLOCK n3 rate=1844",
                "t=80 CLOCK n5 rate=2240"), faults(doubled).subList(6, 10));
        // Rate 1 scales every follower's clock below 1 per thousand (758 / 1000 rounds to 0); the floor keeps each at 1.
        var crawling = DriftScenario.run(ReadMode.LEASE, DriftScenario.Clock.FOLLOWERS, 1, 5, 2, RaftScenario.CONFIG,
                drift);
        assertEquals(List.of("t=80 CLOCK n1 rate=1", "t=80 CLOCK n2 rate=1", "t=80 CLOCK n3 rate=1",
                "t=80 CLOCK n5 rate=1"), faults(crawling).subList(6, 10));
        // A rate the drift could push beyond 4000 per thousand fails before anything runs: 4000 * 1047 / 1000 = 4188;
        // 3800 * 1047 / 1000 = 3978 runs.
        assertEquals("A rate of 4000 under drift 47 could run a clock at 4188 per thousand, beyond 1 to 4000",
                assertThrows(IllegalArgumentException.class, () -> DriftScenario.run(ReadMode.LEASE,
                        DriftScenario.Clock.FOLLOWERS, 4000, 5, 2, RaftScenario.CONFIG, new NetworkConditions(0, 0, 0, 47)))
                        .getMessage());
        assertEquals(new NodeId(1), DriftScenario.run(ReadMode.LEASE, DriftScenario.Clock.FOLLOWERS, 3800, 5, 2,
                RaftScenario.CONFIG, new NetworkConditions(0, 0, 0, 47)).cutOff());
        assertThrows(IllegalArgumentException.class, () -> DriftScenario.requireRate(0, 0));
        // The check rounds down as the fault does: 3997 * 1001 / 1000 = 4000.997, and a clock at 1001 scaled by 3997
        // runs at 4000, so the pair is accepted.
        DriftScenario.requireRate(3997, 1);
        DriftScenario.requireRate(4000, 0);
    }

    private void overlapsCountLeaseAnswersAfterANewerLeader() {
        // ADR-0029, seed 0, exact clocks (the committed golden traces' runs): n3 leads term 2 from t=105. n1's lease
        // runs to its reading 75 + 18 = 93, which a clock at RATE from t=80 (reading 80) reaches at
        // t = 80 + 13 * 1000 / RATE.
        // - At 100 (t=210, after the heal) n1 answers under its lease at t=107, 117, ..., 197: ten answers after a newer
        //   leader, of which the eight handed after x=2's acknowledgment (t=122) are stale.
        // - At 250 (t=132): answers at t=107, 117, and 127, of which the one handed at t=125 is stale.
        // - At 500 (t=106): none after t=105. At 1000: none.
        var tenth = run(ReadMode.LEASE, 100);
        assertEquals(10L, value(tenth, Metric.LEASE_OVERLAPS));
        assertEquals(8L, value(tenth, Metric.STALE_READS));
        assertEquals(10000L, value(tenth, Metric.CLOCK_SPREAD));
        var quarter = run(ReadMode.LEASE, 250);
        assertEquals(3L, value(quarter, Metric.LEASE_OVERLAPS));
        assertEquals(1L, value(quarter, Metric.STALE_READS));
        assertEquals(0L, value(run(ReadMode.LEASE, 500), Metric.LEASE_OVERLAPS));
        assertEquals(0L, value(run(ReadMode.LEASE, 1000), Metric.LEASE_OVERLAPS));
        // ReadIndex answers carry no lease: none overlaps, whatever the clock.
        assertEquals(0L, value(run(ReadMode.READ_INDEX, 100), Metric.LEASE_OVERLAPS));
    }

    private void insideTheBoundSeededDriftNeverOverlaps() {
        // ADR-0029 item 9: with every rate drawn from 1000 +- 47, any two clocks are within 1047 / 953 < 1.1 of each
        // other, and every rate is at least 953, so a lease with the bound 1100 keeps its promise.
        for (RaftConfig config : List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true))) {
            for (long seed = 1; seed <= 5; seed++) {
                for (int loss : List.of(0, 100)) {
                    var run = DriftScenario.run(ReadMode.LEASE, 1000, config, new NetworkConditions(seed, 1, loss, 47));
                    assertTrue(value(run, Metric.CLOCK_SPREAD) <= 1100);
                    assertEquals(0L, value(run, Metric.LEASE_OVERLAPS));
                    assertEquals(List.of(), run.cluster().violations());
                }
            }
        }
    }
}
