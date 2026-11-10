package chronos.app;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.ExperimentPlan;
import chronos.experiment.ResultTable;
import chronos.visualization.ClusterView;
import chronos.visualization.LabAction;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.NodeView;
import chronos.visualization.TimeAxis;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Optional;
import java.util.TreeMap;
import java.util.stream.Stream;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The time axis check (ADR-0037, EXP-0041): its measures, return ticks, table, and report. */
public final class AxisCheckTest {
    private static final Path FIXTURES = Path.of("src/test/fixtures");
    /** lab-session at seed 0, counted by hand (TimeAxisTest reads its spans from the trace). */
    private static final List<Long> LAB_SESSION = List.of(200L, 7L, 27L, 0L, 0L, 0L, 0L, 22L, 1L, 20L, 0L);

    public static List<TestCase> cases() {
        var suite = new AxisCheckTest();
        return List.of(
                new TestCase("AxisCheckTest.theLabSessionFixtureMeasuresAsCountedByHand", suite::theLabSessionFixtureMeasuresAsCountedByHand),
                new TestCase("AxisCheckTest.returnTicksAreEveryStepAndAroundEachAction", suite::returnTicksAreEveryStepAndAroundEachAction),
                new TestCase("AxisCheckTest.aPlanOfScriptsGivesARowPerRunWithProvenanceInItsFile", suite::aPlanOfScriptsGivesARowPerRunWithProvenanceInItsFile),
                new TestCase("AxisCheckTest.aPlanWithDriftNamesItInEveryRow", suite::aPlanWithDriftNamesItInEveryRow),
                new TestCase("AxisCheckTest.aPlanWithClusterLinesNamesTheirCellsInEveryRow", suite::aPlanWithClusterLinesNamesTheirCellsInEveryRow),
                new TestCase("AxisCheckTest.theComparisonCountsEachDifferenceItIsShown", suite::theComparisonCountsEachDifferenceItIsShown),
                new TestCase("AxisCheckTest.aJumpThatLeadsElsewhereIsSeen", suite::aJumpThatLeadsElsewhereIsSeen),
                new TestCase("AxisCheckTest.aReturnThatLeadsElsewhereIsCounted", suite::aReturnThatLeadsElsewhereIsCounted)
        );
    }

    private static LabScript sessionFixture() {
        return LabCommands.read(FIXTURES.resolve("lab-session.script").toString());
    }

    private static List<Long> boxed(long[] values) {
        return Arrays.stream(values).boxed().toList();
    }

    /** lab-session's script with a command at t=10, when nobody leads: refused, it changes no state, only the trace. */
    private static LabScript refusedAtTen(LabScript script) {
        return new LabScript(script.setup(), Stream.concat(Stream.of(
                new LabAction.Command(new SimTime(10), new NodeId(1), "zz=1")), script.actions().stream()).toList(),
                script.end());
    }

    private void theLabSessionFixtureMeasuresAsCountedByHand() {
        // 5 + 3 + 5 + 6 + 8 = 27 spans, no mark, 7 actions, 20 return ticks; the one-tick-late comparison differs at
        // each of the 27 - 5 span starts after tick 0.
        assertEquals(LAB_SESSION, boxed(AxisCheck.check(sessionFixture())));
        assertEquals(List.of("end_tick", "actions", "spans", "marks", "status_mismatches", "leader_mismatches",
                "side_mismatches", "shifted_mismatches", "jump_equal", "returns", "return_mismatches"), AxisCheck.MEASURES);
    }

    private void returnTicksAreEveryStepAndAroundEachAction() {
        var ticks = AxisCheck.returnTicks(sessionFixture());
        assertEquals(List.of(0L, 25L, 39L, 40L, 49L, 50L, 54L, 55L, 75L, 99L, 100L, 109L, 110L, 119L, 120L, 125L, 149L,
                150L, 175L, 200L), List.copyOf(ticks));
    }

