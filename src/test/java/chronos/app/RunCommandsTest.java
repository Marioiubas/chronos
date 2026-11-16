package chronos.app;

import chronos.consensus.ClientCommand;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.ExperimentPlan;
import chronos.experiment.ResultTable;
import chronos.network.Control;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.testing.TestSupport.TestCase;
import chronos.ui.LabController;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Optional;
import java.util.OptionalLong;
import java.util.stream.Stream;
import static chronos.testing.TestSupport.*;

/** ADR-0039: record, replay, and replay-check on the command line's paths, with files under {@code build/}. */
public final class RunCommandsTest {
    private static final Path DIR = Path.of("build", "run-commands-test");
    private static final Path SCRIPT = Path.of("src/test/fixtures/lab-session.script");
    private static final Path SMOKE = Path.of("src/test/fixtures/experiment-smoke.plan");
    private static final Provenance TESTS = new Provenance(Provenance.UNKNOWN, Provenance.UNKNOWN, "25");
    private static final Optional<RunCommands.Trace> FULL = Optional.of(RunCommands.Trace.FULL);
    private static final Optional<RunCommands.Trace> DIGEST = Optional.of(RunCommands.Trace.DIGEST);

    public static List<TestCase> cases() {
        var suite = new RunCommandsTest();
        return List.of(
                new TestCase("RunCommandsTest.aRecordedScriptReplaysAsScriptPrintsIt",
                        suite::aRecordedScriptReplaysAsScriptPrintsIt),
                new TestCase("RunCommandsTest.aPlansRunsAreRecordedOneFileEachAndReplayedTogether",
                        suite::aPlansRunsAreRecordedOneFileEachAndReplayedTogether),
                new TestCase("RunCommandsTest.aChangedOrDifferentFileIsRefusedOrReportedAsAMismatch",
                        suite::aChangedOrDifferentFileIsRefusedOrReportedAsAMismatch),
                new TestCase("RunCommandsTest.replayCheckMeasuresEveryRunOfAPlan", suite::replayCheckMeasuresEveryRunOfAPlan),
                new TestCase("RunCommandsTest.aControlOneTickAheadIsAheadBesideOneForItsOwnTick",
                        suite::aControlOneTickAheadIsAheadBesideOneForItsOwnTick),
                new TestCase("RunCommandsTest.aControlThatNeverRanIsNotReplayedAtItsTick",
                        suite::aControlThatNeverRanIsNotReplayedAtItsTick),
                new TestCase("RunCommandsTest.theLaboratoryOpensAndSavesRunFiles", suite::theLaboratoryOpensAndSavesRunFiles),
                new TestCase("RunCommandsTest.commandLinesAreCheckedBeforeAnythingRuns",
                        suite::commandLinesAreCheckedBeforeAnythingRuns)
        );
    }

    private void aRecordedScriptReplaysAsScriptPrintsIt() {
        Path out = fresh("script").resolve("lab-session.run");
        // A script's run keeps its trace unless told otherwise.
        List<String> printed = RunCommands.record(SCRIPT, out, Optional.empty(), Optional.empty(), OptionalLong.empty(),
                TESTS);
        assertEquals(List.of("# wrote " + out + " (15 calls, 606 trace lines)"), printed);
        RunCommands.Outcome outcome = RunCommands.replay(out, TESTS);
        assertEquals(0, outcome.status());
        // Everything script FILE prints but its last line, then the comparison.
        List<String> script = LabCommands.render(LabCommands.read(SCRIPT.toString()));
        assertEquals(script.subList(0, script.size() - 1), outcome.lines().subList(0, outcome.lines().size() - 1));
        assertEquals("# replay match: 606 trace lines, sha256 " + RunCommands.parse(out).traceDigest()
                + "; written by a build that cannot be compared (sources unknown)", outcome.lines().getLast());
        // The trace's SHA-256 is that of the first 606 lines script FILE prints.
        assertEquals(RunFile.sha256(RunFile.text(script.subList(0, 606))), RunCommands.parse(out).traceDigest());
        assertTrue(RunCommands.parse(out).trace().isPresent());
        assertThrows(IllegalArgumentException.class, () -> RunCommands.record(SCRIPT, out, FULL, Optional.of("raft"),
                OptionalLong.empty(), TESTS));
    }

