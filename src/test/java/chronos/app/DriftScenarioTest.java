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
import java.util.ArrayList;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** v1.13 drift demo (ADR-0024): lease reads from a leader cut off with the reader, its clock slowed at the cut. */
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
                new TestCase("DriftScenarioTest.renderingRepeatsAndSummarizes", suite::renderingRepeatsAndSummarizes)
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
        // clock changes then, and the cut heals at t=200, whatever the clients have done.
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
                            // The cut takes the server leading at t=79.
                            assertEquals(leaderBefore(run, DriftScenario.CUT_AT.ticks()), run.cutOff());
                            targets.add(run.cutOff());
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
                            if (rate != 1000) {
                                expected.add("t=80 clock " + run.cutOff() + " " + rate);
                            }
                            expected.add("t=200 heal");
                            assertEquals(expected, faults);
                            assertEquals(expectedInputs, inputs);
                            // Inside the bound, and with ReadIndex at any rate, no read is stale.
                            if (mode == ReadMode.READ_INDEX || rate >= 950) {
                                assertEquals(List.of(), run.cluster().violations());
                            }
                        }
                    }
                }
            }
        }
        // Not always n1: the seed sets the election timeouts.
        assertTrue(targets.size() > 1);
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
}