    private void aPlanOfScriptsGivesARowPerRunWithProvenanceInItsFile() {
        try {
            ExperimentPlan plan = ExperimentPlan.parse(Files.readString(FIXTURES.resolve("axis-check.plan")));
            ResultTable table = AxisCheck.table(plan, FIXTURES.toAbsolutePath());
            assertEquals(16, table.rows().size());
            assertEquals(List.of("scenario", "seed", "jitter", "loss", "end_tick", "actions", "spans", "marks",
                    "status_mismatches", "leader_mismatches", "side_mismatches", "shifted_mismatches", "jump_equal", "returns",
                    "return_mismatches"), table.columns());
            // The first run is the fixture's own: seed 0, no jitter, no loss.
            assertEquals(List.of("script:lab-session.script", "0", "0", "0", "200", "7", "27", "0", "0", "0", "0", "22", "1",
                    "20", "0"), table.rows().getFirst());
            for (List<String> row : table.rows()) {
                assertEquals(List.of("0", "0", "0"), row.subList(8, 11));
                assertEquals("1", row.get(12));
                assertEquals("0", row.get(14));
                assertEquals(Long.parseLong(row.get(6)) - (row.get(0).contains("membership") ? 6 : 5),
                        Long.parseLong(row.get(11)));
            }
            Path out = Path.of("build", "axis-check-test");
            String line = AxisCheck.report(plan, FIXTURES.toAbsolutePath(), out, new Provenance("r", "s", "25"));
            assertEquals("# wrote " + out.resolve("axis-check-axis.csv") + " (16 runs)", line);
            List<String> written = Files.readAllLines(out.resolve("axis-check-axis.csv"));
            assertEquals("# chronos-results/1 experiment=axis-check runs=16 revision=r sources=s java=25", written.getFirst());
            assertEquals(table.toCsv(), String.join("\n", written.subList(1, written.size())) + "\n");
        } catch (IOException unreadable) {
            throw new UncheckedIOException(unreadable);
        }
        assertThrows(IllegalArgumentException.class, () -> AxisCheck.requireScripts(ExperimentPlan.parse(
                "# chronos-experiment/1 name=x\nscenario raft\nseeds 0-0\nconditions jitter=0 loss=0\n")));
    }

    private void aPlanWithDriftNamesItInEveryRow() {
        // The plan audit's X33: EXP-0041's plan names a drift on every conditions line, so each row has a drift cell
        // after the loss, as the experiment runner's rows do. Without drift draws (drift=0) the run is the fixture's.
        ExperimentPlan plan = ExperimentPlan.parse("# chronos-experiment/1 name=drifted\nscenario script:lab-session.script\n"
                + "seeds 0-0\nconditions jitter=0 loss=0 drift=0\nconditions jitter=0 loss=0 drift=300\n");
        ResultTable table = AxisCheck.table(plan, FIXTURES.toAbsolutePath());
        var columns = new ArrayList<>(List.of("scenario", "seed", "jitter", "loss", "drift"));
        columns.addAll(AxisCheck.MEASURES);
        assertEquals(columns, table.columns());
        assertEquals(2, table.rows().size());
        var first = new ArrayList<>(List.of("script:lab-session.script", "0", "0", "0", "0"));
        LAB_SESSION.forEach(value -> first.add(Long.toString(value)));
        assertEquals(first, table.rows().get(0));
        List<String> drifted = table.rows().get(1);
        assertEquals(List.of("script:lab-session.script", "0", "0", "0", "300"), drifted.subList(0, 5));
        assertEquals(List.of("0", "0", "0"), drifted.subList(9, 12));
        assertEquals(Long.parseLong(drifted.get(7)) - 5, Long.parseLong(drifted.get(12)));
        assertEquals(List.of("1", "20", "0"), drifted.subList(13, 16));
    }