    private void aPlansRunsAreRecordedOneFileEachAndReplayedTogether() {
        Path dir = fresh("plan");
        // Runs in plan order: raft with each conditions line and seeds 1 and 2, so seed 1 is runs 1 and 3.
        // A plan's runs keep their trace's SHA-256 alone unless told otherwise (the plan audit's m3).
        List<String> printed = RunCommands.record(SMOKE, dir, Optional.empty(), Optional.of("raft"), OptionalLong.of(1),
                TESTS);
        assertEquals(List.of("smoke-00001.run", "smoke-00003.run"), names(dir));
        assertTrue(printed.getFirst().startsWith("# wrote 2 run files of plan smoke into " + dir + " ("));
        RunFile first = RunCommands.parse(dir.resolve("smoke-00001.run"));
        assertEquals("raft", first.name());
        assertEquals(Optional.empty(), first.trace());
        assertEquals("conditions rng=splitmix64 seed=1 jitter=0 loss=0", RunFile.setupLines(first.cluster()).get(6));
        RunCommands.Outcome outcome = RunCommands.replay(dir, TESTS);
        assertEquals(0, outcome.status());
        assertEquals(3, outcome.lines().size());
        assertTrue(outcome.lines().get(0).startsWith("smoke-00001.run match: "));
        assertEquals("# replay 2 of 2 files matched", outcome.lines().getLast());
        // A lab script of the plan is recorded with its lab header, so the laboratory can open it.
        Path scripts = fresh("plan-script");
        RunCommands.record(SMOKE, scripts, FULL, Optional.of("script:lab-session.script"), OptionalLong.of(2), TESTS);
        assertEquals(List.of("smoke-00014.run", "smoke-00016.run"), names(scripts));
        RunFile lab = RunCommands.parse(scripts.resolve("smoke-00014.run"));
        assertEquals("script:lab-session.script", lab.name());
        assertTrue(lab.lab().isPresent());
        assertEquals(2L, lab.lab().get().conditions().seed());
        assertTrue(lab.trace().isPresent());
        assertThrows(IllegalArgumentException.class, () -> RunCommands.record(SMOKE, fresh("none"), DIGEST,
                Optional.of("raft"), OptionalLong.of(99), TESTS));
    }

