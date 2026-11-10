package chronos.app;

import chronos.consensus.ReadMode;
import chronos.network.NetworkConditions;
import chronos.visualization.LabSetup;
import java.awt.GraphicsEnvironment;
import java.io.ByteArrayOutputStream;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The command line is validated before any demo runs. */
public final class CommandLineTest {
    private static final String FIXTURE_SCRIPT = "src/test/fixtures/lab-session.script";

    public static List<TestCase> cases() {
        var suite = new CommandLineTest();
        return List.of(
                new TestCase("CommandLineTest.validDemosAreSelectedWithoutRunning", suite::validDemosAreSelectedWithoutRunning),
                new TestCase("CommandLineTest.invalidCommandLinesAreRejected", suite::invalidCommandLinesAreRejected),
                new TestCase("CommandLineTest.fifoOrderIsAnOptionOfThePipelineDemoAndTheLab", suite::fifoOrderIsAnOptionOfThePipelineDemoAndTheLab),
                new TestCase("CommandLineTest.driftAndTheFaultsClocksAreCheckedBeforeAnythingRuns", suite::driftAndTheFaultsClocksAreCheckedBeforeAnythingRuns)
        );
    }

    private void validDemosAreSelectedWithoutRunning() {
        assertTrue(ChronosApplication.select("flood", List.of("seed=1")) != null);
        assertTrue(ChronosApplication.select("raft", List.of()) != null);
        assertTrue(ChronosApplication.select("replicate", List.of("loss=100")) != null);
        assertTrue(ChronosApplication.select("partition", List.of("majority-leader", "seed=4")) != null);
        assertTrue(ChronosApplication.select("partition", List.of("majority-leader", "prevote=on")) != null);
        assertTrue(ChronosApplication.select("raft", List.of("prevote=off", "seed=2")) != null);
        assertTrue(ChronosApplication.select("stale-leader", List.of()) != null);
        assertTrue(ChronosApplication.select("stale-leader", List.of("checkquorum=on", "prevote=on", "loss=50")) != null);
        assertTrue(ChronosApplication.select("partition", List.of("minority-leader", "checkquorum=on")) != null);
        assertTrue(ChronosApplication.select("client", List.of("exactly-once")) != null);
        assertTrue(ChronosApplication.select("client", List.of("at-most-once", "prevote=on", "loss=100", "seed=2")) != null);
        assertTrue(ChronosApplication.select("stale-read", List.of("local")) != null);
        assertTrue(ChronosApplication.select("stale-read", List.of("read-index", "checkquorum=on", "jitter=1")) != null);
        assertTrue(ChronosApplication.select("handover", List.of("transfer")) != null);
        assertTrue(ChronosApplication.select("handover", List.of("lost-target", "prevote=on", "loss=100")) != null);
        assertTrue(ChronosApplication.select("handover", List.of("auto", "leasevote=on")) != null);
        assertTrue(ChronosApplication.select("handover", List.of("down-auto", "jitter=1")) != null);
        // prevote=on|off sets only PreVote; the rest are network conditions, as before.
        var options = ChronosApplication.raftOptions(List.of("seed=3", "prevote=on", "loss=50"));
        assertEquals(RaftScenario.CONFIG.withPreVote(true), options.config());
        assertEquals(new NetworkConditions(3, 0, 50), options.conditions());
        assertEquals(RaftScenario.CONFIG, ChronosApplication.raftOptions(List.of()).config());
        assertEquals(RaftScenario.CONFIG, ChronosApplication.raftOptions(List.of("prevote=on", "prevote=off")).config());
        // checkquorum=on|off sets only CheckQuorum, in any order with PreVote.
        assertEquals(RaftScenario.CONFIG.withCheckQuorum(true),
                ChronosApplication.raftOptions(List.of("checkquorum=on", "seed=3")).config());
        assertEquals(RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true),
                ChronosApplication.raftOptions(List.of("checkquorum=on", "prevote=on")).config());
        assertEquals(RaftScenario.CONFIG.withPreVote(true),
                ChronosApplication.raftOptions(List.of("prevote=on", "checkquorum=on", "checkquorum=off")).config());
        // The lab window gets the same setting (built here so it can be checked without a display).
        assertEquals(LabSetup.DEFAULT.with(new NetworkConditions(3, 0, 50)).withPreVote(true), ChronosApplication.labSetup(options));
        assertEquals(LabSetup.DEFAULT, ChronosApplication.labSetup(ChronosApplication.raftOptions(List.of())));
        assertEquals(LabSetup.DEFAULT.withCheckQuorum(true),
                ChronosApplication.labSetup(ChronosApplication.raftOptions(List.of("checkquorum=on"))));
        // ADR-0020: snapshot=N sets the threshold of the Raft demos and the lab; the catch-up demo takes it too.
        assertEquals(RaftScenario.CONFIG.withPreVote(true).withSnapshotThreshold(8),
                ChronosApplication.raftOptions(List.of("snapshot=8", "prevote=on", "seed=4")).config());
        assertEquals(LabSetup.DEFAULT.withSnapshotThreshold(8).with(new NetworkConditions(4, 0, 0)),
                ChronosApplication.labSetup(ChronosApplication.raftOptions(List.of("snapshot=8", "seed=4"))));
        assertTrue(ChronosApplication.select("catch-up", List.of("snapshot=8", "checkquorum=on", "loss=100")) != null);
        assertTrue(ChronosApplication.select("client", List.of("exactly-once", "snapshot=1")) != null);
        // ADR-0021: leasevote=on|off sets only the vote lease, for the Raft demos and the lab; the membership demo
        // takes a variant first.
        assertEquals(RaftScenario.CONFIG.withVoteLease(true).withCheckQuorum(true),
                ChronosApplication.raftOptions(List.of("leasevote=on", "checkquorum=on")).config());
        assertEquals(RaftScenario.CONFIG, ChronosApplication.raftOptions(List.of("leasevote=on", "leasevote=off")).config());
        assertEquals(LabSetup.DEFAULT.withVoteLease(true),
                ChronosApplication.labSetup(ChronosApplication.raftOptions(List.of("leasevote=on"))));
        for (String variant : List.of("add", "remove", "remove-leader")) {
            assertTrue(ChronosApplication.select("membership", List.of(variant, "leasevote=on", "snapshot=4")) != null);
        }
        // ADR-0022: the lab takes clients, their read mode, and their window; a read mode or a window needs clients.
        assertEquals(LabSetup.DEFAULT.with(new chronos.network.NetworkConditions(3, 0, 0)).withClients(2, ReadMode.FOLLOWER, 2),
                ChronosApplication.labOptions(List.of("clients=2", "reads=follower", "window=2", "seed=3")));
        assertEquals(LabSetup.DEFAULT.withCheckQuorum(true), ChronosApplication.labOptions(List.of("checkquorum=on")));
        // ADR-0026: spares, with or without clients.
        assertEquals(LabSetup.DEFAULT.withSpares(1), ChronosApplication.labOptions(List.of("spares=1")));
        assertEquals(LabSetup.DEFAULT.withSpares(2).withClients(1, ReadMode.READ_INDEX, 1),
                ChronosApplication.labOptions(List.of("clients=1", "spares=2")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.labOptions(List.of("spares=-1")));
        for (List<String> bad : List.of(List.of("reads=follower"), List.of("window=2"), List.of("clients=two"),
                List.of("clients=1", "reads=sideways"))) {
            assertThrows(IllegalArgumentException.class, () -> ChronosApplication.labOptions(bad));
        }
        // ADR-0022: the pipeline demo takes a window first, any whole number from 1; the readers demo a mode, read-index
        // or follower, and the stale-read demo still only its two modes at the leader.
        for (String window : List.of("1", "3", "8")) {
            assertTrue(ChronosApplication.select("pipeline", List.of(window, "jitter=2", "prevote=on")) != null);
        }
        for (String mode : List.of("read-index", "follower")) {
            assertTrue(ChronosApplication.select("readers", List.of(mode, "checkquorum=on")) != null);
        }
        // ADR-0023: expiry=T sets the session timeout of any Raft demo; the sessions demo takes a policy first, and
        // its timeout is 60 unless named, 0 included.
        assertEquals(RaftScenario.CONFIG.withPreVote(true).withSessionTimeout(30),
                ChronosApplication.raftOptions(List.of("expiry=30", "prevote=on")).config());
        assertEquals(RaftScenario.CONFIG.withSessionTimeout(SessionsScenario.EXPIRY),
                ChronosApplication.sessionsOptions(List.of("seed=2")).config());
        assertEquals(RaftScenario.CONFIG, ChronosApplication.sessionsOptions(List.of("expiry=0")).config());
        assertEquals(new NetworkConditions(2, 0, 0), ChronosApplication.sessionsOptions(List.of("seed=2")).conditions());
        for (String policy : List.of("stop", "reregister")) {
            assertTrue(ChronosApplication.select("sessions", List.of(policy, "expiry=150", "loss=100")) != null);
        }
        assertTrue(ChronosApplication.select("client", List.of("exactly-once", "expiry=40")) != null);
        // ADR-0030: the sessions demo takes retried=on|off; maxsessions=N bounds registered sessions, so it is taken
        // only where clients register: by the sessions demo, with or without a timeout. The other demos refuse it.
        assertTrue(ChronosApplication.select("sessions", List.of("stop", "retried=on")) != null);
        assertEquals("Expected retried=on or retried=off but got retried=yes", assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("sessions", List.of("stop", "retried=yes"))).getMessage());
        assertEquals(RaftScenario.CONFIG.withMaxSessions(4),
                ChronosApplication.sessionsOptions(List.of("maxsessions=4", "expiry=0")).config());
        assertEquals(RaftScenario.CONFIG.withSessionTimeout(SessionsScenario.EXPIRY).withMaxSessions(4),
                ChronosApplication.sessionsOptions(List.of("maxsessions=4")).config());
        assertTrue(ChronosApplication.select("sessions", List.of("stop", "retried=on", "maxsessions=4", "expiry=0")) != null);
        assertEquals("maxsessions=2 bounds registered sessions (ADR-0030), and this demo's clients do not register: only"
                + " the sessions demo's do, and lab clients with expiry=T", assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("pipeline", List.of("4", "expiry=40", "maxsessions=2"))).getMessage());
        for (String demo : List.of("raft", "replicate", "stale-leader")) {
            assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select(demo, List.of("maxsessions=2")));
        }
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("drift", List.of("lease", "100",
                "maxsessions=2")));
        // The lab takes it with clients and a timeout, whatever the order, since lab clients register only with one.
        assertEquals(LabSetup.DEFAULT.withClients(2, ReadMode.READ_INDEX, 1).withSessionTimeout(40).withMaxSessions(1),
                ChronosApplication.labOptions(List.of("maxsessions=1", "expiry=40", "clients=2")));
        String labRefusal = "maxsessions=2 needs clients and expiry=T in the lab: only lab clients register, and only with a"
                + " session timeout (ADR-0023, ADR-0030)";
        assertEquals(labRefusal, assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.labOptions(List.of("maxsessions=2", "clients=2"))).getMessage());
        assertEquals(labRefusal, assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.labOptions(List.of("maxsessions=2", "expiry=40"))).getMessage());
        // ADR-0024: lease=B needs a vote rule, named before or after it; the drift demo turns the vote lease on and
        // defaults to its bound, and takes a read mode and a rate first.
        assertEquals(RaftScenario.CONFIG.withVoteLease(true).withLeaseBound(1200),
                ChronosApplication.raftOptions(List.of("lease=1200", "leasevote=on")).config());
        assertEquals(RaftScenario.CONFIG.withVoteLease(true).withLeaseBound(DriftScenario.BOUND),
                ChronosApplication.driftOptions(List.of("seed=2")).config());
        assertEquals(RaftScenario.CONFIG.withPreVote(true).withLeaseBound(1500),
                ChronosApplication.driftOptions(List.of("lease=1500", "prevote=on")).config());
        for (String mode : List.of("lease", "read-index")) {
            assertTrue(ChronosApplication.select("drift", List.of(mode, "100", "jitter=1")) != null);
        }
        assertTrue(ChronosApplication.select("raft", List.of("prevote=on", "lease=1100")) != null);
        assertEquals(LabSetup.DEFAULT.withVoteLease(true).withLeaseBound(1100).withClients(1, ReadMode.LEASE, 1),
                ChronosApplication.labOptions(List.of("lease=1100", "leasevote=on", "clients=1", "reads=lease")));
        assertEquals(LabSetup.DEFAULT.withClients(2, ReadMode.READ_INDEX, 1).withSessionTimeout(40),
                ChronosApplication.labOptions(List.of("expiry=40", "clients=2")));
        // ADR-0027: batchreads=on|off for every Raft demo; the lease bound, applied last, keeps it.
        assertTrue(ChronosApplication.select("readers", List.of("read-index", "batchreads=on")) != null);
        assertEquals(RaftScenario.CONFIG.withPreVote(true).withLeaseBound(1100).withBatchReads(true),
                ChronosApplication.raftOptions(List.of("batchreads=on", "lease=1100", "prevote=on")).config());
        assertEquals(RaftScenario.CONFIG, ChronosApplication.raftOptions(List.of("batchreads=on", "batchreads=off")).config());
        assertEquals(RaftScenario.CONFIG.withVoteLease(true).withLeaseBound(DriftScenario.BOUND).withBatchReads(true),
                ChronosApplication.driftOptions(List.of("batchreads=on")).config());
        assertEquals(LabSetup.DEFAULT.withBatchReads(true).withClients(2, ReadMode.READ_INDEX, 1),
                ChronosApplication.labOptions(List.of("batchreads=on", "clients=2")));
        assertEquals(LabSetup.DEFAULT, ChronosApplication.labOptions(List.of("batchreads=off")));
        assertTrue(ChronosApplication.select("ordering", List.of()) != null);
        assertTrue(ChronosApplication.select("script", List.of(FIXTURE_SCRIPT)) != null);
        assertTrue(ChronosApplication.select("render", List.of(FIXTURE_SCRIPT, "build/lab.png")) != null);
        // ADR-0037: the time axis of a script, and the axis check of a plan of scripts, with or without a directory.
        assertTrue(ChronosApplication.select("axis", List.of(FIXTURE_SCRIPT)) != null);
        assertTrue(ChronosApplication.select("axis-check", List.of("src/test/fixtures/axis-check.plan")) != null);
        assertTrue(ChronosApplication.select("axis-check", List.of("src/test/fixtures/axis-check.plan", "build/axis")) != null);
        assertTrue(ChronosApplication.select("experiment", List.of("src/test/fixtures/experiment-smoke.plan")) != null);
        assertTrue(ChronosApplication.select("timeline", List.of("src/test/fixtures/experiment-smoke.plan")) != null);
        assertTrue(ChronosApplication.select("report", List.of("src/test/fixtures/experiment-smoke.plan", "build/report")) != null);
    }

    private void invalidCommandLinesAreRejected() {
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("gossip", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("partition", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("partition", List.of("seed=1")));
        assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("partition", List.of("minority-leader", "seed=x")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("replicate", List.of("minority-leader")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("client", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("client", List.of("seed=1")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("client", List.of("exactly-once", "mode=x")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("stale-read", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("stale-read", List.of("linearizable")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("stale-read", List.of("local", "mode=x")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("handover", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("handover", List.of("reboot")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("handover", List.of("crash", "target=n3")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("ordering", List.of("seed=1")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("script", List.of()));
        assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("script", List.of(FIXTURE_SCRIPT, FIXTURE_SCRIPT)));
        assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("script", List.of("src/test/fixtures/no-such.script")));
        // A malformed script is invalid input, reported before anything runs.
        assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("script", List.of("src/test/fixtures/flood-once.trace")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("render", List.of(FIXTURE_SCRIPT)));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("axis", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("axis", List.of(FIXTURE_SCRIPT, FIXTURE_SCRIPT)));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("axis-check", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("axis-check",
                List.of("src/test/fixtures/axis-check.plan", "a", "b")));
        // A plan of demos is refused before it runs.
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("axis-check",
                List.of("src/test/fixtures/experiment-smoke.plan")));
        assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("render", List.of(FIXTURE_SCRIPT, "build/lab.txt")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("lab", List.of("speed=2")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("raft", List.of("prevote=yes")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("lab", List.of("prevote=")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("catch-up", List.of("snapshot=-1")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("raft", List.of("snapshot=all")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("flood", List.of("snapshot=8")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("catch-up", List.of("transfer")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("membership", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("membership", List.of("swap")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("membership", List.of("leasevote=on")));
        assertEquals("Expected leasevote=on or leasevote=off but got leasevote=1", assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("membership", List.of("add", "leasevote=1"))).getMessage());
        for (List<String> bad : List.of(List.<String>of(), List.of("0"), List.of("four"), List.of("seed=1"))) {
            assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("pipeline", bad));
        }
        for (List<String> bad : List.of(List.<String>of(), List.of("local"), List.of("leader"))) {
            assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("readers", bad));
        }
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("stale-read", List.of("follower")));
        for (List<String> bad : List.of(List.<String>of(), List.of("crash"), List.of("expiry=60"), List.of("stop", "expiry=-1"),
                List.of("stop", "expiry=soon"), List.of("reregister", "policy=stop"))) {
            assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("sessions", bad));
        }
        for (List<String> bad : List.of(List.<String>of(), List.of("lease"), List.of("local", "100"), List.of("follower", "100"),
                List.of("lease", "0"), List.of("lease", "4001"), List.of("lease", "slow"), List.of("lease", "100", "lease=900"))) {
            assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("drift", bad));
        }
        assertEquals("A lease needs the vote lease or PreVote (ADR-0024)", assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("raft", List.of("lease=1100"))).getMessage());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("flood", List.of("expiry=60")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("flood", List.of("leasevote=on")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("flood", List.of("batchreads=on")));
        assertEquals("Expected batchreads=on or batchreads=off but got batchreads=maybe", assertThrows(
                IllegalArgumentException.class, () -> ChronosApplication.select("readers", List.of("follower",
                        "batchreads=maybe"))).getMessage());
        var invalid = assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("stale-leader", List.of("checkquorum=yes")));
        assertEquals("Expected checkquorum=on or checkquorum=off but got checkquorum=yes", invalid.getMessage());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("stale-leader", List.of("minority-leader")));
        // The flood demo has no Raft, so PreVote is an unknown option there.
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("flood", List.of("prevote=on")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("flood", List.of("checkquorum=on")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("experiment", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("timeline", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("timeline",
                List.of("src/test/fixtures/experiment-smoke.plan", "extra")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("timeline", List.of(FIXTURE_SCRIPT)));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("experiment",
                List.of("src/test/fixtures/experiment-smoke.plan", "extra")));
        assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("experiment", List.of(FIXTURE_SCRIPT)));
        assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("report", List.of("src/test/fixtures/experiment-smoke.plan")));
        // Without a display the window cannot open; with one, lab is selected (and not run here).
        if (GraphicsEnvironment.isHeadless()) {
            assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("lab", List.of()));
        } else {
            assertTrue(ChronosApplication.select("lab", List.of("seed=3")) != null);
        }
    }

    private void fifoOrderIsAnOptionOfThePipelineDemoAndTheLab() {
        // ADR-0028: fifo=on|off is the pipeline client's option, after the window, among the Raft demo options.
        assertTrue(ChronosApplication.select("pipeline", List.of("4", "fifo=on")) != null);
        assertTrue(ChronosApplication.select("pipeline", List.of("4", "seed=1", "fifo=off", "jitter=2", "prevote=on")) != null);
        assertEquals("Expected fifo=on or fifo=off but got fifo=maybe", assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("pipeline", List.of("4", "fifo=maybe"))).getMessage());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("pipeline", List.of("fifo=on")));
        // It is a client option, not a server one: the other Raft demos do not know it.
        assertEquals("Unknown option fifo", assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("raft", List.of("fifo=on"))).getMessage());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("readers", List.of("follower", "fifo=on")));
        // The lab's clients take it; it needs clients.
        assertEquals(LabSetup.DEFAULT.withClients(2, ReadMode.READ_INDEX, 4).withFifo(true),
                ChronosApplication.labOptions(List.of("clients=2", "window=4", "fifo=on")));
        assertEquals(LabSetup.DEFAULT.withClients(2, ReadMode.READ_INDEX, 4),
                ChronosApplication.labOptions(List.of("fifo=off", "clients=2", "window=4")));
        assertEquals(LabSetup.DEFAULT, ChronosApplication.labOptions(List.of("fifo=off")));
        assertEquals("FIFO order needs clients (ADR-0028)", assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.labOptions(List.of("fifo=on"))).getMessage());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.labOptions(List.of("clients=1", "fifo=yes")));
    }

    /** The last line the drift demo prints with {@code options}, run as the command line would run it. */
    private static String lastLine(List<String> options) {
        var captured = new ByteArrayOutputStream();
        PrintStream original = System.out;
        System.setOut(new PrintStream(captured, true, StandardCharsets.UTF_8));
        try {
            ChronosApplication.select("drift", options).run();
        } finally {
            System.setOut(original);
        }
        return captured.toString(StandardCharsets.UTF_8).lines().toList().getLast();
    }

    private void driftAndTheFaultsClocksAreCheckedBeforeAnythingRuns() {
        // ADR-0029: drift=D for every demo but flood and for the lab; the drift demo's clock=leader|followers.
        assertEquals(new NetworkConditions(0, 0, 0, 47), ChronosApplication.raftOptions(List.of("drift=47")).conditions());
        assertEquals(new NetworkConditions(2, 1, 0, 300),
                ChronosApplication.driftOptions(List.of("seed=2", "drift=300", "jitter=1")).conditions());
        assertEquals(new NetworkConditions(0, 0, 0, 300), ChronosApplication.labOptions(List.of("drift=300")).conditions());
        // Given twice, the last value wins, as for every option.
        assertEquals(new NetworkConditions(0, 0, 0, 47),
                ChronosApplication.raftOptions(List.of("drift=300", "drift=47")).conditions());
        assertTrue(ChronosApplication.select("raft", List.of("drift=300")) != null);
        assertTrue(ChronosApplication.select("drift", List.of("lease", "4000", "clock=followers")) != null);
        assertTrue(ChronosApplication.select("drift", List.of("read-index", "250", "clock=leader", "drift=900")) != null);
        // Given twice, the last clock= wins: the leader's clock, as without the option, or the followers'.
        assertEquals(lastLine(List.of("lease", "100")), lastLine(List.of("lease", "100", "clock=followers", "clock=leader")));
        assertTrue(lastLine(List.of("lease", "100", "clock=leader", "clock=followers"))
                .startsWith("# drift reads=lease clock=followers rate=100 "));
        assertTrue(ChronosApplication.select("flood", List.of("drift=0")) != null);
        assertEquals("The flood demo has no clocks to drift; drift=PER_MILLE is for the Raft demos and lab",
                assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("flood", List.of("drift=300")))
                        .getMessage());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("raft", List.of("drift=1000")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("raft", List.of("drift=-1")));
        for (String clock : List.of("clock=both", "clock=", "clock=LEADER")) {
            assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("drift", List.of("lease", "100", clock)));
        }
        // clock= belongs to the drift demo only.
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("raft", List.of("clock=followers")));
        // The fault scales a drawn rate: a rate the drift could push beyond 4000 is refused here, with its message and
        // the usage, not while the demo runs. 4000 * 1001 / 1000 = 4004; 3100 * 1300 / 1000 = 4030.
        assertEquals("A rate of 4000 under drift 1 could run a clock at 4004 per thousand, beyond 1 to 4000",
                assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("drift",
                        List.of("lease", "4000", "clock=followers", "drift=1"))).getMessage());
        assertEquals("A rate of 3100 under drift 300 could run a clock at 4030 per thousand, beyond 1 to 4000",
                assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("drift",
                        List.of("lease", "3100", "drift=300"))).getMessage());
        // A rate outside 1 to 4000 is refused as such, before the drift is looked at (the v1.18 probe: D11).
        for (String rate : List.of("0", "4001")) {
            assertEquals("A clock rate is 1 to 4000 per thousand, not " + rate,
                    assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("drift",
                            List.of("lease", rate))).getMessage());
        }
    }
}