    private void aPlanWithClusterLinesNamesTheirCellsInEveryRow() {
        // The build audit's BA7: a plan's cluster lines put the cluster's cells after the scenario, as the experiment
        // runner's rows do. The first cluster is lab-session's own shape, so its run is the fixture's; the second has
        // seven servers, so one tick late differs at its spans minus seven.
        ExperimentPlan plan = ExperimentPlan.parse("# chronos-experiment/1 name=clustered\nscenario script:lab-session.script\n"
                + "seeds 0-0\nconditions jitter=0 loss=0\ncluster nodes=5 timeout=20-40 heartbeat=8\n"
                + "cluster nodes=7 timeout=30-60 heartbeat=10\n");
        ResultTable table = AxisCheck.table(plan, FIXTURES.toAbsolutePath());
        var columns = new ArrayList<>(List.of("scenario", "nodes", "timeout_min", "timeout_max", "heartbeat", "seed",
                "jitter", "loss"));
        columns.addAll(AxisCheck.MEASURES);
        assertEquals(columns, table.columns());
        assertEquals(2, table.rows().size());
        var first = new ArrayList<>(List.of("script:lab-session.script", "5", "20", "40", "8", "0", "0", "0"));
        LAB_SESSION.forEach(value -> first.add(Long.toString(value)));
        assertEquals(first, table.rows().get(0));
        List<String> seven = table.rows().get(1);
        assertEquals(List.of("script:lab-session.script", "7", "30", "60", "10", "0", "0", "0", "200", "7"),
                seven.subList(0, 10));
        assertEquals(List.of("0", "0", "0"), seven.subList(12, 15));
        assertEquals(Long.parseLong(seven.get(10)) - 7, Long.parseLong(seven.get(15)));
        assertEquals(List.of("1", "20", "0"), seven.subList(16, 19));
    }

    private void theComparisonCountsEachDifferenceItIsShown() {
        // What the axis itself says, tick by tick, compared with the axis: no difference.
        var axis = TimeAxis.of(LabSession.replay(sessionFixture()));
        var servers = Stream.of(1, 2, 3, 4, 5).map(NodeId::new).toList();
        var shown = new ArrayList<AxisCheck.Shown>();
        for (long tick = 0; tick <= 200; tick++) {
            long at = tick;
            shown.add(new AxisCheck.Shown(servers.stream().map(server -> axis.status(server, at)).toList(),
                    servers.stream().map(server -> axis.term(server, at)).toList(), axis.leader(tick), axis.side(tick)));
        }
        assertEquals(List.of(0L, 0L, 0L), boxed(AxisCheck.compare(axis, shown, 0)));
        // One tick late: 22 span starts after tick 0; the leader changes at t=27, 71, 110, 127, and 132; the cut at 50, 120.
        assertEquals(List.of(22L, 5L, 2L), boxed(AxisCheck.compare(axis, shown, 1)));
        // One difference of each kind: n1 down at t=10 (it was a follower), n2 the leader at t=50, no cut at t=60.
        var statuses = new ArrayList<>(shown.get(10).statuses());
        statuses.set(0, NodeView.Status.DOWN);
        shown.set(10, new AxisCheck.Shown(statuses, shown.get(10).terms(), shown.get(10).leader(), shown.get(10).side()));
        shown.set(50, new AxisCheck.Shown(shown.get(50).statuses(), shown.get(50).terms(), Optional.of(new NodeId(2)),
                shown.get(50).side()));
        shown.set(60, new AxisCheck.Shown(shown.get(60).statuses(), shown.get(60).terms(), shown.get(60).leader(), List.of()));
        assertEquals(List.of(1L, 1L, 1L), boxed(AxisCheck.compare(axis, shown, 0)));
        // A term differs alone: n3's term at t=100 (2) shown as 1.
        var terms = new ArrayList<>(shown.get(100).terms());
        terms.set(2, 1L);
        shown.set(100, new AxisCheck.Shown(shown.get(100).statuses(), terms, shown.get(100).leader(), shown.get(100).side()));
        assertEquals(2L, AxisCheck.compare(axis, shown, 0)[0]);
        // Tick 0 counts too: n2's term there (0) shown as 1.
        var first = new ArrayList<>(shown.get(0).terms());
        first.set(1, 1L);
        shown.set(0, new AxisCheck.Shown(shown.get(0).statuses(), first, shown.get(0).leader(), shown.get(0).side()));
        assertEquals(3L, AxisCheck.compare(axis, shown, 0)[0]);
    }

