package chronos.app;

import chronos.consensus.ClientPolicy;
import chronos.consensus.QueryHeld;
import chronos.consensus.QueryReply;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.Mesh;
import chronos.network.Message;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import chronos.network.TraceFormat;
import chronos.visualization.LabScript;
import chronos.visualization.LabSetup;
import java.io.ByteArrayOutputStream;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0036 in the demos: four clients, n6 to n9, each writing its own key and reading it back six times with one
 * operation at a time, client {@code i} reading at server {@code i} (its home) in follower and serializable modes and
 * at its guess of the leader in read-index mode; on servers in regions abbaa (n1, n4, n5 in a; n2, n3 in b) each client
 * sits with its home, so n6 and n9 sit in a, n7 and n8 in b.
 *
 * <p>The mechanisms without jitter, derived from the rules. A client's first write goes to n1; once a success names
 * the leader, writes and read-index reads go there. A read at the leader from a client {@code d} ticks away takes
 * {@code 2d} plus the leader's round to its nearest majority: 4 ticks for a leader in a (two near servers), {@code 2f}
 * for one in b (it needs a server in a). So, six reads per client, with a leader in a, n6 and n9 pay 8 a read and n7
 * and n8 {@code 2f + 4}: {@code 24f + 144} in all; with a leader in b, n7 and n8 pay {@code 4 + 2f} and n6 and n9
 * {@code 4f}: {@code 72f + 48}. A serializable read is answered by its home at once: 4 ticks. With what it has seen,
 * a home that has not applied the client's write holds the read until an AppendEntries from the leader brings the
 * commit: the heartbeat at most 8 ticks after the commit, which reaches the home as far from the leader as the client,
 * that heard of the commit, is: at most {@code 8 - 2 = 6} ticks of waiting.
 */
public final class ReadBackScenarioTest {
    private static final NetworkConditions FIXED = NetworkConditions.FIXED;

    public static List<TestCase> cases() {
        var suite = new ReadBackScenarioTest();
        return List.of(
                new TestCase("ReadBackScenarioTest.readsAtTheLeaderCostTheTripToItAndItsRound", suite::readsAtTheLeaderCostTheTripToItAndItsRound),
                new TestCase("ReadBackScenarioTest.serializableReadsMissTheirClientsOwnWrites", suite::serializableReadsMissTheirClientsOwnWrites),
                new TestCase("ReadBackScenarioTest.seenReadsWaitAtHomeForTheirClientsOwnWrites", suite::seenReadsWaitAtHomeForTheirClientsOwnWrites),
                new TestCase("ReadBackScenarioTest.theLinearizableModesRunTheSameWithOrWithoutSeen", suite::theLinearizableModesRunTheSameWithOrWithoutSeen),
                new TestCase("ReadBackScenarioTest.aDeposedLeaderServesATrackedLocalReadByReadIndex", suite::aDeposedLeaderServesATrackedLocalReadByReadIndex),
                new TestCase("ReadBackScenarioTest.theCommandLineTheLabAndScriptsTakeSeen", suite::theCommandLineTheLabAndScriptsTakeSeen)
        );
    }

    private static Mesh far(long ticks) {
        return Mesh.placed(2, "abbaa", ticks);
    }

    private static ReadBackScenario.Run run(ReadMode mode, boolean seen, Mesh mesh, NetworkConditions conditions) {
        return ReadBackScenario.run(mode, seen, RaftScenario.NODES, mesh, RaftScenario.CONFIG, conditions);
    }

    private static long metric(ReadBackScenario.Run run, Metric metric) {
        return RunMetrics.of(new ScenarioRun(run.cluster(), run.events())).get(metric).orElseThrow();
    }

    private void readsAtTheLeaderCostTheTripToItAndItsRound() {
        // Seed 0: n1 leads from before t=40 alone in its term (ADR-0035's mechanism), in a: 24f + 144.
        assertEquals(192L, metric(run(ReadMode.READ_INDEX, false, Mesh.uniform(2), FIXED), Metric.READ_TICKS));
        for (long f : List.of(2L, 4L, 8L)) {
            var run = run(ReadMode.READ_INDEX, false, far(f), FIXED);
            assertEquals(1L, metric(run, Metric.FIRST_LEADER));
            assertEquals(24 * f + 144, metric(run, Metric.READ_TICKS));
            assertEquals(24L, metric(run, Metric.CLIENT_READS));
            assertEquals(0L, metric(run, Metric.MISSED_OWN_WRITES));
        }
        // Seed 10 at far 8: n3 leads, in b: 72f + 48.
        var b = run(ReadMode.READ_INDEX, false, far(8), new NetworkConditions(10, 0, 0));
        assertEquals(3L, metric(b, Metric.FIRST_LEADER));
        assertEquals(72 * 8 + 48L, metric(b, Metric.READ_TICKS));
    }

