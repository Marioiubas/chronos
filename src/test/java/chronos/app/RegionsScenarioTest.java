package chronos.app;

import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.consensus.SnapshotInstalled;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.ClusterShape;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.Scenario;
import chronos.experiment.ScenarioRun;
import chronos.network.Mesh;
import chronos.network.Message;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import chronos.visualization.LabScript;
import chronos.visualization.LabSetup;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.Set;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0035 in the demos: the readers demo on servers in regions abbaa (n1, n4, n5 in a; n2, n3 in b), with the writer
 * sitting with n1 and readers n7, n8, n9 with n2, n3, n4, their homes; the command line; lab setups and scripts; and
 * every catalog demo on a placed cluster.
 *
 * <p>The mechanisms at seed 0 without jitter, derived from the rules: n1, n4, and n5 stand at t=23-24 and split the
 * votes of their own region; n2 and n3 vote for n1, over far links, so n1 leads from t = 23 + 2f, before t=40 for
 * every f up to 8, alone in its term. A probe round from n1 is echoed by n4 and n5, 2 ticks away: 4 ticks. A reader
 * 2 ticks from its home pays c = 4 ticks there and back.
 */
public final class RegionsScenarioTest {
    private static final NetworkConditions FIXED = NetworkConditions.FIXED;

    public static List<TestCase> cases() {
        var suite = new RegionsScenarioTest();
        return List.of(
                new TestCase("RegionsScenarioTest.aFarLatencyEqualToTheNearOneChangesNoRun", suite::aFarLatencyEqualToTheNearOneChangesNoRun),
                new TestCase("RegionsScenarioTest.aFarLeaderCostsEachFarReadTwoFarLatencies", suite::aFarLeaderCostsEachFarReadTwoFarLatencies),
                new TestCase("RegionsScenarioTest.aNearFollowerWaitsForTwoRoundTripsToAFarLeader", suite::aNearFollowerWaitsForTwoRoundTripsToAFarLeader),
                new TestCase("RegionsScenarioTest.serializableReadsTakeOnlyTheTripHome", suite::serializableReadsTakeOnlyTheTripHome),
                new TestCase("RegionsScenarioTest.metricsNameTheFirstLeaderAndCountMessagesBetweenRegions", suite::metricsNameTheFirstLeaderAndCountMessagesBetweenRegions),
                new TestCase("RegionsScenarioTest.everyDemoRunsOnAPlacedCluster", suite::everyDemoRunsOnAPlacedCluster),
                new TestCase("RegionsScenarioTest.theCommandLineAndTheLabTakeRegions", suite::theCommandLineAndTheLabTakeRegions),
                new TestCase("RegionsScenarioTest.scriptsKeepTheirOwnRegions", suite::scriptsKeepTheirOwnRegions),
                new TestCase("RegionsScenarioTest.everyLabSetupWitherKeepsItsRegions", suite::everyLabSetupWitherKeepsItsRegions)
        );
    }

    private static Mesh far(long ticks) {
        return Mesh.placed(2, "abbaa", ticks);
    }

    private static ReadersScenario.Run readers(ReadMode mode, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        return ReadersScenario.run(mode, RaftScenario.NODES, mesh, config, conditions);
    }

    private static RunMetrics metrics(ReadersScenario.Run run) {
        return RunMetrics.of(new ScenarioRun(run.cluster(), run.events()));
    }