    private void aJumpThatLeadsElsewhereIsSeen() {
        // The plan audit's X13: H2's measure compares the stepped run with the one-jump run it is given, so it can fail.
        LabScript script = sessionFixture();
        var stepped = AxisCheck.step(script);
        assertEquals(201, stepped.shown().size());
        assertEquals(List.copyOf(AxisCheck.returnTicks(script)), List.copyOf(stepped.kept().keySet()));
        assertEquals(new SimTime(200), stepped.session().now());
        assertEquals(LAB_SESSION, boxed(AxisCheck.measure(script, stepped, LabSession.replay(script))));
        // Given the run of another script as the jump (the same state at t=200, another trace), only jump_equal changes.
        var otherwise = new ArrayList<>(LAB_SESSION);
        otherwise.set(8, 0L);
        assertEquals(otherwise, boxed(AxisCheck.measure(script, stepped, LabSession.replay(refusedAtTen(script)))));
    }

    private void aReturnThatLeadsElsewhereIsCounted() {
        LabScript script = sessionFixture();
        var run = LabSession.replay(script);
        String text = run.script().format();
        TimeAxis axis = TimeAxis.of(run);
        var kept = new TreeMap<Long, ClusterView>();
        kept.put(25L, run.rewoundTo(new SimTime(25)).view());
        kept.put(100L, run.rewoundTo(new SimTime(100)).view());
        kept.put(200L, run.view()); // the run's end: no click, nothing to come back from
        assertEquals(0L, AxisCheck.returnMismatches(run, kept, text, run.view(), axis));
        // The controller re-executes into sessions of its own: the run has not moved.
        assertEquals(new SimTime(200), run.now());
        assertTrue(AxisCheck.sameRun(run, LabSession.replay(script)));
        // Compared with a run that has one more action at its end, every return point comes back elsewhere.
        var longer = LabSession.replay(new LabScript(script.setup(), Stream.concat(script.actions().stream(), Stream.of(
                new LabAction.Command(new SimTime(200), new NodeId(3), "z=1"))).toList(), script.end()));
        assertFalse(AxisCheck.sameRun(run, longer));
        assertEquals(3L, AxisCheck.returnMismatches(run, kept, longer.script().format(), longer.view(), TimeAxis.of(longer)));
        // A command refused at t=10 leaves the view at t=200 as it was, but not the script, the axis, or the trace.
        var other = LabSession.replay(refusedAtTen(script));
        assertEquals(run.view(), other.view());
        assertFalse(AxisCheck.sameRun(run, other));
        assertEquals(3L, AxisCheck.returnMismatches(run, kept, other.script().format(), other.view(), TimeAxis.of(other)));
        // Each thing compared on the way back counts alone: another script, another view, another axis.
        assertEquals(3L, AxisCheck.returnMismatches(run, kept, other.script().format(), run.view(), axis));
        assertEquals(3L, AxisCheck.returnMismatches(run, kept, text, longer.view(), axis));
        assertEquals(3L, AxisCheck.returnMismatches(run, kept, text, run.view(), TimeAxis.of(other)));
        // A view kept from another tick is a mismatch where it was kept.
        kept.put(25L, run.rewoundTo(new SimTime(24)).view());
        assertEquals(1L, AxisCheck.returnMismatches(run, kept, text, run.view(), axis));
    }
}