    private void serializableReadsMissTheirClientsOwnWrites() {
        // Every read takes the trip home and back, 4 ticks, at any far latency; some miss the write the client just
        // heard was applied. At far 8, seed 0, the first: n9's write d=2 runs at index 7 at t=58 and n9 hears of it at
        // t=60; its read reaches its home n4 at t=62, before n1's next heartbeat (t=63) has told n4 the commit, so n4
        // answers d=1 from index 5.
        var uniform = run(ReadMode.SERIALIZABLE, false, Mesh.uniform(2), FIXED);
        assertEquals(96L, metric(uniform, Metric.READ_TICKS));
        assertEquals(3L, metric(uniform, Metric.MISSED_OWN_WRITES));
        var placed = run(ReadMode.SERIALIZABLE, false, far(8), FIXED);
        assertEquals(96L, metric(placed, Metric.READ_TICKS));
        assertEquals(5L, metric(placed, Metric.MISSED_OWN_WRITES));
        assertEquals(0L, metric(placed, Metric.VIOLATIONS));
        var lines = placed.cluster().network().trace().stream().map(TraceFormat::line).toList();
        assertTrue(lines.contains("t=58 NOTE n1 EntryApplied[index=7, term=1, command=d=2, request=n9#3, duplicate=false]"));
        assertTrue(lines.contains("t=60 NOTE n9 CommandCompleted[command=d=2, attempts=1]"));
        assertTrue(lines.stream().anyMatch(line -> line.startsWith("t=62 SENT ")
                && line.endsWith(" n4->n9 QueryReply[sequence=4, answered=true, value=1, index=5, leaderHint=n1]")));
    }

    private void seenReadsWaitAtHomeForTheirClientsOwnWrites() {
        // The same run with what each client has seen: identical up to t=62, where n4 holds n9's read (seen 7, applied
        // 5) instead of answering it; the heartbeat n1 sends at t=63 with commit 7 reaches n4 at t=65, which then
        // answers d=2 from index 7 (at n9 at t=67): 7 ticks instead of 4. Two more reads are held at t=182, at n2 and
        // n3, each for one tick: 96 + 3 + 1 + 1 = 101 read ticks, and no read misses its client's write.
        var run = run(ReadMode.SERIALIZABLE, true, far(8), FIXED);
        assertEquals(List.of("t=62 n4 QueryHeld[client=n9, sequence=4, mode=SERIALIZABLE, seen=7, applied=5]",
                "t=182 n2 QueryHeld[client=n7, sequence=12, mode=SERIALIZABLE, seen=24, applied=23]",
                "t=182 n3 QueryHeld[client=n8, sequence=12, mode=SERIALIZABLE, seen=25, applied=23]"),
                run.cluster().network().trace().stream().filter(event -> event instanceof TraceEvent.Observed(_, _,
                        QueryHeld _)).map(event -> {
                            var observed = (TraceEvent.Observed) event;
                            return "t=" + observed.time().ticks() + " " + observed.node() + " " + observed.observation();
                        }).toList());
        var lines = run.cluster().network().trace().stream().map(TraceFormat::line).toList();
        assertTrue(lines.contains("t=67 NOTE n9 QueryAnswered[key=d, value=2, index=7, mode=SERIALIZABLE, invokedAt=60,"
                + " attempts=1]"));
        assertEquals(101L, metric(run, Metric.READ_TICKS));
        assertEquals(3L, metric(run, Metric.HELD_READS));
        assertEquals(0L, metric(run, Metric.MISSED_OWN_WRITES));
        assertEquals(0L, metric(run, Metric.VIOLATIONS));
        // Without regions, seed 0: the twin missed 3 and this run holds 3 reads.
        var uniform = run(ReadMode.SERIALIZABLE, true, Mesh.uniform(2), FIXED);
        assertEquals(3L, metric(uniform, Metric.HELD_READS));
        assertEquals(0L, metric(uniform, Metric.MISSED_OWN_WRITES));
    }