    private void aFarLatencyEqualToTheNearOneChangesNoRun() {
        // Regions whose far latency equals the near one are the uniform mesh, so every run is the run without regions:
        // every mode, with and without batching, without and with jitter and loss.
        for (ReadMode mode : ReadersScenario.ALL_MODES) {
            for (RaftConfig config : List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withBatchReads(true))) {
                for (NetworkConditions conditions : List.of(FIXED, new NetworkConditions(5, 1, 50))) {
                    assertEquals(ReadersScenario.run(mode, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions)
                            .cluster().network().trace(), readers(mode, far(2), config, conditions).cluster().network()
                            .trace());
                }
            }
        }
    }

    private void aFarLeaderCostsEachFarReadTwoFarLatencies() {
        // At the leader (ReadIndex), a read takes the trip to n1 and back (2d) and n1's probe round (4). Readers n7 and
        // n8 sit in b, f ticks from n1; n9 sits in a, 2 ticks from it. n1 leads, so no first read is refused:
        // 2 x 12 x (2f + 4) + 12 x (4 + 4) = 48f + 192, so 288 (EXP-0026's value), 384, 480, 576 for f = 2, 4, 6, 8.
        for (long f : List.of(2L, 4L, 6L, 8L)) {
            var run = readers(ReadMode.READ_INDEX, far(f), RaftScenario.CONFIG, FIXED);
            assertEquals(1L, metrics(run).get(Metric.FIRST_LEADER).orElseThrow());
            assertEquals(1L, metrics(run).get(Metric.LEADER_TERMS).orElseThrow());
            assertEquals(48 * f + 192, metrics(run).get(Metric.READ_TICKS).orElseThrow());
            assertEquals(36L, metrics(run).get(Metric.CLIENT_READS).orElseThrow());
            assertEquals(0L, metrics(run).get(Metric.STALE_READS).orElseThrow());
        }
        // At seed 1, n4 leads (from before t=40, alone). Each reader's first four reads go to its first guess n1, which
        // refuses them with n4 as hint: 4 x 2f more for n7 and n8, 4 x 4 for n9. So 48f + 192 + 16f + 16 = 64f + 208:
        // 336 (EXP-0026's value when n1 does not lead), 464, 592, and 720.
        for (long f : List.of(2L, 4L, 6L, 8L)) {
            var run = readers(ReadMode.READ_INDEX, far(f), RaftScenario.CONFIG, new NetworkConditions(1, 0, 0));
            assertEquals(4L, metrics(run).get(Metric.FIRST_LEADER).orElseThrow());
            assertEquals(1L, metrics(run).get(Metric.LEADER_TERMS).orElseThrow());
            assertEquals(64 * f + 208, metrics(run).get(Metric.READ_TICKS).orElseThrow());
        }
    }

    private void aNearFollowerWaitsForTwoRoundTripsToAFarLeader() {
        // A follower read: the trip home (c = 4), the follower's request to n1 and back, and n1's round: R = 2f + 4 for
        // n2 and n3, R = 8 for n4. A follower keeps one request outstanding (ADR-0022), so of a reader's first window
        // the first read takes c + R and the three behind it c + 2R; each later read arrives while a request is out and
        // takes 2R. Per reader 4c + 23R: 2 x (16 + 23(2f + 4)) + (16 + 23 x 8) = 92f + 416, so 600 (EXP-0026's
        // value), 784, and 968 for f = 2, 4, 6, slower than at the leader (48f + 192) at every distance. Never faster:
        // the follower's own trip to the leader is at least as long as the reader's would be.
        for (long f : List.of(2L, 4L, 6L)) {
            var run = readers(ReadMode.FOLLOWER, far(f), RaftScenario.CONFIG, FIXED);
            assertEquals(92 * f + 416, metrics(run).get(Metric.READ_TICKS).orElseThrow());
            assertEquals(36L, metrics(run).get(Metric.CLIENT_READS).orElseThrow());
        }
        // At seed 1 n4 leads, so n9's home is the leader, which serves its reads as ReadIndex reads: 12 x (4 + 4) = 96;
        // n7 and n8 keep 4c + 23R each, R = 2f + 4. So 92f + 312: 496 (EXP-0026's value when n2-n4 lead), 680, 864.
        for (long f : List.of(2L, 4L, 6L)) {
            var run = readers(ReadMode.FOLLOWER, far(f), RaftScenario.CONFIG, new NetworkConditions(1, 0, 0));
            assertEquals(92 * f + 312, metrics(run).get(Metric.READ_TICKS).orElseThrow());
        }
        // At f = 8, R = 2 x 8 + 4 = 20 ticks, exactly the minimum election timeout after which a follower gives up a
        // read-index request (ADR-0022). n7's first read reaches n2 at t=47; n2's request leaves then and arms its
        // readindex timer for t=67; n1's grant, scheduled at t=59 when n1's round ended, is also due at t=67, and the
        // timer, scheduled first, fires first: n2 gives the request up and refuses n7's first read with n1 as hint
        // (n7 hears so at t=69, asks n1, and has its answer at t=89, attempts=2). The three reads behind it went into
        // n2's next request, sent at t=67 and given up at t=87; n7's own 40-tick timers, armed at t=45, fire first, at
        // t=85, and n7 sends them again. Neither timeout was sized for a far leader (ADR-0035's limits).
        var run = readers(ReadMode.FOLLOWER, far(8), RaftScenario.CONFIG, FIXED);
        var n2 = new NodeId(2);
        var n7 = new NodeId(7);
        var fired = new ArrayList<String>();
        var givenUp = new ArrayList<Long>();
        String firstReply = null;
        for (TraceEvent event : run.cluster().network().trace()) {
            if (event instanceof TraceEvent.TimerFired(SimTime time, NodeId node, String timer) && node.equals(n7)
                    && timer.startsWith("request")) {
                fired.add("t=" + time.ticks() + " " + timer);
            }
            if (event instanceof TraceEvent.TimerFired(SimTime time, NodeId node, String timer) && node.equals(n2)
                    && timer.equals("readindex")) {
                givenUp.add(time.ticks());
            }
            if (firstReply == null && event instanceof TraceEvent.Delivered(SimTime time, Message message)
                    && message.destination().equals(n7) && message.body() instanceof chronos.consensus.QueryReply) {
                firstReply = "t=" + time.ticks() + " " + message.source() + " " + message.body();
            }
        }
        assertEquals(List.of(67L, 87L), givenUp.subList(0, 2));
        assertEquals("t=69 n2 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=n1]", firstReply);
        assertEquals(List.of("t=85 request-2", "t=85 request-3", "t=85 request-4"), fired.subList(0, 3));
        assertTrue(metrics(run).get(Metric.READ_TICKS).orElseThrow() > 92 * 8 + 416);
    }

    private void serializableReadsTakeOnlyTheTripHome() {
        // A serializable read is answered by its home at once: c = 4 ticks, 36 x 4 = 144, at every distance and with
        // every leader. It may be stale: some are, here, and none is a violation.
        for (long f : List.of(2L, 4L, 8L)) {
            for (long seed = 0; seed <= 2; seed++) {
                var run = readers(ReadMode.SERIALIZABLE, far(f), RaftScenario.CONFIG, new NetworkConditions(seed, 0, 0));
                assertEquals(144L, metrics(run).get(Metric.READ_TICKS).orElseThrow());
                assertEquals(0L, metrics(run).get(Metric.VIOLATIONS).orElseThrow());
            }
        }
        assertTrue(metrics(readers(ReadMode.SERIALIZABLE, far(8), RaftScenario.CONFIG, FIXED)).get(Metric.STALE_READS)
                .orElseThrow() > 0);
    }

    private void metricsNameTheFirstLeaderAndCountMessagesBetweenRegions() {
        // far_messages counts the sends between {n1, n4, n5, n6, n9} and {n2, n3, n7, n8}, counted here by region.
        var a = Set.of(1, 4, 5, 6, 9);
        for (ReadMode mode : ReadersScenario.ALL_MODES) {
            var run = readers(mode, far(8), RaftScenario.CONFIG, FIXED);
            long between = run.cluster().network().trace().stream()
                    .filter(event -> event instanceof TraceEvent.Sent(_, Message message)
                            && a.contains(message.source().number()) != a.contains(message.destination().number()))
                    .count();
            assertTrue(between > 0);
            assertEquals(between, metrics(run).get(Metric.FAR_MESSAGES).orElseThrow());
            assertEquals(0L, metrics(readers(mode, far(2), RaftScenario.CONFIG, FIXED)).get(Metric.FAR_MESSAGES)
                    .orElseThrow());
        }
        // first_leader is the first server seen leading, not the latest (ADR-0035 item 10): in the raft demo on far 8,
        // n1 leads from t=39 (n2's and n3's far votes, as in the readers demo) and is crashed at t=80, so another
        // server leads at the horizon; first_leader stays 1.
        var raft = RaftScenario.run(RaftScenario.NODES, far(8), RaftScenario.CONFIG, FIXED);
        assertEquals(Optional.of(new NodeId(1)), raft.crashedLeader());
        assertTrue(raft.cluster().currentLeader().isPresent());
        assertFalse(raft.cluster().currentLeader().orElseThrow().equals(new NodeId(1)));
        var raftMetrics = RunMetrics.of(new ScenarioRun(raft.cluster(), raft.events()));
        assertEquals(39L, raftMetrics.get(Metric.FIRST_LEADER_TICK).orElseThrow());
        assertEquals(1L, raftMetrics.get(Metric.FIRST_LEADER).orElseThrow());
        // And it is missing when no server led: the first election timeout at seed 0 falls at t=23, so by t=20 nobody has.
        var early = new RaftCluster(far(8).topology(5, 5), RaftScenario.CONFIG, FIXED);
        long events = early.network().runUntil(new SimTime(20), 10_000);
        var none = RunMetrics.of(new ScenarioRun(early, events));
        assertTrue(none.get(Metric.FIRST_LEADER_TICK).isEmpty());
        assertTrue(none.get(Metric.FIRST_LEADER).isEmpty());
    }

    private void everyDemoRunsOnAPlacedCluster() {
        // Every catalog demo, on its five servers in regions abbaa with far 6, its clients sitting with servers 1, 2,
        // ... in turn: no failure, and no violation but the drift demos' designed stale lease reads (ADR-0024).
        var shape = ScenarioCatalog.DEMO_SHAPE.withLatency(2).withRegions("abbaa", 6);
        int runs = 0;
        for (Scenario demo : ScenarioCatalog.demos()) {
            ScenarioRun run = demo.run(new NetworkConditions(1, 1, 0), shape);
            runs++;
            boolean designed = demo.name().startsWith("drift-lease-");
            if (!designed) {
                assertEquals(demo.name() + ": " + List.of(), demo.name() + ": " + run.cluster().violations());
            }
        }
        assertEquals(ScenarioCatalog.demos().size(), runs);
        // ADR-0034 on the same placed cluster: catch-up-wide with a snapshot every 8 entries sent in chunks of 4 over a
        // bandwidth of 2. The crashed server is caught up by a snapshot, installed whole from its chunks, and nothing
        // is violated.
        var sized = shape.withSnapshot(8).withChunk(4).withBandwidth(2);
        Scenario wide = ScenarioCatalog.demos().stream().filter(demo -> demo.name().equals("catch-up-wide")).findFirst()
                .orElseThrow();
        ScenarioRun chunked = wide.run(sized.applyTo(new NetworkConditions(1, 1, 0)), sized);
        assertEquals(List.of(), chunked.cluster().violations());
        assertEquals(2, chunked.cluster().network().conditions().bandwidth());
        assertTrue(chunked.cluster().network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Observed(
                _, _, SnapshotInstalled _)));
        assertTrue(chunked.cluster().network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Sent(
                _, Message message) && message.body() instanceof chronos.consensus.RaftMessage.InstallSnapshot install
                && install.offset() > 0));
    }

    private void theCommandLineAndTheLabTakeRegions() {
        var raft = ChronosApplication.raftOptions(List.of("regions=abbaa", "far=8", "seed=3", "prevote=on"));
        assertEquals(Mesh.placed(2, "abbaa", 8), raft.mesh());
        assertEquals(3L, raft.conditions().seed());
        assertTrue(raft.config().preVote());
        assertEquals(Mesh.uniform(2), ChronosApplication.raftOptions(List.of("seed=3")).mesh());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.raftOptions(List.of("regions=abbaa")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.raftOptions(List.of("far=8")));
        // Given twice, an option takes its last value (ChronosApplication.mesh).
        assertEquals(Mesh.placed(2, "abbaa", 8), ChronosApplication.raftOptions(List.of("regions=aaaaa", "far=3",
                "regions=abbaa", "far=8")).mesh());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.raftOptions(List.of("regions=abba", "far=8")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.raftOptions(List.of("regions=abbaa", "far=1")));
        assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("readers", List.of("follower", "regions=abbaa")));
        ChronosApplication.select("readers", List.of("serializable", "regions=abbaa", "far=8"));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("stale-read", List.of("serializable")));
        // The trace header names the placement after the configuration's suffixes.
        assertTrue(ReadersScenario.render(ReadMode.SERIALIZABLE, far(8), RaftScenario.CONFIG.withPreVote(true), FIXED)
                .getFirst().contains(" scenario=raft-readers-serializable-prevote-regions-abbaa-far8 nodes=9 "));
        assertTrue(ReadersScenario.render(ReadMode.SERIALIZABLE, RaftScenario.CONFIG, FIXED).getFirst()
                .contains(" scenario=raft-readers-serializable nodes=9 "));
        // The lab: one letter per server, the members and then the spares; clients sit with the member they read at.
        LabSetup lab = ChronosApplication.labOptions(List.of("regions=abbaa", "far=8", "clients=3", "reads=serializable"));
        assertEquals("abbaa", lab.regions());
        assertEquals(8L, lab.far());
        assertEquals(ReadMode.SERIALIZABLE, lab.reads());
        assertEquals(new NodeId(2), lab.policy(2).home());
        assertEquals(java.util.OptionalLong.of(8), lab.topology().latency(new NodeId(6), new NodeId(2)));
        assertEquals(java.util.OptionalLong.of(2), lab.topology().latency(new NodeId(7), new NodeId(2)));
        assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.labOptions(List.of("regions=abbaa", "far=8", "spares=1")));
        LabSetup spare = ChronosApplication.labOptions(List.of("spares=1", "regions=abbaab", "far=8", "clients=1"));
        // The spare n6 sits in b; the client n7 sits with n1, in a.
        assertEquals(java.util.OptionalLong.of(8), spare.topology().latency(new NodeId(6), new NodeId(1)));
        assertEquals(java.util.OptionalLong.of(2), spare.topology().latency(new NodeId(7), new NodeId(1)));
        // Clients follow the members, not the spares: the sixth client, n12, sits with n1 again, not with the spare.
        LabSetup six = ChronosApplication.labOptions(List.of("spares=1", "regions=abbaab", "far=8", "clients=6"));
        assertEquals(java.util.OptionalLong.of(2), six.topology().latency(new NodeId(12), new NodeId(1)));
        assertEquals(java.util.OptionalLong.of(8), six.topology().latency(new NodeId(12), new NodeId(6)));
        assertEquals(Mesh.uniform(2), ChronosApplication.labOptions(List.of()).mesh());
        // Every Raft demo on the command line runs on the placement it is given: the trace header names it.
        for (List<String> command : List.of(List.of("raft"), List.of("replicate"), List.of("partition", "minority-leader"),
                List.of("client", "exactly-once"), List.of("stale-read", "local"), List.of("handover", "transfer"),
                List.of("catch-up", "wide=on"), List.of("membership", "add"), List.of("pipeline", "4"),
                List.of("readers", "serializable"), List.of("sessions", "stop"), List.of("drift", "lease", "100"),
                List.of("stale-leader"))) {
            var arguments = new ArrayList<>(command.subList(1, command.size()));
            arguments.addAll(List.of("regions=abbaa", "far=3"));
            String header = firstLine(command.getFirst(), arguments);
            assertEquals(command + ": true", command + ": " + header.contains("-regions-abbaa-far3 nodes="));
        }
    }

    /** The first line a demo prints with {@code options}, run as the command line would run it. */
    private static String firstLine(String demo, List<String> options) {
        var captured = new java.io.ByteArrayOutputStream();
        java.io.PrintStream original = System.out;
        System.setOut(new java.io.PrintStream(captured, true, java.nio.charset.StandardCharsets.UTF_8));
        try {
            ChronosApplication.select(demo, options).run();
        } finally {
            System.setOut(original);
        }
        return captured.toString(java.nio.charset.StandardCharsets.UTF_8).lines().findFirst().orElseThrow();
    }

    private void scriptsKeepTheirOwnRegions() {
        String text = """
                # chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 regions=abbaa far=8 clients=3 reads=serializable
                t=60 command n7 ?x
                t=100 end
                """;
        LabScript script = LabScript.parse(text);
        assertEquals(text, script.format());
        assertEquals(Mesh.placed(2, "abbaa", 8), script.setup().mesh());
        assertThrows(IllegalArgumentException.class, () -> LabScript.parse(text.replace(" far=8", "")));
        assertThrows(IllegalArgumentException.class, () -> LabScript.parse(text.replace("regions=abbaa", "regions=abba")));
        // Regions need letters: an empty regions= is refused, even with far equal to the latency.
        assertThrows(IllegalArgumentException.class, () -> LabScript.parse(text.replace("regions=abbaa far=8",
                "regions= far=2")));
        // On a plan's cluster a placed script keeps its links: a line naming a latency is refused, a line without one
        // runs it as recorded.
        Scenario placed = ScenarioCatalog.script("script:placed", script);
        assertThrows(IllegalArgumentException.class,
                () -> placed.run(FIXED, ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2")));
        ScenarioRun own = placed.run(FIXED, ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8"));
        assertEquals(java.util.OptionalLong.of(8), own.cluster().network().topology().latency(new NodeId(7), new NodeId(1)));
        // A script without regions takes a line's regions.
        Scenario plain = ScenarioCatalog.script("script:plain", LabScript.parse(text.replace(" regions=abbaa far=8", "")));
        ScenarioRun onRegions = plain.run(FIXED,
                ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 regions=abbaa far=8"));
        assertEquals(java.util.OptionalLong.of(8), onRegions.cluster().network().topology()
                .latency(new NodeId(7), new NodeId(1)));
        // ADR-0034's fields beside them: the regions are written after the bandwidth and round-trip with the threshold,
        // the chunk, and the anchor; the chunk and anchor withers keep the regions.
        String sized = """
                # chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 bandwidth=2 regions=abbaa far=8 snapshot=4 chunk=2 anchor=on clients=3 reads=serializable
                t=60 command n7 ?x
                t=100 end
                """;
        LabScript withSizes = LabScript.parse(sized);
        assertEquals(sized, withSizes.format());
        assertEquals(Mesh.placed(2, "abbaa", 8), withSizes.setup().mesh());
        assertEquals(2, withSizes.setup().conditions().bandwidth());
        LabSetup chunked = script.setup().withSnapshotChunk(2).withSnapshotAnchor(true);
        assertEquals(List.of("abbaa", 8L), List.of(chunked.regions(), chunked.far()));
    }

    private void everyLabSetupWitherKeepsItsRegions() {
        // ADR-0035: a placed lab setup keeps its regions and far latency through every wither (none rebuilds it from
        // a constructor without them), so a lab option or a script field applied after the regions cannot drop them.
        LabSetup placed = LabSetup.DEFAULT.withClients(3, ReadMode.SERIALIZABLE, 1).withRegions("abbaa", 8);
        assertEquals(Mesh.placed(2, "abbaa", 8), placed.mesh());
        for (LabSetup changed : List.of(placed.with(new NetworkConditions(7, 1, 0)), placed.withPreVote(true),
                placed.withCheckQuorum(true), placed.withVoteLease(true), placed.withSnapshotThreshold(8),
                placed.withSessionTimeout(60), placed.withSessionTimeout(60).withMaxSessions(2),
                placed.withPreVote(true).withLeaseBound(1100), placed.withBatchReads(true), placed.withSnapshotChunk(2),
                placed.withSnapshotAnchor(true), placed.withClients(2, ReadMode.FOLLOWER, 2), placed.withSpares(0),
                placed.withFifo(true))) {
            assertEquals(Mesh.placed(2, "abbaa", 8), changed.mesh());
        }
        // On another cluster a setup takes that cluster's links, regions or none.
        assertEquals(Mesh.uniform(3), placed.on(5, 3, placed.config(), FIXED).mesh());
        assertEquals(Mesh.placed(1, "aabba", 4), placed.on(5, Mesh.placed(1, "aabba", 4), placed.config(), FIXED).mesh());
        // The letters name the members and then the spares: a spare added to five letters is refused.
        assertThrows(IllegalArgumentException.class, () -> placed.withSpares(1));
        assertEquals(Mesh.placed(2, "abbaab", 8), LabSetup.DEFAULT.withSpares(1).withRegions("abbaab", 8).mesh());
    }
}
