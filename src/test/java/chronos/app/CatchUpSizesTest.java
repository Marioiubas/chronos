package chronos.app;

import chronos.consensus.RaftConfig;
import chronos.consensus.RaftMessage;
import chronos.consensus.SnapshotInstalled;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.Message;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import chronos.network.TraceFormat;
import chronos.testing.TestSupport.TestCase;
import chronos.visualization.LabScript;
import chronos.visualization.LabSetup;
import java.util.ArrayList;
import java.util.List;
import java.util.OptionalLong;
import static chronos.testing.TestSupport.*;

/** ADR-0034 in the catch-up demo, its catalog names, the command line, and lab scripts. */
public final class CatchUpSizesTest {
    private static final NodeId N2 = new NodeId(2);
    private static final RaftConfig CONFIG = RaftScenario.CONFIG;

    public static List<TestCase> cases() {
        var suite = new CatchUpSizesTest();
        return List.of(
                new TestCase("CatchUpSizesTest.aKeyPerWriteNamesItsKeysInOrder", suite::aKeyPerWriteNamesItsKeysInOrder),
                new TestCase("CatchUpSizesTest.recordsAndCatchUpOfTheHandCheckedRuns", suite::recordsAndCatchUpOfTheHandCheckedRuns),
                new TestCase("CatchUpSizesTest.theAnchorSparesOnlyTheSnapshotsAFollowerDidNotNeed",
                        suite::theAnchorSparesOnlyTheSnapshotsAFollowerDidNotNeed),
                new TestCase("CatchUpSizesTest.chunksOfTheWideStateArriveOneRoundTripApart",
                        suite::chunksOfTheWideStateArriveOneRoundTripApart),
                new TestCase("CatchUpSizesTest.catalogNamesAreTheDemosOwnRuns", suite::catalogNamesAreTheDemosOwnRuns),
                new TestCase("CatchUpSizesTest.theCommandLineAndScriptsTakeTheOptions", suite::theCommandLineAndScriptsTakeTheOptions)
        );
    }

    private static RunMetrics metrics(CatchUpScenario.Run run) {
        return RunMetrics.of(new ScenarioRun(run.cluster(), run.events()));
    }

    /** Each {@code node@tick:index} at which a server installed a snapshot. */
    private static List<String> installs(CatchUpScenario.Run run) {
        var installs = new ArrayList<String>();
        for (TraceEvent event : run.cluster().network().trace()) {
            if (event instanceof TraceEvent.Observed(SimTime time, NodeId node, SnapshotInstalled installed)) {
                installs.add(node + "@" + time.ticks() + ":" + installed.index());
            }
        }
        return installs;
    }

    /** The messages n1 sent n2, with their send tick, whose text starts with {@code kind}. */
    private static List<String> sentToN2(CatchUpScenario.Run run, String kind) {
        var sent = new ArrayList<String>();
        for (TraceEvent event : run.cluster().network().trace()) {
            if (event instanceof TraceEvent.Sent(SimTime time, Message message) && message.destination().equals(N2)
                    && message.body().toString().startsWith(kind)) {
                sent.add("t=" + time.ticks() + " " + message.body());
            }
        }
        return sent;
    }

    private void aKeyPerWriteNamesItsKeysInOrder() {
        assertEquals("k01=1", CatchUpScenario.command(true, 0));
        assertEquals("k10=10", CatchUpScenario.command(true, 9));
        assertEquals("k36=36", CatchUpScenario.command(true, 35));
        assertEquals("a=5", CatchUpScenario.command(false, 4));
    }

    private void recordsAndCatchUpOfTheHandCheckedRuns() {
        // ADR-0020's hand-checked runs at seed 0: n2 recovers at t=300, when 27 is the highest index applied (by n1 at
        // t=296). Without snapshots the batch in flight brings 4-19 at t=301 and the next 20-28 at t=305; with T = 8
        // the snapshot at 24 arrives at t=301 and 25-28 at t=305: 5 ticks either way. Every snapshot of the four keys
        // carries 5 records (four values and n6's session), and 45 were sent: 225, beside 282 entries.
        var entries = metrics(CatchUpScenario.run(CONFIG, NetworkConditions.FIXED));
        assertEquals(OptionalLong.of(881), entries.get(Metric.RECORDS_SENT));
        assertEquals(OptionalLong.of(0), entries.get(Metric.SNAPSHOT_RECORDS));
        assertEquals(OptionalLong.of(5), entries.get(Metric.CATCH_UP_TICKS));
        var snapshots = metrics(CatchUpScenario.run(CONFIG.withSnapshotThreshold(8), NetworkConditions.FIXED));
        assertEquals(OptionalLong.of(45), snapshots.get(Metric.SNAPSHOTS_SENT));
        assertEquals(OptionalLong.of(225), snapshots.get(Metric.SNAPSHOT_RECORDS));
        assertEquals(OptionalLong.of(282), snapshots.get(Metric.ENTRIES_SENT));
        assertEquals(OptionalLong.of(507), snapshots.get(Metric.RECORDS_SENT));
        assertEquals(OptionalLong.of(5), snapshots.get(Metric.CATCH_UP_TICKS));
    }