    private void aChangedOrDifferentFileIsRefusedOrReportedAsAMismatch() {
        Path dir = fresh("changed");
        Path out = dir.resolve("a.run");
        RunCommands.record(SCRIPT, out, FULL, Optional.empty(), OptionalLong.empty(), TESTS);
        String text = read(out);
        write(out, text.replace("t=50 partition n1,n2", "t=50 partition n1,n3"));
        assertTrue(assertThrows(IllegalArgumentException.class, () -> RunCommands.replay(out, TESTS)).getMessage()
                .startsWith("Refused " + out + ": Line "));
        assertThrows(IllegalArgumentException.class, () -> RunCommands.replay(dir, TESTS));
        // On the command line a directory with a changed file is refused during selection, before anything runs.
        assertTrue(assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("replay",
                List.of(dir.toString()))).getMessage().startsWith("Refused " + out + ": Line "));
        // A file whose recorded trace another run gave is replayed and reported as a mismatch, status 1.
        RunFile file = RunFile.parse(text);
        List<String> trace = new ArrayList<>(file.trace().orElseThrow());
        int last = trace.size() - 2;
        trace.set(last, trace.get(last) + " ");
        var other = new RunFile(file.name(), file.provenance(), file.lab(), file.cluster(), file.controls(), file.end(),
                file.events(), file.draws(), trace.size(), RunFile.sha256(RunFile.text(trace)), Optional.of(trace));
        write(out, other.format());
        RunCommands.Outcome outcome = RunCommands.replay(out, TESTS);
        assertEquals(1, outcome.status());
        assertTrue(outcome.lines().getLast().startsWith("# replay mismatch at trace line " + (last + 1) + ": "));
        assertEquals(1, RunCommands.replay(dir, TESTS).status());
        assertThrows(IllegalArgumentException.class, () -> RunCommands.replay(fresh("empty"), TESTS));
        // A resealed file that could not run is refused during selection, as a changed one is (the plan audit's M2):
        // the command line exits 2 with the reason, never with a stack trace or a stop.
        String body = text.substring(0, text.lastIndexOf("sha256 "));
        String unknown = body.replace("t=50 partition n1,n2", "t=50 partition n1,n9");
        assertTrue(!unknown.equals(body));
        write(out, unknown + "sha256 " + RunFile.sha256(unknown) + "\n");
        assertTrue(assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("replay",
                List.of(out.toString()))).getMessage().startsWith("Refused " + out + ": Line "));
        assertTrue(assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("replay",
                List.of(out.toString()))).getMessage().contains(": the setup has no node n9"));
    }

    private void replayCheckMeasuresEveryRunOfAPlan() {
        ExperimentPlan plan = ExperimentPlan.parse(read(SMOKE));
        ResultTable table = RunCommands.check(plan, SMOKE.toAbsolutePath().getParent());
        assertEquals(List.of("scenario", "seed", "jitter", "loss", "end_tick", "controls", "given_ahead", "trace_lines",
                "file_bytes", "digest_bytes", "match", "metrics_equal", "naive_match", "lab_match", "corrupted",
                "refused", "ahead", "ahead_and_differs", "none_and_differs"), table.columns());
        assertEquals(16, table.rows().size());
        for (List<String> row : table.rows()) {
            // Every run replays from its file to its trace and its measures, and every corruption is refused.
            assertEquals(List.of("1", "1"), row.subList(10, 12));
            assertEquals(List.of("8", "8"), row.subList(14, 16));
        }
        // raft: a run to t=80, the crash of the leader given then, and a run to t=160: nothing given ahead.
        assertEquals(List.of("raft", "1", "0", "0", "160", "3", "0"), table.rows().get(0).subList(0, 7));
        // replicate: three commands and a crash given at their ticks, the recovery given at t=90 for t=120, and five
        // runs between them.
        assertEquals(List.of("replicate", "1", "0", "0", "200", "10", "1"), table.rows().get(4).subList(0, 7));
        // partition-minority-leader: the heal is given ahead of its tick.
        assertEquals("1", table.rows().get(8).get(6));
        // Given ahead, the replay at the controls' ticks differs in most runs (the plan audit's X17): replicate but at
        // seed 1 without jitter, partition-minority-leader but at seed 2 with jitter 2; raft and the script never.
        assertEquals(List.of("1", "1", "1", "1", "1", "0", "0", "0", "0", "0", "0", "1", "1", "1", "1", "1"),
                table.rows().stream().map(row -> row.get(12)).toList());
        for (List<String> row : table.rows()) {
            // ahead, ahead_and_differs, none_and_differs: the M3 columns follow given_ahead and naive_match.
            boolean ahead = !row.get(6).equals("0");
            boolean differs = row.get(12).equals("0");
            assertEquals(List.of(flag(ahead), flag(ahead && differs), flag(!ahead && differs)), row.subList(16, 19));
        }
        // Two or more ticks ahead counts, and one tick ahead counts when a control for the tick it was given at runs
        // after it (in its gap or a later one at that tick), or before any run, where the nodes' starts do; runs
        // merge. Here: the input for t=5 given at 0; the crash for t=11 given at 10 beside the crash for t=10 in a
        // later gap at 10; and the recovery for t=12.
        SimTime t = new SimTime(10);
        assertEquals(3, RunCommands.givenAhead(List.of(new Control.Input(new SimTime(5), new NodeId(1),
                new ClientCommand("x=1")), new Control.Run(t), new Control.Crash(new SimTime(11), new NodeId(2)),
                new Control.Run(t), new Control.Crash(t, new NodeId(3)), new Control.Recover(new SimTime(12),
                        new NodeId(2)))));
        // The control for t=10 first, then a run at 10, then the one for t=11: that one is not ahead.
        assertEquals(0, RunCommands.givenAhead(List.of(new Control.Run(t), new Control.Crash(t, new NodeId(3)),
                new Control.Run(t), new Control.Crash(new SimTime(11), new NodeId(2)), new Control.Run(new SimTime(20)))));
        // Before any run, one tick ahead is ahead; at the tick is not.
        assertEquals(1, RunCommands.givenAhead(List.of(new Control.Heal(new SimTime(1)), new Control.Run(t))));
        assertEquals(0, RunCommands.givenAhead(List.of(new Control.Heal(SimTime.ZERO), new Control.Run(t))));
        // A lab script gives everything at its own tick, so the replay at their ticks is the same, and the
        // laboratory's own replay of its script gives the recorded trace.
        for (List<String> row : table.rows().subList(12, 16)) {
            assertEquals(List.of("15", "0"), row.subList(5, 7));
            assertEquals(List.of("1", "1"), row.subList(12, 14));
        }
        for (List<String> row : table.rows().subList(0, 12)) {
            assertEquals("", row.get(13));
        }
        // A digest-only file is far smaller than one with its trace.
        assertTrue(Long.parseLong(table.rows().get(0).get(9)) * 10 < Long.parseLong(table.rows().get(0).get(8)));
        // The replayed runs give the plan's run table, row for row, as experiment writes it (the dataset control).
        RunCommands.Checked checked = RunCommands.checked(plan, SMOKE.toAbsolutePath().getParent());
        assertEquals(table, checked.measures());
        assertEquals(ExperimentCommands.load(SMOKE.toString()).runner().run(plan), checked.replayedRuns());
        Path dir = fresh("check");
        List<String> printed = RunCommands.checkReport(plan, SMOKE.toAbsolutePath().getParent(), dir, TESTS);
        // Two conditions lines and four scenarios: eight groups of two runs.
        assertEquals(List.of("# wrote " + dir.resolve("smoke-replay.csv") + " (16 runs)",
                "# wrote " + dir.resolve("smoke-replay-summary.csv") + " (8 groups)",
                "# wrote " + dir.resolve("smoke-replayed-runs.csv") + " (16 runs)"), printed);
        String summary = read(dir.resolve("smoke-replay-summary.csv"));
        assertTrue(summary.contains("\nraft,0,0,2,"));
        // Per group, the runs with a control given ahead and how many replay differently at their ticks: replicate at
        // jitter 2 gives ahead in both runs and both differ; raft never gives one, and neither differs.
        assertTrue(summary.contains(",ahead_n,ahead_mean,ahead_min,ahead_max,ahead_and_differs_n,ahead_and_differs_mean,"
                + "ahead_and_differs_min,ahead_and_differs_max,none_and_differs_n,none_and_differs_mean,"
                + "none_and_differs_min,none_and_differs_max\n"));
        assertTrue(summary.contains("\nreplicate,2,50,2,") && summary.contains(",2,1.00,1,1,2,1.00,1,1,2,0.00,0,0\n"));
        assertTrue(summary.contains("\nraft,0,0,2,") && summary.contains(",2,0.00,0,0,2,0.00,0,0,2,0.00,0,0\n"));
        assertEquals(TESTS.line("smoke", 16) + "\n" + checked.replayedRuns().toCsv(),
                read(dir.resolve("smoke-replayed-runs.csv")));
    }

    /**
     * The plan audit's M1 counterexample on the demos' timing (three servers, latency 2, timeouts 20-40, heartbeat 8,
     * fixed conditions): n1 leads, and its heartbeat, fired at t=59, is due at reading 67. At t=63 n1's clock is set to
     * 4000 per thousand, which re-times that heartbeat to t=64 (63 + 4 x 1000 / 4000); a crash of n1 is given in the same
     * gap for t=64, one tick ahead. In the run the crash was queued before the re-timed heartbeat, so n1 crashes first and
     * the heartbeat is stale; replayed at their ticks, the heartbeat fires and n1 sends before the crash. Without the
     * clock change the original heartbeat event was queued at t=59, before the crash either way, and the two replays
     * match: the given tick alone does not decide; the order of the calls does.
     */
    private void aControlOneTickAheadIsAheadBesideOneForItsOwnTick() {
        NodeId n1 = new NodeId(1);
        var cluster = new RaftCluster(Topology.fullMesh(3, 2), new RaftConfig(20, 40, 8), NetworkConditions.FIXED);
        cluster.network().runUntil(new SimTime(63), 100_000);
        assertEquals(Optional.of(n1), cluster.currentLeader());
        cluster.network().scheduleClockRate(new SimTime(63), n1, 4000);
        cluster.network().scheduleCrash(new SimTime(64), n1);
        cluster.network().runUntil(new SimTime(123), 100_000);
        RunFile file = RunFile.of("ahead", cluster, TESTS, true);
        assertEquals(List.of(new Control.Run(new SimTime(63)), new Control.Clock(new SimTime(63), n1, 4000),
                new Control.Crash(new SimTime(64), n1), new Control.Run(new SimTime(123))), file.controls());
        assertEquals(1, RunCommands.givenAhead(file.controls()));
        List<String> recorded = file.trace().orElseThrow();
        assertTrue(recorded.contains("t=59 TIMER n1 heartbeat"));
        assertTrue(file.matches(file.replay()));
        RunFile.Replayed naive = file.replayAtTheirTicks();
        assertFalse(file.matches(naive));
        List<String> again = naive.trace();
        int first = 0;
        while (recorded.get(first).equals(again.get(first))) {
            first++;
        }
        assertEquals(68, first); // trace line 69, as the plan audit read it
        assertEquals("t=63 CLOCK n1 rate=4000", recorded.get(first - 1));
        assertEquals("t=64 CRASH n1", recorded.get(first));
        assertEquals("t=64 TIMER n1 heartbeat", again.get(first));
        assertTrue(again.get(first + 1).startsWith("t=64 SENT ") && again.get(first + 1).contains(" n1->n2 "));
        assertTrue(again.subList(first, again.size()).contains("t=64 CRASH n1"));

        var plain = new RaftCluster(Topology.fullMesh(3, 2), new RaftConfig(20, 40, 8), NetworkConditions.FIXED);
        plain.network().runUntil(new SimTime(63), 100_000);
        plain.network().scheduleCrash(new SimTime(64), n1);
        plain.network().runUntil(new SimTime(123), 100_000);
        RunFile plainFile = RunFile.of("plain", plain, TESTS, true);
        assertEquals(0, RunCommands.givenAhead(plainFile.controls()));
        assertTrue(plainFile.matches(plainFile.replayAtTheirTicks()));
    }

    /**
     * The build audit's B28-m2: a control the run never executed, given after its last run (here at that run's own
     * tick) or for a tick past its end, has no line in the trace, and the replay at the controls' ticks leaves it out,
     * as the trace's own lines would. Before, the first replayed as a crash at t=100 although it is not given ahead
     * (C2a's case), and the second stopped at a run back to t=100.
     */
    private void aControlThatNeverRanIsNotReplayedAtItsTick() {
        NodeId n1 = new NodeId(1);
        NodeId n2 = new NodeId(2);
        var last = new RaftCluster(Topology.fullMesh(3, 2), new RaftConfig(20, 40, 8), NetworkConditions.FIXED);
        last.network().runUntil(new SimTime(100), 100_000);
        last.network().scheduleCrash(new SimTime(100), n1);
        RunFile after = RunFile.of("after", last, TESTS, true);
        assertEquals(List.of(new Control.Run(new SimTime(100)), new Control.Crash(new SimTime(100), n1)),
                after.controls());
        assertEquals(List.of(), RunFile.executed(after.controls()));
        assertFalse(after.trace().orElseThrow().contains("t=100 CRASH n1"));
        assertTrue(after.matches(after.replay()));
        assertEquals(0, RunCommands.givenAhead(after.controls()));
        assertTrue(after.matches(after.replayAtTheirTicks()));

        var past = new RaftCluster(Topology.fullMesh(3, 2), new RaftConfig(20, 40, 8), NetworkConditions.FIXED);
        past.network().runUntil(new SimTime(60), 100_000);
        past.network().scheduleCrash(new SimTime(60), n2);
        past.network().scheduleRecover(new SimTime(300), n2);
        past.network().runUntil(new SimTime(100), 100_000);
        RunFile beyond = RunFile.of("beyond", past, TESTS, true);
        assertEquals(List.of(new Control.Crash(new SimTime(60), n2)), RunFile.executed(beyond.controls()));
        assertTrue(beyond.matches(beyond.replay()));
        assertTrue(beyond.matches(beyond.replayAtTheirTicks()));

        // The laboratory runs at once after each action, so a lab file never ends with a control; one that does is
        // not one of its runs (the build audit's BA10 survived without this).
        LabSession session = new LabSession(LabSetup.DEFAULT);
        session.advance(10);
        session.cluster().network().scheduleCrash(new SimTime(10), n1);
        RunFile lab = RunFile.ofLab("lab-script", session, TESTS, true);
        assertTrue(assertThrows(IllegalArgumentException.class, lab::labScript).getMessage()
                .contains("otherwise than the laboratory does"));
    }

    private void theLaboratoryOpensAndSavesRunFiles() {
        Path dir = fresh("lab");
        Path out = dir.resolve("saved.run");
        LabScript script = LabCommands.read(SCRIPT.toString());
        assertEquals("Saved the run to t=200 in " + out, RunCommands.save(LabSession.replay(script), out, TESTS));
        assertEquals(script, RunCommands.openable(out));
        // A saved run whose recorded trace is not the one its script replays to does not open.
        RunFile file = RunCommands.parse(out);
        List<String> trace = new ArrayList<>(file.trace().orElseThrow());
        trace.set(1, trace.get(1) + " ");
        var other = new RunFile(file.name(), file.provenance(), file.lab(), file.cluster(), file.controls(), file.end(),
                file.events(), file.draws(), trace.size(), RunFile.sha256(RunFile.text(trace)), Optional.of(trace));
        Path changed = dir.resolve("changed.run");
        write(changed, other.format());
        assertTrue(assertThrows(IllegalArgumentException.class, () -> RunCommands.openable(changed)).getMessage()
                .contains("the laboratory's replay of it gives another trace"));
        // A demo's run does not open in the laboratory.
        Path demos = fresh("lab-demo");
        RunCommands.record(SMOKE, demos, FULL, Optional.of("raft"), OptionalLong.of(1), TESTS);
        assertTrue(assertThrows(IllegalArgumentException.class, () -> RunCommands.openable(
                demos.resolve("smoke-00001.run"))).getMessage().contains("was not written by the laboratory"));

        // lab FILE.run out=FILE, as the command line reads it (the plan audit's m5): the window's controller starts at
        // tick 0 with the run ahead, Save run is enabled, and it writes the whole run, which opens again.
        Path again = dir.resolve("again.run");
        LabController opened = ChronosApplication.labController(List.of(out.toString(), "out=" + again));
        assertEquals(0L, opened.view().now().ticks());
        assertEquals(OptionalLong.of(200), opened.aheadTo());
        assertTrue(opened.canSave());
        opened.step(20);
        opened.save();
        assertEquals("Saved the run to t=200 in " + again, opened.message());
        assertEquals(script, RunCommands.openable(again));
        // Without out=FILE nothing is saved; a new run of the setup's options takes out=FILE too.
        assertFalse(ChronosApplication.labController(List.of(out.toString())).canSave());
        LabController fresh = ChronosApplication.labController(List.of("seed=3", "out=" + dir.resolve("new.run")));
        assertTrue(fresh.canSave());
        assertEquals(OptionalLong.empty(), fresh.aheadTo());
    }

    private static String flag(boolean value) {
        return value ? "1" : "0";
    }

    private void commandLinesAreCheckedBeforeAnythingRuns() {
        String script = SCRIPT.toString();
        for (List<String> options : List.of(List.<String>of(), List.of(script), List.of(script, "a.run", "b.run"),
                List.of(script, "a.run", "trace=lines"), List.of(script, "a.run", "seed=x"))) {
            assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("record", options));
        }
        // The build audit's B28-m3: what record can check is refused before anything runs, not as a stack trace from
        // the run: a script with scenario= or seed=, an input that cannot be read, and a choice no run of the plan has.
        Path none = DIR.resolve("refused-at-selection");
        for (List<String> options : List.of(List.of(script, "a.run", "scenario=raft"), List.of(script, "a.run", "seed=1"),
                List.of(DIR.resolve("missing.plan").toString(), none.toString()),
                List.of(SMOKE.toString(), none.toString(), "scenario=nothing"),
                List.of(SMOKE.toString(), none.toString(), "seed=99"))) {
            assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("record", options));
        }
        assertFalse(Files.exists(none));
        // Selected, not run: nothing is written; run, trace=digest leaves a script's trace out.
        Path out = fresh("select").resolve("a.run");
        Runnable record = ChronosApplication.select("record", List.of(script, out.toString(), "trace=digest"));
        assertFalse(Files.exists(out));
        record.run();
        assertEquals(Optional.empty(), RunCommands.parse(out).trace());
        ChronosApplication.select("record", List.of(script, out.toString(), "trace=full")).run();
        assertTrue(RunCommands.parse(out).trace().isPresent());
        // A plan's runs keep their SHA-256 alone by default, and their trace with trace=full.
        Path plan = fresh("select-plan");
        ChronosApplication.select("record", List.of(SMOKE.toString(), plan.toString(), "scenario=raft", "seed=1")).run();
        assertEquals(Optional.empty(), RunCommands.parse(plan.resolve("smoke-00001.run")).trace());
        ChronosApplication.select("record", List.of(SMOKE.toString(), plan.toString(), "scenario=raft", "seed=1",
                "trace=full")).run();
        assertTrue(RunCommands.parse(plan.resolve("smoke-00001.run")).trace().isPresent());
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("replay", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("replay", List.of("a", "b")));
        // A file that cannot be read is refused at once, before anything runs.
        assertTrue(assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("replay",
                List.of(DIR.resolve("missing.run").toString()))).getMessage().startsWith("Cannot read "));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("replay-check", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("replay-check",
                List.of(SMOKE.toString(), "a", "b")));
        // The laboratory opens a run file only alone, with out=FILE at most, and only one it can open.
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("lab", List.of("a.run", "seed=1")));
        assertTrue(assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("lab",
                List.of(DIR.resolve("missing.run").toString()))).getMessage().startsWith("Cannot read "));
    }

    private static Path fresh(String name) {
        Path dir = DIR.resolve(name);
        try {
            if (Files.exists(dir)) {
                try (Stream<Path> walk = Files.walk(dir)) {
                    for (Path path : walk.sorted(Comparator.reverseOrder()).toList()) {
                        Files.delete(path);
                    }
                }
            }
            Files.createDirectories(dir);
        } catch (IOException failed) {
            throw new UncheckedIOException(failed);
        }
        return dir;
    }

    private static List<String> names(Path dir) {
        try (Stream<Path> listed = Files.list(dir)) {
            return listed.map(path -> path.getFileName().toString()).sorted().toList();
        } catch (IOException failed) {
            throw new UncheckedIOException(failed);
        }
    }

    private static String read(Path file) {
        try {
            return Files.readString(file, StandardCharsets.UTF_8);
        } catch (IOException failed) {
            throw new UncheckedIOException(failed);
        }
    }

    private static void write(Path file, String text) {
        try {
            Files.writeString(file, text, StandardCharsets.UTF_8);
        } catch (IOException failed) {
            throw new UncheckedIOException(failed);
        }
    }
}
