package chronos.app;

import chronos.consensus.QueryHeld;
import chronos.consensus.ReadMode;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import chronos.network.TraceFormat;
import java.util.List;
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
                new TestCase("ReadBackScenarioTest.theLinearizableModesRunTheSameWithOrWithoutSeen", suite::theLinearizableModesRunTheSameWithOrWithoutSeen)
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

    private static List<String> lines(ReadBackScenario.Run run) {
        return run.cluster().network().trace().stream().map(TraceFormat::line).toList();
    }

    /** A trace line as a client that does not track what it has seen would have it. */
    private static String withoutSeen(String line) {
        return line.replaceAll(", seen=[0-9]+", "").replaceAll("(ClientReply\\[[^\\]]*), index=[0-9]+", "$1");
    }
}