    private void theAnchorSparesOnlyTheSnapshotsAFollowerDidNotNeed() {
        // T = 8 at jitter 0: no follower is ever one reply behind (EXP-0024), so the anchor changes nothing.
        var plain8 = CatchUpScenario.run(CONFIG.withSnapshotThreshold(8), NetworkConditions.FIXED);
        var anchored8 = CatchUpScenario.run(CONFIG.withSnapshotThreshold(8).withSnapshotAnchor(true), NetworkConditions.FIXED);
        assertEquals(plain8.cluster().network().trace(), anchored8.cluster().network().trace());
        // T = 4: n1 compacts at 4 at t=66, 6 ticks after n2 crashed. n1 sent n2 entry 4 at t=62 and last heard from it
        // at t=59 (n2's reply sent at t=57), so through t=78 its messages to n2 are anchored at 4 (t=67, 72, 75); the
        // next, at t=82, is a snapshot. After the recovery, n1 sent n2 entries 25-28 at t=303 and t=306; its compaction
        // at 28 at t=306 then meets n2's acknowledgement of 28 still on its way, and the heartbeat of t=307 is anchored
        // at 28 instead of a second install.
        var plain4 = CatchUpScenario.run(CONFIG.withSnapshotThreshold(4), NetworkConditions.FIXED);
        var anchored4 = CatchUpScenario.run(CONFIG.withSnapshotThreshold(4).withSnapshotAnchor(true), NetworkConditions.FIXED);
        assertEquals(List.of("n2@301:24", "n2@309:28"), installs(plain4));
        assertEquals(List.of("n2@301:24"), installs(anchored4));
        var anchoredSends = sentToN2(anchored4, "AppendEntries").stream()
                .filter(line -> Long.parseLong(line.substring(2, line.indexOf(' '))) <= 307)
                .filter(line -> line.contains("prevLogIndex=4,") || line.contains("prevLogIndex=28,")).toList();
        assertEquals(List.of(
                "t=67 AppendEntries[term=1, prevLogIndex=4, prevLogTerm=1, entries=[], leaderCommit=4]",
                "t=72 AppendEntries[term=1, prevLogIndex=4, prevLogTerm=1, entries=[LogEntry[term=1, command=d=4, "
                        + "request=n6#4]], leaderCommit=4]",
                "t=75 AppendEntries[term=1, prevLogIndex=4, prevLogTerm=1, entries=[LogEntry[term=1, command=d=4, "
                        + "request=n6#4]], leaderCommit=4]",
                "t=307 AppendEntries[term=1, prevLogIndex=28, prevLogTerm=1, entries=[], leaderCommit=28]"), anchoredSends);
        assertEquals(List.of(), anchored4.cluster().violations());
        assertTrue(anchored4.cluster().converged());
    }

    private void chunksOfTheWideStateArriveOneRoundTripApart() {
        // A key per write, T = 8, bandwidth 2, chunks of 4: the snapshot at 24 holds 23 keys and n6's session, 24
        // records, six chunks. Chunk 0, sent at t=299 while n2 was down, arrives at t=303 (2 ticks for 4 records, 2 of
        // latency); each answer takes 2 ticks back and the next chunk 4 out: chunks at 309, 315, 321, 327, and the last
        // at 333, when n2 installs. n1 then sends 25-31, 7 entries, at t=335: 3 + 2 ticks, so n2 applies 27 at t=340.
        var conditions = NetworkConditions.FIXED.withBandwidth(2);
        RaftConfig wide8 = CONFIG.withSnapshotThreshold(8);
        var chunked = CatchUpScenario.run(true, wide8.withSnapshotChunk(4), conditions);
        assertEquals(List.of("n2@333:24"), installs(chunked));
        assertEquals(OptionalLong.of(40), metrics(chunked).get(Metric.CATCH_UP_TICKS));
        var delivered = new ArrayList<String>();
        for (TraceEvent event : chunked.cluster().network().trace()) {
            if (event instanceof TraceEvent.Delivered(SimTime time, Message message) && message.destination().equals(N2)
                    && message.body() instanceof RaftMessage.InstallSnapshot install && time.ticks() >= 300
                    && !delivered.contains("offset=" + install.offset())) {
                delivered.add("offset=" + install.offset());
                delivered.add("t=" + time.ticks() + " records=" + install.payload() + " done=" + install.done());
            }
        }
        assertEquals(List.of("offset=0", "t=303 records=4 done=false", "offset=4", "t=309 records=4 done=false",
                "offset=8", "t=315 records=4 done=false", "offset=12", "t=321 records=4 done=false",
                "offset=16", "t=327 records=4 done=false", "offset=20", "t=333 records=4 done=true"), delivered);
        // Whole, the snapshot at 24 takes 12 + 2 ticks: the copy sent at t=291 arrives at t=305.
        var whole = CatchUpScenario.run(true, wide8, conditions);
        assertEquals(List.of("n2@305:24"), installs(whole));
        assertEquals(OptionalLong.of(11), metrics(whole).get(Metric.CATCH_UP_TICKS));
        // Chunks carry fewer records: one chunk per message to n2 while it is down, not the whole state.
        assertTrue(metrics(chunked).get(Metric.RECORDS_SENT).getAsLong() < metrics(whole).get(Metric.RECORDS_SENT).getAsLong());
        assertEquals(OptionalLong.of(530), metrics(chunked).get(Metric.RECORDS_SENT));
        assertEquals(OptionalLong.of(958), metrics(whole).get(Metric.RECORDS_SENT));
        for (var run : List.of(chunked, whole)) {
            assertEquals(List.of(), run.cluster().violations());
            assertTrue(run.cluster().converged());
        }
    }