    private void theLinearizableModesRunTheSameWithOrWithoutSeen() {
        // A read-index read gets an index at least as high as anything its client has seen (ADR-0036), so tracking it
        // holds nothing: the runs are the same, event for event, but for the seen and index fields in the messages.
        for (ReadMode mode : List.of(ReadMode.READ_INDEX, ReadMode.FOLLOWER)) {
            for (Mesh mesh : List.of(Mesh.uniform(2), far(8))) {
                for (NetworkConditions conditions : List.of(FIXED, new NetworkConditions(5, 1, 50))) {
                    var plain = run(mode, false, mesh, conditions);
                    var seen = run(mode, true, mesh, conditions);
                    assertEquals(lines(plain), lines(seen).stream().map(ReadBackScenarioTest::withoutSeen).toList());
                    var a = RunMetrics.of(new ScenarioRun(plain.cluster(), plain.events()));
                    var b = RunMetrics.of(new ScenarioRun(seen.cluster(), seen.events()));
                    for (Metric metric : Metric.values()) {
                        assertEquals(a.get(metric), b.get(metric));
                    }
                }
            }
        }
    }

    private void aDeposedLeaderServesATrackedLocalReadByReadIndex() {
        // ADR-0036 item 4 (D4) in a real cluster: five servers, latency 2, seed 0, and one tracking client n6 reading
        // a=... in local mode after writing a=1. Once n6 has seen a=1's success (index 2), the leader n1 is cut off
        // alone (t=41); n5 leads term 2 and answers n6's read from index 3, its no-op (t=93), so n6 has seen 3 while n1,
        // still leading term 1 and having committed in it, has applied 2. Then n6 is cut off with n1 (t=93). Its next
        // reads go round the servers, one per 20-tick timeout; each that reaches n1 (t=115, 215, 315, 415, 515) is not
        // answered from index 2 but served by ReadIndex, whose round nobody can confirm: QueryHeld, no answer, no
        // violation. held_reads counts these local holds too (Metric.HELD_READS).
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        var reader = new NodeId(6);
        var operations = new ArrayList<>(List.of("a=1"));
        for (int read = 0; read < 80; read++) {
            operations.add("?a");
        }
        var client = new RaftClient(servers, operations, ClientPolicy.of(chronos.consensus.RaftClient.Mode.EXACTLY_ONCE,
                1, 20).withReads(ReadMode.LOCAL).withSeen(true));
        var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), RaftScenario.CONFIG, FIXED,
                new TreeMap<>(Map.of(reader, client)));
        var network = cluster.network();
        int phase = 0;
        for (long tick = 1; tick <= 600; tick++) {
            network.runUntil(new SimTime(tick), 1_000_000);
            if (phase == 0 && client.seen() > 0) {
                network.schedulePartition(new SimTime(tick), List.of(new NodeId(1)));
                assertEquals(41L, tick);
                phase = 1;
            } else if (phase == 1 && client.seen() > cluster.node(new NodeId(1)).appliedIndex()) {
                network.schedulePartition(new SimTime(tick), List.of(new NodeId(1), reader));
                assertEquals(93L, tick);
                assertEquals(3L, client.seen());
                phase = 2;
            }
        }
        var held = network.trace().stream().filter(event -> event instanceof TraceEvent.Observed(_, _, QueryHeld _))
                .map(TraceFormat::line).toList();
        assertEquals(List.of(115, 215, 315, 415, 515).stream().map(tick -> "t=" + tick
                + " NOTE n1 QueryHeld[client=n6, sequence=" + (8 + (tick - 115) / 20) + ", mode=LOCAL, seen=3, applied=2]")
                .toList(), held);
        assertTrue(network.trace().stream().noneMatch(event -> event instanceof TraceEvent.Sent(_, Message message)
                && message.source().equals(new NodeId(1)) && message.body() instanceof QueryReply reply
                && reply.answered()));
        assertEquals(List.of(), cluster.violations());
        assertEquals(5L, RunMetrics.of(new ScenarioRun(cluster, 0)).get(Metric.HELD_READS).orElseThrow());
    }

    /** The last line the read-back demo prints with {@code options}, run as the command line would run it. */
    private static String lastLine(List<String> options) {
        var captured = new ByteArrayOutputStream();
        PrintStream original = System.out;
        System.setOut(new PrintStream(captured, true, StandardCharsets.UTF_8));
        try {
            ChronosApplication.select("read-back", options).run();
        } finally {
            System.setOut(original);
        }
        return captured.toString(StandardCharsets.UTF_8).lines().toList().getLast();
    }

    private static List<String> lines(ReadBackScenario.Run run) {
        return run.cluster().network().trace().stream().map(TraceFormat::line).toList();
    }

    /** A trace line as a client that does not track what it has seen would have it. */
    private static String withoutSeen(String line) {
        return line.replaceAll(", seen=[0-9]+", "").replaceAll("(ClientReply\\[[^\\]]*), index=[0-9]+", "$1");
    }

    private void theCommandLineTheLabAndScriptsTakeSeen() {
        // The command line: the fixture's summary line with seen=on; seen=off (the last one wins) is the twin's.
        assertTrue(lastLine(List.of("serializable", "seen=on", "regions=abbaa", "far=8")).startsWith(
                "# read-back mode=serializable seen=on clients=[n6, n7, n8, n9] writes=24/24 reads=24/24 missed-own=0"
                        + " backward=0 held=3 stale=0 read-ticks=101 "));
        assertTrue(lastLine(List.of("serializable", "seen=on", "seen=off", "regions=abbaa", "far=8")).startsWith(
                "# read-back mode=serializable clients=[n6, n7, n8, n9] writes=24/24 reads=24/24 missed-own=5"));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("read-back", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("read-back", List.of("local")));
        assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("read-back", List.of("serializable", "seen=yes")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("readers", List.of("follower",
                "seen=on")));
        assertTrue(ReadBackScenario.render(ReadMode.SERIALIZABLE, true, far(8), RaftScenario.CONFIG.withPreVote(true), FIXED)
                .getFirst().contains(" scenario=raft-read-back-serializable-seen-prevote-regions-abbaa-far8 nodes=9 "));
        assertTrue(ReadBackScenario.render(ReadMode.READ_INDEX, false, Mesh.uniform(2), RaftScenario.CONFIG, FIXED)
                .getFirst().contains(" scenario=raft-read-back-read-index nodes=9 "));
        // The lab: clients that track what they have seen; tracking needs clients.
        LabSetup lab = ChronosApplication.labOptions(List.of("clients=4", "reads=serializable", "seen=on"));
        assertTrue(lab.seen());
        assertTrue(lab.policy(2).seen());
        assertEquals(new NodeId(2), lab.policy(2).home());
        assertFalse(ChronosApplication.labOptions(List.of("clients=4")).policy(1).seen());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.labOptions(List.of("seen=on")));
        // A script records it after fifo=on and parses back to the same text.
        var script = new LabScript(lab.withFifo(true), List.of(), new SimTime(10)).format();
        assertTrue(script.lines().findFirst().orElseThrow().endsWith(" clients=4 reads=serializable fifo=on seen=on"));
        assertEquals(script, LabScript.parse(script).format());
        assertTrue(LabScript.parse(script).setup().seen());
        // Every way of deriving a lab setup keeps it (ADR-0035's lesson about withers).
        LabSetup tracking = lab.withSessionTimeout(60);
        for (LabSetup derived : List.of(tracking.with(new NetworkConditions(1, 1, 0)), tracking.withPreVote(true),
                tracking.withCheckQuorum(true), tracking.withVoteLease(true), tracking.withSnapshotThreshold(4),
                tracking.withSessionTimeout(30), tracking.withMaxSessions(2), tracking.withPreVote(true).withLeaseBound(1100),
                tracking.withBatchReads(true), tracking.withSnapshotChunk(2), tracking.withSnapshotAnchor(true),
                tracking.withClients(3, ReadMode.LOCAL, 2), tracking.on(5, far(8), new RaftConfig(20, 40, 8), FIXED),
                tracking.withRegions("abbaa", 8), tracking.withSpares(1), tracking.withFifo(true))) {
            assertTrue(derived.seen());
        }
        assertFalse(tracking.withSeen(false).seen());
        assertEquals(ClientPolicy.of(chronos.consensus.RaftClient.Mode.EXACTLY_ONCE, 1, 40).withWindow(1).withSeen(true)
                .readingAt(new NodeId(2), ReadMode.SERIALIZABLE), lab.policy(2));
    }
}
