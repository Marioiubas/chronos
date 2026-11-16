package chronos.app;

import chronos.consensus.AddServer;
import chronos.consensus.AutoTransfer;
import chronos.consensus.CatchUp;
import chronos.consensus.ClientCommand;
import chronos.consensus.ClientPolicy;
import chronos.consensus.ClusterSetup;
import chronos.consensus.JointChange;
import chronos.consensus.Membership;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.consensus.RemoveServer;
import chronos.consensus.SessionPolicy;
import chronos.consensus.TransferLeadership;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Control;
import chronos.network.MessageBody;
import chronos.network.NetworkConditions;
import chronos.network.SimulatedNetwork;
import chronos.network.StreamDraws;
import chronos.network.Topology;
import chronos.testing.TestSupport.TestCase;
import chronos.visualization.LabAction;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.HexFormat;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import static chronos.testing.TestSupport.*;

/** ADR-0039: a run file's text, its strict reading, its replay from data alone, and what the laboratory can open. */
public final class RunFileTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final Provenance BUILD = new Provenance("r1", "s1", "25");
    private static final RaftConfig CONFIG = new RaftConfig(20, 40, 8);

    public static List<TestCase> cases() {
        var suite = new RunFileTest();
        return List.of(
                new TestCase("RunFileTest.aRunIsWrittenAsItsSetupCallsAndTrace", suite::aRunIsWrittenAsItsSetupCallsAndTrace),
                new TestCase("RunFileTest.aFileReadBackReplaysToTheRecordedTrace",
                        suite::aFileReadBackReplaysToTheRecordedTrace),
                new TestCase("RunFileTest.everyControlAndInputHasOneLine", suite::everyControlAndInputHasOneLine),
                new TestCase("RunFileTest.clientsAndEveryOptionAreWrittenAsTheLabWritesThem",
                        suite::clientsAndEveryOptionAreWrittenAsTheLabWritesThem),
                new TestCase("RunFileTest.anythingChangedUnknownOrOutOfPlaceIsRefused",
                        suite::anythingChangedUnknownOrOutOfPlaceIsRefused),
                new TestCase("RunFileTest.aReplayThatDiffersSaysWhere", suite::aReplayThatDiffersSaysWhere),
                new TestCase("RunFileTest.controlsGivenAheadNeedTheTickTheyWereGiven",
                        suite::controlsGivenAheadNeedTheTickTheyWereGiven),
                new TestCase("RunFileTest.theLaboratoryOpensOnlyItsOwnRuns", suite::theLaboratoryOpensOnlyItsOwnRuns),
                new TestCase("RunFileTest.whatHasNoLineIsRefusedBeforeWriting", suite::whatHasNoLineIsRefusedBeforeWriting),
                new TestCase("RunFileTest.aLabHeaderIsReadOnlyInTheFormThisBuildWritesIt",
                        suite::aLabHeaderIsReadOnlyInTheFormThisBuildWritesIt),
                new TestCase("RunFileTest.aFileThatCouldNotRunIsRefusedWithItsLine",
                        suite::aFileThatCouldNotRunIsRefusedWithItsLine),
                new TestCase("RunFileTest.aReplayComparesTheEndEventsAndDrawsToo",
                        suite::aReplayComparesTheEndEventsAndDrawsToo),
                new TestCase("RunFileTest.textIsDigestedAsUtf8", suite::textIsDigestedAsUtf8),
                new TestCase("RunFileTest.anotherFieldOrderOrANumberOutOfRangeIsRefusedWithItsLine",
                        suite::anotherFieldOrderOrANumberOutOfRangeIsRefusedWithItsLine)
        );
    }

    /**
     * Three servers, two ticks apart, exact clocks, no loss: a command given at t=0 for t=50, a run to t=60, a crash of
     * n2 given then, and a run to t=100.
     */
    private static RaftCluster tiny() {
        var cluster = new RaftCluster(Topology.fullMesh(3, 2), CONFIG, NetworkConditions.FIXED);
        SimulatedNetwork network = cluster.network();
        network.scheduleInput(new SimTime(50), N1, new ClientCommand("x=1"));
        network.runUntil(new SimTime(60), 100_000);
        network.scheduleCrash(new SimTime(60), N2);
        network.runUntil(new SimTime(100), 100_000);
        return cluster;
    }

    private void aRunIsWrittenAsItsSetupCallsAndTrace() {
        RaftCluster cluster = tiny();
        SimulatedNetwork network = cluster.network();
        RunFile file = RunFile.of("tiny", cluster, BUILD, true);
        List<String> lines = file.format().lines().toList();
        List<String> trace = RunFile.traceOf("tiny", network);
        assertEquals(List.of(
                "# chronos-run/1",
                "name tiny",
                "provenance revision=r1 source=s1 java=25",
                "setup cluster",
                "links n1 -,2,2",
                "links n2 2,-,2",
                "links n3 2,2,-",
                "config timeout=20-40 heartbeat=8",
                "conditions rng=splitmix64 seed=0 jitter=0 loss=0",
                "t=50 command n1 x=1",
                "run t=60",
                "t=60 crash n2",
                "run t=100",
                "end t=100 events=" + network.events(),
                "draws link=0 node=" + network.streamDraws().node() + " clock=0 disk=0",
                "trace lines=" + trace.size() + " sha256=" + RunFile.sha256(RunFile.text(trace))), lines.subList(0, 16));
        // The trace: its header, every event, and the footer with the network's own count of events.
        assertEquals(trace, lines.subList(16, 16 + trace.size()));
        assertEquals("# chronos-trace/4 scenario=tiny nodes=3 links=6 rng=splitmix64 seed=0 jitter=0 loss=0",
                trace.getFirst());
        assertTrue(trace.getLast().startsWith("# horizon t=100 events=" + network.events() + " "));
        assertTrue(trace.contains("t=50 INPUT n1 ClientCommand[command=x=1]"));
        assertTrue(trace.contains("t=60 CRASH n2"));
        // Every draw is an election timeout: no jitter, loss, drift, or disk.
        assertEquals(network.draws(), network.streamDraws().node());
        // The last line is the SHA-256 of everything before it, as sha256sum computes it.
        String text = file.format();
        String body = text.substring(0, text.lastIndexOf("sha256 "));
        assertEquals(List.of("sha256 " + RunFile.sha256(body)), lines.subList(16 + trace.size(), lines.size()));
        // Without the trace, only its count and SHA-256 remain, and the rest of the file is the same.
        List<String> digest = file.withoutTrace().format().lines().toList();
        assertEquals(lines.subList(0, 15), digest.subList(0, 15));
        assertEquals("digest lines=" + trace.size() + " sha256=" + RunFile.sha256(RunFile.text(trace)), digest.get(15));
        assertEquals(17, digest.size());
    }

    private void aFileReadBackReplaysToTheRecordedTrace() {
        RaftCluster cluster = tiny();
        RunFile file = RunFile.of("tiny", cluster, BUILD, true);
        RunFile read = RunFile.parse(file.format());
        assertEquals(file, read);
        // Windows line endings read the same.
        assertEquals(file, RunFile.parse(file.format().replace("\n", "\r\n")));
        RunFile.Replayed replayed = read.replay();
        assertTrue(read.matches(replayed));
        assertEquals(cluster.network().trace(), replayed.cluster().network().trace());
        assertEquals(cluster.network().events(), replayed.cluster().network().events());
        assertEquals(cluster.network().controls(), replayed.cluster().network().controls());
        assertEquals("match: " + file.traceLines() + " trace lines, sha256 " + file.traceDigest(), read.compare(replayed));
        // A file with its digest alone replays to the same SHA-256.
        RunFile digest = RunFile.parse(file.withoutTrace().format());
        assertEquals(Optional.empty(), digest.trace());
        assertTrue(digest.matches(digest.replay()));
        // Writing again gives the same text: nothing in a file depends on when or where it was written.
        assertEquals(file.format(), RunFile.of("tiny", tiny(), BUILD, true).format());
    }

    private void everyControlAndInputHasOneLine() {
        SimTime t5 = new SimTime(5);
        List<Control> controls = List.of(new Control.Crash(t5, N1), new Control.Recover(t5, N1),
                new Control.Partition(t5, List.of(N3, N1)), new Control.Heal(t5), new Control.Clock(t5, N2, 500),
                new Control.Input(t5, N1, new ClientCommand("x = 1")),
                new Control.Input(t5, N1, new TransferLeadership(N2)), new Control.Input(t5, N1, new AutoTransfer()),
                new Control.Input(t5, N1, new AddServer(N4)), new Control.Input(t5, N1, new RemoveServer(N3)),
                new Control.Input(t5, N1, new JointChange(Membership.of(List.of(N2, N4, N3)))),
                new Control.Input(t5, N1, new CatchUp(N4)), new Control.Run(new SimTime(7)));
        assertEquals(List.of("t=5 crash n1", "t=5 recover n1", "t=5 partition n1,n3", "t=5 heal", "t=5 clock n2 500",
                "t=5 command n1 x = 1", "t=5 transfer n1 n2", "t=5 transfer n1 auto", "t=5 add n1 n4",
                "t=5 remove n1 n3", "t=5 joint n1 n2,n3,n4", "t=5 catch-up n1 n4", "run t=7"),
                controls.stream().map(RunFile::line).toList());
        // The laboratory's actions are written with the same words.
        List<LabAction> actions = List.of(new LabAction.Crash(t5, N1), new LabAction.Recover(t5, N1),
                new LabAction.Partition(t5, List.of(N3, N1)), new LabAction.Heal(t5), new LabAction.Clock(t5, N2, 500),
                new LabAction.Command(t5, N1, "x = 1"), new LabAction.Transfer(t5, N1, N2),
                new LabAction.AutoTransfer(t5, N1), new LabAction.AddServer(t5, N1, N4),
                new LabAction.RemoveServer(t5, N1, N3));
        assertEquals(actions.stream().map(LabAction::line).toList(),
                controls.subList(0, 10).stream().map(RunFile::line).toList());
        // Each line reads back as the control it was written from.
        RunFile file = withControls(controls, 7);
        assertEquals(controls, RunFile.parse(file.format()).controls());
    }

    /** A file of four servers with these calls and a placeholder trace, for reading and writing only. */
    private static RunFile withControls(List<Control> controls, long end) {
        RaftCluster cluster = new RaftCluster(Topology.fullMesh(4, 1), CONFIG, NetworkConditions.FIXED);
        List<String> trace = List.of("# chronos-trace/4 scenario=calls nodes=4", "# horizon t=" + end);
        return new RunFile("calls", BUILD, Optional.empty(), cluster.setup(), controls, end, 0,
                new StreamDraws(0, 0, 0, 0), 2, RunFile.sha256(RunFile.text(trace)), Optional.of(trace));
    }

    private void clientsAndEveryOptionAreWrittenAsTheLabWritesThem() {
        RaftConfig every = new RaftConfig(30, 60, 10).withPreVote(true).withCheckQuorum(true).withVoteLease(true)
                .withSnapshotThreshold(8).withSnapshotChunk(4).withSessionTimeout(60).withMaxSessions(3)
                .withLeaseBound(1100).withBatchReads(true).withSnapshotAnchor(true).withDiskDelay(4)
                .withPersistLater(true).withTornWrites(true);
        String text = RunFile.configText(every);
        assertEquals("timeout=30-60 heartbeat=10 prevote=on checkquorum=on leasevote=on snapshot=8 chunk=4 expiry=60"
                + " maxsessions=3 lease=1100 batchreads=on anchor=on disk=4 persist=later torn=on", text);
        // Every option is written with the lab header's key and value, in the lab header's order.
        String header = LabScript.header(new LabSetup(5, 2, every, NetworkConditions.FIXED, 3, ReadMode.READ_INDEX, 1));
        int from = 0;
        for (String token : text.split(" ")) {
            int at = header.indexOf(" " + token, from);
            assertTrue(at >= from);
            from = at;
        }
        assertEquals("rng=splitmix64 seed=4 jitter=2 loss=50 drift=30 bandwidth=5",
                RunFile.conditionsText(new NetworkConditions(4, 2, 50, 30, 5)));

        // A client with every field, and one with the fewest; operations in order after their client.
        ClientPolicy full = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 10, 30).readingAt(N2, ReadMode.SERIALIZABLE)
                .withWindow(4).withSession(new SessionPolicy(20, SessionPolicy.AfterExpiry.REREGISTER, true))
                .withFifo(true).withSeen(true);
        ClientPolicy least = ClientPolicy.of(RaftClient.Mode.AT_MOST_ONCE, 1, 40);
        assertEquals("mode=exactly-once reads=serializable home=n2 window=4 start=10 timeout=30 keepalive=20"
                + " after=reregister retried=on fifo=on seen=on", RunFile.policyText(full));
        assertEquals("mode=at-most-once reads=read-index window=1 start=1 timeout=40", RunFile.policyText(least));
        List<NodeId> servers = List.of(N1, N2, N3);
        var cluster = RaftCluster.withClients(Topology.fullMesh(5, 2), every, new NetworkConditions(4, 2, 50, 30, 5),
                Map.of(N4, new RaftClient(servers, List.of("x=1", "?x"), full),
                        new NodeId(5), new RaftClient(servers, List.of(), least)));
        cluster.network().runUntil(new SimTime(30), 100_000);
        RunFile file = RunFile.of("clients", cluster, BUILD, false);
        List<String> setup = RunFile.setupLines(cluster.setup());
        assertEquals(List.of("client n4 " + RunFile.policyText(full), "operation n4 x=1", "operation n4 ?x",
                "client n5 " + RunFile.policyText(least), "config " + text,
                "conditions rng=splitmix64 seed=4 jitter=2 loss=50 drift=30 bandwidth=5"), setup.subList(5, 11));
        RunFile read = RunFile.parse(file.format());
        assertEquals(cluster.setup(), read.cluster());
        assertTrue(read.matches(read.replay()));
        // The same fields in another order are refused: a setup has one written form.
        String written = file.format();
        String body = written.substring(0, written.lastIndexOf("sha256 "));
        String swapped = body.replace("client n5 mode=at-most-once reads=read-index", "client n5 reads=read-index"
                + " mode=at-most-once");
        assertTrue(assertThrows(IllegalArgumentException.class, () -> RunFile.parse(swapped + "sha256 "
                + RunFile.sha256(swapped) + "\n")).getMessage().contains("the setup is not written as this build writes"
                + " it"));
    }

    private void anythingChangedUnknownOrOutOfPlaceIsRefused() {
        String text = RunFile.of("tiny", tiny(), BUILD, true).format();
        String body = text.substring(0, text.lastIndexOf("sha256 "));
        // One character changed anywhere is refused before anything is read.
        String changed = text.replaceFirst("t=60 crash n2", "t=60 crash n3");
        assertTrue(refusal(changed).contains("the file changed after it was written"));
        assertTrue(refusal(text.substring(0, text.length() - 1)).contains("ends with a line break"));
        assertTrue(refusal(text + "extra\n").contains("expected the file's sha256 last"));
        // Resealed with a correct SHA-256, a line out of form is still refused, with its number.
        assertTrue(refusal(resealed(body.replace("# chronos-run/1", "# chronos-run/2")))
                .contains("Line 1: this build reads chronos-run/1, not chronos-run/2"));
        assertTrue(refusal(resealed(body.replace("heartbeat=8", "heartbeat=8 prevote=off"))).startsWith("Line 8:"));
        assertTrue(refusal(resealed(body.replace("heartbeat=8", "heartbeat=8 color=red")))
                .contains("unexpected or repeated field 'color=red'"));
        assertTrue(refusal(resealed(body.replace("heartbeat=8", "heartbeat=8 persist=first"))).startsWith("Line 8:"));
        assertTrue(refusal(resealed(body.replace("seed=0", "seed=00"))).contains("Line 9: expected 0, not '00'"));
        assertTrue(refusal(resealed(body.replace("rng=splitmix64", "rng=xoshiro")))
                .contains("draws from splitmix64 only"));
        assertTrue(refusal(resealed(body.replace("run t=60\n", "run t=55\nrun t=60\n")))
                .contains("two runs in a row are written as one"));
        assertTrue(refusal(resealed(body.replace("t=60 crash n2", "t=59 crash n2")))
                .contains("Line 12: a control given at t=60 cannot take effect at t=59"));
        assertTrue(refusal(resealed(body.replace("t=60 crash n2", "t=60 crash n2 now")))
                .contains("expected a node like n3"));
        assertTrue(refusal(resealed(body.replace("t=60 crash n2", "t=60 explode n2"))).contains("unknown control explode"));
        assertTrue(refusal(resealed(body.replace("end t=100", "end t=90"))).contains("the run ends at its last run's tick"));
        assertTrue(refusal(resealed(body.replace("links n3 2,2,-", "links n3 2,2,2")))
                .contains("a node has no link to itself"));
        assertTrue(refusal(resealed(body.replace("trace lines=", "trace lines=1"))).startsWith("Line 16:"));
        assertTrue(refusal(resealed(body.replace("setup cluster", "setup lab # chronos-lab/1 nodes=3")))
                .startsWith("Line 4:"));
        assertTrue(refusal(resealed(body.replace("end t=100 events=", "end t=100 t=100 events=")))
                .contains("Line 14: unexpected or repeated field 't=100'"));
        // The trace names the run as the file does.
        assertTrue(refusal(resealed(body.replace("name tiny\n", "name other\n"))).contains("the trace starts with"
                + " # chronos-trace/4 scenario=other"));
        String digest = RunFile.of("tiny", tiny(), BUILD, false).format();
        String digestBody = digest.substring(0, digest.lastIndexOf("sha256 "));
        assertTrue(refusal(resealed(digestBody + "t=0 NOTE\n")).contains("nothing follows the digest"));
        assertTrue(refusal(resealed(body.replace("t=60 crash n2", "t=60 partition n3,n1")))
                .contains("Line 12: the control is not written as this build writes it"));
        // Every provenance field is written, the Java version too (the plan audit's X12).
        assertTrue(refusal(resealed(body.replace(" java=25\n", "\n"))).contains("Line 3: missing java="));
        // The trace's lines are held to the trace's SHA-256 even in a resealed file (the plan audit's X11).
        String edited = body.replace("t=60 CRASH n2\n", "t=60 CRASH n3\n");
        assertTrue(!edited.equals(body) && refusal(resealed(edited)).contains("The trace has "));
    }

    private static String resealed(String body) {
        return body + "sha256 " + RunFile.sha256(body) + "\n";
    }

    private static String refusal(String text) {
        return assertThrows(IllegalArgumentException.class, () -> RunFile.parse(text)).getMessage();
    }

    private void aReplayThatDiffersSaysWhere() {
        RunFile file = RunFile.of("tiny", tiny(), BUILD, true);
        List<String> trace = new ArrayList<>(file.trace().orElseThrow());
        int crash = trace.indexOf("t=60 CRASH n2");
        trace.set(crash, "t=60 CRASH n3");
        var other = new RunFile("tiny", BUILD, Optional.empty(), file.cluster(), file.controls(), file.end(),
                file.events(), file.draws(), trace.size(), RunFile.sha256(RunFile.text(trace)), Optional.of(trace));
        RunFile.Replayed replayed = other.replay();
        assertFalse(other.matches(replayed));
        assertEquals("mismatch at trace line " + (crash + 1) + ": recorded 't=60 CRASH n3', replayed 't=60 CRASH n2'",
                other.compare(replayed));
        RunFile digest = other.withoutTrace();
        assertEquals("mismatch: recorded " + trace.size() + " trace lines with sha256 " + digest.traceDigest()
                + ", replayed " + trace.size() + " with sha256 " + file.traceDigest(), digest.compare(digest.replay()));
        // A replay may not run more events than the recorded run did: one that would, stops. With one event recorded
        // the budget is two, and three servers start at t=0.
        var fewer = new RunFile("tiny", BUILD, Optional.empty(), file.cluster(), file.controls(), file.end(), 1,
                file.draws(), file.traceLines(), file.traceDigest(), Optional.empty());
        RunFile.Replayed stopped = fewer.replay();
        assertEquals(Optional.of("t=0: Event budget exhausted; events remain"), stopped.stopped());
        assertEquals("stopped at t=0: Event budget exhausted; events remain", fewer.compare(stopped));
        assertFalse(fewer.matches(stopped));
        // A replay that stopped never matches, even one whose digest and counts were the recorded ones (no real stop
        // has them: the footer and the network count completed runs only). The builder's probe: with the faithful
        // replay's network the forged stop carries the recorded counts too, so only the stop itself refuses it (RY5).
        RunFile.Replayed faithful = file.replay();
        assertTrue(file.matches(faithful));
        RunFile.Replayed forged = new RunFile.Replayed(faithful.cluster(), file.trace().orElseThrow(), file.traceDigest(),
                Optional.of("t=0: stopped"));
        assertFalse(file.matches(forged));
        assertFalse(file.matches(new RunFile.Replayed(stopped.cluster(), file.trace().orElseThrow(),
                file.traceDigest(), Optional.of("t=0: stopped"))));
        assertTrue(file.matches(new RunFile.Replayed(faithful.cluster(), file.trace().orElseThrow(), file.traceDigest(),
                Optional.empty())));
        // Who wrote it: this build, another, or a build that cannot be compared.
        assertEquals("written by this build", file.writtenBy(new Provenance("r2", "s1", "26")));
        assertEquals("written by another build (sources s1, revision r1)", file.writtenBy(new Provenance("r1", "s2",
                "25")));
        assertEquals("written by a build that cannot be compared (sources s1)", file.writtenBy(new Provenance("r1",
                Provenance.UNKNOWN, "25")));
    }

    /**
     * n1 cut off from t=0, and a heal given at t=0 for t=25, before any run. With seed 0, n1's election timer fires at
     * t=23 and its two vote requests arrive at t=25 (the same three servers cut off without a heal show it:
     * {@code t=25 DROPPED #1 n1->n2 RequestVote[...] partitioned}). Given at t=0, the heal sits ahead of both deliveries
     * in tick 25's queue, so they are delivered; given at t=25 after the run reached it, as the trace's own line would
     * place it, it comes after them, and the partition drops them. The laboratory gives every control at its own tick,
     * so its runs replay the same either way.
     */
    private void controlsGivenAheadNeedTheTickTheyWereGiven() {
        var cluster = new RaftCluster(Topology.fullMesh(3, 2), CONFIG, NetworkConditions.FIXED);
        SimulatedNetwork network = cluster.network();
        network.schedulePartition(SimTime.ZERO, List.of(N1));
        network.scheduleHeal(new SimTime(25));
        network.runUntil(new SimTime(80), 100_000);
        RunFile file = RunFile.parse(RunFile.of("ahead", cluster, BUILD, true).format());
        assertTrue(file.matches(file.replay()));
        RunFile.Replayed atTheirTicks = file.replayAtTheirTicks();
        assertFalse(file.matches(atTheirTicks));
        // The traces agree up to the heal; then the vote requests are delivered in one and dropped in the other.
        List<String> recorded = file.trace().orElseThrow();
        List<String> again = atTheirTicks.trace();
        int first = 0;
        while (recorded.get(first).equals(again.get(first))) {
            first++;
        }
        String vote = " #1 n1->n2 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]";
        assertEquals("t=25 HEAL", recorded.get(first));
        assertEquals("t=25 DELIVERED" + vote, recorded.get(first + 1));
        assertEquals("t=25 DROPPED" + vote + " partitioned", again.get(first));
        assertTrue(recorded.subList(0, first).contains("t=23 TIMER n1 election"));

        // Controls given ahead in another order than their ticks are replayed at their ticks in the order of the ticks.
        var unordered = new RaftCluster(Topology.fullMesh(3, 2), CONFIG, NetworkConditions.FIXED);
        unordered.network().scheduleHeal(new SimTime(30));
        unordered.network().scheduleCrash(new SimTime(10), N3);
        unordered.network().runUntil(new SimTime(40), 100_000);
        RunFile.Replayed sorted = RunFile.of("unordered", unordered, BUILD, false).replayAtTheirTicks();
        assertEquals(Optional.empty(), sorted.stopped());
        assertTrue(sorted.trace().contains("t=10 CRASH n3"));

        LabSession lab = LabSession.replay(LabScript.parse("# chronos-lab/1 nodes=3 latency=2 timeout=20-40"
                + " heartbeat=8 seed=0 jitter=0 loss=0\nt=0 partition n1\nt=25 heal\nt=80 end\n"));
        RunFile labFile = RunFile.parse(RunFile.ofLab("lab", lab, BUILD, true).format());
        assertTrue(labFile.matches(labFile.replay()));
        assertTrue(labFile.matches(labFile.replayAtTheirTicks()));
    }

    private void theLaboratoryOpensOnlyItsOwnRuns() {
        LabScript script = LabScript.parse("# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0"
                + " loss=0 clients=1\nt=0 crash n2\nt=40 command n4 x=1\nt=40 transfer n1 auto\nt=50 transfer n1 n3\n"
                + "t=90 recover n2\n"
                + "t=120 end\n");
        LabSession session = LabSession.replay(script);
        RunFile file = RunFile.parse(RunFile.ofLab(RunFile.labName(script.setup()), session, BUILD, true).format());
        assertEquals("setup lab " + LabScript.header(script.setup()), file.format().lines().toList().get(3));
        assertEquals(script, file.labScript());
        assertEquals(file.traceDigest(), file.labDigest(file.labScript()));
        assertTrue(file.matches(file.replay()));
        // The laboratory's name and trace header, as script FILE prints them.
        assertEquals("lab-script", file.name());

        // A run not written by the laboratory, one with a control given ahead, or one with an input it has no
        // control for, does not open.
        RunFile demo = RunFile.of("tiny", tiny(), BUILD, true);
        assertTrue(assertThrows(IllegalArgumentException.class, demo::labScript).getMessage()
                .contains("was not written by the laboratory"));
        var aheadSession = new LabSession(script.setup());
        aheadSession.cluster().network().scheduleCrash(new SimTime(10), N2);
        aheadSession.advanceTo(new SimTime(20));
        RunFile ahead = RunFile.ofLab("lab-script", aheadSession, BUILD, false);
        assertTrue(assertThrows(IllegalArgumentException.class, ahead::labScript).getMessage()
                .contains("gives 't=10 crash n2' otherwise than the laboratory does"));
        var jointSession = new LabSession(script.setup());
        jointSession.advanceTo(new SimTime(50));
        jointSession.cluster().network().scheduleInput(new SimTime(50), N1, new JointChange(Membership.of(List.of(N1,
                N2))));
        jointSession.advanceTo(new SimTime(60));
        // Two controls given at one tick without a run between them: the laboratory runs each at once.
        var twice = new LabSession(script.setup());
        twice.advanceTo(new SimTime(50));
        twice.cluster().network().scheduleCrash(new SimTime(50), N2);
        twice.cluster().network().scheduleCrash(new SimTime(50), N3);
        twice.advanceTo(new SimTime(60));
        assertTrue(assertThrows(IllegalArgumentException.class, RunFile.ofLab("lab-script", twice, BUILD, false)
                ::labScript).getMessage().contains("gives 't=50 crash n2' otherwise than the laboratory does"));
        RunFile joint = RunFile.ofLab("lab-script", jointSession, BUILD, false);
        assertTrue(assertThrows(IllegalArgumentException.class, joint::labScript).getMessage()
                .contains("The laboratory has no control for t=50 joint n1 n1,n2"));
    }

    /**
     * The plan audit's M2, first check: a resealed lab header must be the one this build writes for the setup it reads.
     * LabScript's own parser takes fields in any order and numbers with a sign or leading zeros; a run file does not.
     */
    private void aLabHeaderIsReadOnlyInTheFormThisBuildWritesIt() {
        LabScript script = LabScript.parse("# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0"
                + " loss=0 disk=4\nt=0 crash n2\nt=30 end\n");
        String text = RunFile.ofLab("lab-script", LabSession.replay(script), BUILD, false).format();
        String body = text.substring(0, text.lastIndexOf("sha256 "));
        String header = "# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 disk=4";
        assertTrue(body.contains("\nsetup lab " + header + "\n"));
        assertTrue(RunFile.parse(text).lab().isPresent());
        for (String variant : List.of(
                "# chronos-lab/1 latency=2 nodes=3 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 disk=4",
                header + " checkquorum=off", header + " persist=first",
                header.replace("seed=0", "seed=000"), header.replace("latency=2", "latency=+2"))) {
            String changed = body.replace("setup lab " + header + "\n", "setup lab " + variant + "\n");
            assertTrue(!changed.equals(body));
            // Each reads as the same lab setup through LabScript's parser, and each is refused here.
            assertEquals(LabScript.parseHeader(header), LabScript.parseHeader(variant));
            assertTrue(refusal(resealed(changed)).startsWith("Line 4: the lab header is not written as this build"
                    + " writes it"));
        }
    }

    /**
     * The plan audit's M2, second check: a resealed file that reads but could not run is refused with its line, never
     * replayed into a stop or a failure: a control on a node the setup does not have, a partition with no other side, a
     * setup with no member left, and a client whose home is not a server. A setup is refused at its last line.
     */
    private void aFileThatCouldNotRunIsRefusedWithItsLine() {
        String text = RunFile.of("tiny", tiny(), BUILD, false).format();
        String body = text.substring(0, text.lastIndexOf("sha256 "));
        assertTrue(refusal(resealed(body.replace("t=60 crash n2", "t=60 crash n9"))).startsWith("Line 12: the setup has no"
                + " node n9"));
        assertTrue(refusal(resealed(body.replace("t=50 command n1 x=1", "t=50 command n7 x=1")))
                .startsWith("Line 10: the setup has no node n7"));
        assertTrue(refusal(resealed(body.replace("t=60 crash n2", "t=60 partition n1,n2,n3")))
                .startsWith("Line 12: a partition must leave a node on the other side"));
        assertTrue(refusal(resealed(body.replace("links n3 2,2,-\n", "links n3 2,2,-\nspares n1,n2,n3\n")))
                .startsWith("Line 10: the setup does not build a cluster: At least one server must be an initial"
                        + " member"));
        // A client with a home that is not a server.
        List<NodeId> servers = List.of(N1, N2, N3);
        ClientPolicy reader = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 10, 30).readingAt(N2, ReadMode.FOLLOWER);
        var cluster = RaftCluster.withClients(Topology.fullMesh(4, 2), CONFIG, NetworkConditions.FIXED,
                Map.of(N4, new RaftClient(servers, List.of("?x"), reader)));
        cluster.network().runUntil(new SimTime(40), 100_000);
        String clients = RunFile.of("clients", cluster, BUILD, false).format();
        String clientsBody = clients.substring(0, clients.lastIndexOf("sha256 "));
        assertTrue(clientsBody.contains(" home=n2 "));
        assertTrue(RunFile.parse(clients).matches(RunFile.parse(clients).replay()));
        // Refused at the setup's last line, its conditions (line 12, after four links lines, the client and its
        // operation, and the configuration).
        assertTrue(refusal(resealed(clientsBody.replace(" home=n2 ", " home=n4 "))).startsWith("Line 12: the setup does"
                + " not build a cluster: Home n4 is not one of the servers"));
    }

    /**
     * The build audit's B28-m1: a resealed file whose provenance, end, draws, or digest line has its fields in another
     * order, or a lone carriage return for a line break, is refused at that line (the reader read the values, but this
     * build writes them in one form), and so is a number too large for its field (a loss, a clock rate, a line count),
     * with its line, not with an {@link ArithmeticException}.
     */
    private void anotherFieldOrderOrANumberOutOfRangeIsRefusedWithItsLine() {
        RaftCluster cluster = tiny();
        String text = RunFile.of("tiny", cluster, BUILD, false).format();
        String body = text.substring(0, text.lastIndexOf("sha256 "));
        long node = cluster.network().streamDraws().node();
        long events = cluster.network().events();
        assertTrue(refusal(resealed(body.replace("provenance revision=r1 source=s1 java=25",
                "provenance java=25 source=s1 revision=r1"))).startsWith("Line 3: not written as this build writes it"));
        assertTrue(refusal(resealed(body.replace("end t=100 events=" + events, "end events=" + events + " t=100")))
                .startsWith("Line 14: not written as this build writes it"));
        assertTrue(refusal(resealed(body.replace("draws link=0 node=" + node + " clock=0 disk=0",
                "draws disk=0 clock=0 node=" + node + " link=0"))).startsWith("Line 15: not written as this build"));
        String digest = body.lines().filter(line -> line.startsWith("digest ")).findFirst().orElseThrow();
        String[] fields = digest.substring("digest ".length()).split(" ");
        assertTrue(refusal(resealed(body.replace(digest, "digest " + fields[1] + " " + fields[0])))
                .startsWith("Line 16: not written as this build writes it"));
        // A lone carriage return read as a line break.
        assertTrue(refusal(resealed(body.replace("x=1\nrun t=60\n", "x=1\rrun t=60\n")))
                .startsWith("Line 10: not written as this build writes it"));
        for (String big : List.of("2147483648", "9999999999", "9223372036854775807")) {
            assertTrue(refusal(resealed(body.replace(" loss=0", " loss=" + big)))
                    .startsWith("Line 9: a number out of its field's range"));
            assertTrue(refusal(resealed(body.replace("t=60 crash n2", "t=60 clock n2 " + big)))
                    .startsWith("Line 12: a number out of its field's range"));
            assertTrue(refusal(resealed(body.replace(fields[0], "lines=" + big)))
                    .startsWith("Line 16: a number out of its field's range"));
        }
    }

    /**
     * The plan audit's M2, third check: a replay compares the file's end, events, and draws by domain with the replayed
     * network's, not only the trace (whose footer has the totals): a resealed file that moves a draw from one domain to
     * another, or counts more events, replays to a mismatch that names them.
     */
    private void aReplayComparesTheEndEventsAndDrawsToo() {
        RaftCluster cluster = tiny();
        SimulatedNetwork network = cluster.network();
        String text = RunFile.of("tiny", cluster, BUILD, false).format();
        String body = text.substring(0, text.lastIndexOf("sha256 "));
        long node = network.streamDraws().node();
        String drawsLine = "draws link=0 node=" + node + " clock=0 disk=0";
        assertTrue(body.contains("\n" + drawsLine + "\n"));
        RunFile moved = RunFile.parse(resealed(body.replace(drawsLine, "draws link=1 node=" + (node - 1)
                + " clock=0 disk=0")));
        RunFile.Replayed replayed = moved.replay();
        assertEquals(moved.traceDigest(), replayed.digest());
        assertFalse(moved.matches(replayed));
        assertEquals("mismatch: recorded draws link=1 node=" + (node - 1) + " clock=0 disk=0, replayed " + drawsLine,
                moved.compare(replayed));
        String endLine = "end t=100 events=" + network.events();
        RunFile more = RunFile.parse(resealed(body.replace(endLine, "end t=100 events=" + (network.events() + 1))));
        RunFile.Replayed again = more.replay();
        assertFalse(more.matches(again));
        assertEquals("mismatch: recorded end t=100 events=" + (network.events() + 1) + ", replayed t=100 events="
                + network.events(), more.compare(again));
        // The file as written matches.
        RunFile written = RunFile.parse(text);
        assertTrue(written.matches(written.replay()));
    }

    /**
     * The plan audit's X8: a command with a character outside ASCII is written in UTF-8, and both SHA-256 values are of
     * the UTF-8 bytes, as {@code sha256sum} computes them.
     */
    private void textIsDigestedAsUtf8() {
        var cluster = new RaftCluster(Topology.fullMesh(3, 2), CONFIG, NetworkConditions.FIXED);
        cluster.network().scheduleInput(new SimTime(50), N1, new ClientCommand("x=\u00e9"));
        cluster.network().runUntil(new SimTime(70), 100_000);
        RunFile file = RunFile.of("accent", cluster, BUILD, true);
        String text = file.format();
        assertTrue(text.contains("t=50 command n1 x=\u00e9\n"));
        String body = text.substring(0, text.lastIndexOf("sha256 "));
        assertEquals("sha256 " + independentSha256(body.getBytes(StandardCharsets.UTF_8)) + "\n",
                text.substring(body.length()));
        String trace = RunFile.text(file.trace().orElseThrow());
        assertTrue(trace.contains("ClientCommand[command=x=\u00e9]"));
        assertEquals(independentSha256(trace.getBytes(StandardCharsets.UTF_8)), file.traceDigest());
        RunFile read = RunFile.parse(text);
        assertEquals(file, read);
        assertTrue(read.matches(read.replay()));
    }

    private static String independentSha256(byte[] bytes) {
        try {
            return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes));
        } catch (NoSuchAlgorithmException impossible) {
            throw new IllegalStateException(impossible);
        }
    }

    private record Unknown() implements MessageBody {}

    private void whatHasNoLineIsRefusedBeforeWriting() {
        var cluster = new RaftCluster(Topology.fullMesh(3, 2), CONFIG, NetworkConditions.FIXED);
        cluster.network().scheduleInput(new SimTime(5), N1, new Unknown());
        assertTrue(assertThrows(IllegalArgumentException.class, () -> RunFile.of("x", cluster, BUILD, true))
                .getMessage().contains("A run file has no line for the input Unknown[]"));
        var broken = new RaftCluster(Topology.fullMesh(3, 2), CONFIG, NetworkConditions.FIXED);
        broken.network().scheduleInput(new SimTime(5), N1, new ClientCommand("x=1\ny=2"));
        assertThrows(IllegalArgumentException.class, () -> RunFile.of("x", broken, BUILD, true));
        // A run that stopped inside a tick has no file.
        var stopped = new RaftCluster(Topology.fullMesh(3, 2), CONFIG, NetworkConditions.FIXED);
        assertThrows(IllegalStateException.class, () -> stopped.network().runUntil(new SimTime(10), 1));
        assertThrows(IllegalStateException.class, () -> RunFile.of("x", stopped, BUILD, true));
        // A name is one line of text.
        assertThrows(IllegalArgumentException.class, () -> RunFile.of(" x", tiny(), BUILD, true));
        // A setup's clients must be the setup the cluster was built with.
        ClusterSetup setup = tiny().setup();
        assertEquals(List.of(N1, N2, N3), setup.servers());
    }
}