    private static ScenarioRun demo(String name, NetworkConditions conditions) {
        var scenario = ScenarioCatalog.demos().stream().filter(candidate -> candidate.name().equals(name)).findFirst()
                .orElseThrow();
        return scenario.run(conditions, scenario.shape());
    }

    private void catalogNamesAreTheDemosOwnRuns() {
        var conditions = new NetworkConditions(3, 1, 0);
        assertEquals(CatchUpScenario.run(true, CONFIG, conditions).cluster().network().trace(),
                demo("catch-up-wide", conditions).cluster().network().trace());
        assertEquals(CatchUpScenario.run(false, CONFIG.withPreVote(true).withSnapshotAnchor(true), conditions).cluster()
                .network().trace(), demo("catch-up-prevote-anchor", conditions).cluster().network().trace());
        assertEquals(CatchUpScenario.run(true, CONFIG.withVoteLease(true).withSnapshotAnchor(true), conditions).cluster()
                .network().trace(), demo("catch-up-wide-leasevote-anchor", conditions).cluster().network().trace());
    }

    private void theCommandLineAndScriptsTakeTheOptions() {
        var raft = ChronosApplication.raftOptions(List.of("snapshot=8", "chunk=4", "anchor=on", "bandwidth=2", "seed=5"));
        assertEquals(4, raft.config().snapshotChunk());
        assertTrue(raft.config().snapshotAnchor());
        assertEquals(new NetworkConditions(5, 0, 0, 0, 2), raft.conditions());
        assertEquals("raft-catch-up-wide-snapshot8-chunk4-anchor", RaftReport.name("raft-catch-up-wide", raft.config()));
        ChronosApplication.select("catch-up", List.of("wide=on", "snapshot=8", "chunk=4", "bandwidth=2", "anchor=on"));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("catch-up", List.of("wide=yes")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("flood", List.of("bandwidth=2")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("raft", List.of("chunk=-1")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("raft", List.of("bandwidth=-1")));
        // The laboratory takes them, and a script keeps them in its header, after drift, the threshold, and batchreads.
        LabSetup setup = ChronosApplication.labOptions(List.of("bandwidth=2", "snapshot=4", "chunk=2", "anchor=on"));
        assertEquals(2, setup.conditions().bandwidth());
        assertEquals(2, setup.config().snapshotChunk());
        assertTrue(setup.config().snapshotAnchor());
        var script = new LabScript(setup, List.of(), new SimTime(9));
        assertTrue(script.format().startsWith("# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0"
                + " loss=0 bandwidth=2 snapshot=4 chunk=2 anchor=on\n"));
        assertEquals(script, LabScript.parse(script.format()));
        assertEquals(LabSetup.DEFAULT, LabScript.parse("# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0"
                + " jitter=0 loss=0 bandwidth=0 chunk=0 anchor=off\nt=9 end").setup());
        // A bandwidth alone is an option of ADR-0034 too, so the summary gives the records and the catch-up (the build
        // audit's BA6; catch-up 9 at seed 0: plan audit, derived values).
        String summary = CatchUpScenario.render(CONFIG, NetworkConditions.FIXED.withBandwidth(2)).getLast();
        assertTrue(summary.contains(" records-sent="));
        assertTrue(summary.contains(" catch-up-ticks=9 "));
        // The trace header names the bandwidth only when there is one.
        assertTrue(CatchUpScenario.render(true, CONFIG.withSnapshotThreshold(8), NetworkConditions.FIXED.withBandwidth(2))
                .getFirst().endsWith(" loss=0 bandwidth=2"));
        assertFalse(TraceFormat.header("x", chronos.network.Topology.fullMesh(2, 1), NetworkConditions.FIXED)
                .contains("bandwidth"));
    }
}
