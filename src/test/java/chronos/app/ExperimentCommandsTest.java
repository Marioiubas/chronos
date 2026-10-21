package chronos.app;

import chronos.experiment.ExperimentPlan;
import chronos.experiment.ExperimentRunner;
import chronos.experiment.Metric;
import chronos.experiment.Series;
import chronos.network.NetworkConditions;
import chronos.network.TraceFormat;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import javax.imageio.ImageIO;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The experiment commands: loading plans, the scenario catalog, reports, and charts. */
public final class ExperimentCommandsTest {
    private static final String SMOKE = "src/test/fixtures/experiment-smoke.plan";

    public static List<TestCase> cases() {
        var suite = new ExperimentCommandsTest();
        return List.of(
                new TestCase("ExperimentCommandsTest.catalogNamesTheDemosAndResolvesScripts", suite::catalogNamesTheDemosAndResolvesScripts),
                new TestCase("ExperimentCommandsTest.scriptScenariosTakeEachRunsConditions", suite::scriptScenariosTakeEachRunsConditions),
                new TestCase("ExperimentCommandsTest.badPlansAreInvalidInput", suite::badPlansAreInvalidInput),
                new TestCase("ExperimentCommandsTest.reportWritesTablesWithProvenanceAndCharts", suite::reportWritesTablesWithProvenanceAndCharts),
                new TestCase("ExperimentCommandsTest.chartsShowEachGroupsMeanAndRange", suite::chartsShowEachGroupsMeanAndRange),
                new TestCase("ExperimentCommandsTest.committedPlansAndFigureScriptsStillLoad", suite::committedPlansAndFigureScriptsStillLoad),
                new TestCase("ExperimentCommandsTest.seriesPlansAlsoWriteTimelinesSeriesAndLineCharts", suite::seriesPlansAlsoWriteTimelinesSeriesAndLineCharts)
        );
    }

    private void catalogNamesTheDemosAndResolvesScripts() {
        // Five demos in each of four configurations, in this order.
        var names = new java.util.ArrayList<String>();
        for (String suffix : List.of("", "-prevote", "-checkquorum", "-prevote-checkquorum")) {
            for (String demo : List.of("raft", "replicate", "partition-minority-leader", "partition-majority-leader",
                    "stale-leader")) {
                names.add(demo + suffix);
            }
        }
        assertEquals(names, ScenarioCatalog.demos().stream().map(scenario -> scenario.name()).toList());
        var loaded = ExperimentCommands.load(SMOKE);
        var known = new java.util.TreeSet<>(names);
        known.add("script:lab-session.script");
        assertEquals(List.copyOf(known), loaded.runner().scenarioNames());
        // The demo adapters return the demo's own run, with each option exactly in its twins.
        var run = ScenarioCatalog.demos().get(1).run(NetworkConditions.FIXED);
        assertEquals(ReplicationScenario.run(RaftScenario.CONFIG, NetworkConditions.FIXED).cluster().network().trace(),
                run.cluster().network().trace());
        var quorum = ScenarioCatalog.demos().get(19).run(NetworkConditions.FIXED);
        assertEquals(StaleLeaderScenario.run(RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true),
                NetworkConditions.FIXED).cluster().network().trace(), quorum.cluster().network().trace());
        assertTrue(quorum.cluster().network().trace().stream().anyMatch(event -> TraceFormat.line(event).contains(" quorum")));
        assertFalse(ScenarioCatalog.demos().get(9).run(NetworkConditions.FIXED).cluster().network().trace().stream()
                .anyMatch(event -> TraceFormat.line(event).contains(" quorum")));
        var twin = ScenarioCatalog.demos().get(8).run(NetworkConditions.FIXED);
        assertEquals(PartitionScenario.run(PartitionScenario.Placement.MAJORITY_LEADER, RaftScenario.CONFIG.withPreVote(true),
                NetworkConditions.FIXED).cluster().network().trace(), twin.cluster().network().trace());
        assertTrue(twin.cluster().network().trace().stream().anyMatch(event -> TraceFormat.line(event).contains("PreVote[")));
        assertFalse(ScenarioCatalog.demos().get(3).run(NetworkConditions.FIXED).cluster().network().trace().stream()
                .anyMatch(event -> TraceFormat.line(event).contains("PreVote[")));
    }

    private void scriptScenariosTakeEachRunsConditions() {
        var script = LabCommands.read("src/test/fixtures/lab-session.script");
        var scenario = ScenarioCatalog.script("script:x", script);
        var conditions = new NetworkConditions(7, 2, 50);
        var run = scenario.run(conditions);
        assertEquals(conditions, run.cluster().network().conditions());
        assertEquals(200L, run.cluster().network().now().ticks());
        // With the script's own (fixed) conditions it is the recorded run.
        var own = scenario.run(NetworkConditions.FIXED);
        assertEquals(LabCommands.render(script).getLast(),
                "# lab actions=7 leaders=term1:n1,term2:n5,term3:n3 converged=" + (own.cluster().converged() ? "yes" : "no")
                        + " invariants=ok");
    }

    private void badPlansAreInvalidInput() {
        assertThrows(IllegalArgumentException.class, () -> ExperimentCommands.load("src/test/fixtures/no-such.plan"));
        assertThrows(IllegalArgumentException.class, () -> ExperimentCommands.load("src/test/fixtures/lab-session.script"));
        Path dir = Path.of("build", "experiment-commands-test");
        try {
            Files.createDirectories(dir);
            Path unknown = dir.resolve("unknown.plan");
            Files.writeString(unknown, "# chronos-experiment/1 name=u\nscenario gossip\nseeds 1\nconditions jitter=0 loss=0\n");
            assertThrows(IllegalArgumentException.class, () -> ExperimentCommands.load(unknown.toString()));
            Path missingScript = dir.resolve("missing-script.plan");
            Files.writeString(missingScript, "# chronos-experiment/1 name=m\nscenario script:none.script\nseeds 1\nconditions jitter=0 loss=0\n");
            assertThrows(IllegalArgumentException.class, () -> ExperimentCommands.load(missingScript.toString()));
        } catch (IOException failed) {
            throw new AssertionError(failed);
        }
    }

    private void reportWritesTablesWithProvenanceAndCharts() {
        Path dir = Path.of("build", "experiment-commands-test", "report");
        try {
            var loaded = ExperimentCommands.load(SMOKE);
            var provenance = new Provenance("abc", "def", "25");
            var lines = ExperimentCommands.report(loaded, dir, provenance);
            assertEquals(4, lines.size());
            String runs = Files.readString(dir.resolve("smoke-runs.csv"), StandardCharsets.UTF_8);
            assertEquals("# chronos-results/1 experiment=smoke runs=16 revision=abc sources=def java=25\n"
                    + ExperimentCommands.csv(loaded), runs);
            List<String> summary = Files.readAllLines(dir.resolve("smoke-summary.csv"), StandardCharsets.UTF_8);
            assertEquals(1 + 1 + 8, summary.size());
            assertTrue(summary.get(1).startsWith("scenario,jitter,loss,runs,events_n,events_mean,"));
            var image = ImageIO.read(dir.resolve("smoke-final_term.png").toFile());
            assertEquals(ExperimentCommands.CHART_WIDTH, image.getWidth());
            // Eleven groups: the report draws the chart wider, so each bar keeps its slot.
            var plan = new StringBuilder("# chronos-experiment/1 name=wide\nscenario raft\nseeds 1\n");
            for (int loss = 0; loss <= 10; loss++) {
                plan.append("conditions jitter=0 loss=").append(loss).append('\n');
            }
            Path widePlan = dir.resolve("wide.plan");
            Files.writeString(widePlan, plan.append("chart final_term\n").toString(), StandardCharsets.UTF_8);
            ExperimentCommands.report(ExperimentCommands.load(widePlan.toString()), dir, provenance);
            assertEquals(ExperimentCommands.chartWidth(11), ImageIO.read(dir.resolve("wide-final_term.png").toFile()).getWidth());
            assertTrue(Files.exists(dir.resolve("smoke-accepted_not_applied.png")));
            // Outside a JAR the build's manifest is absent.
            assertEquals(Provenance.UNKNOWN, Provenance.current().revision());
            var attributes = new java.util.jar.Attributes();
            attributes.putValue("Chronos-Revision", "r1");
            attributes.putValue("Chronos-Source-Digest", "d1");
            assertEquals(new Provenance("r1", "d1", "25"), Provenance.of(attributes, "25"));
            attributes.remove(new java.util.jar.Attributes.Name("Chronos-Source-Digest"));
            assertEquals(new Provenance("r1", Provenance.UNKNOWN, "25"), Provenance.of(attributes, "25"));
        } catch (IOException failed) {
            throw new AssertionError(failed);
        }
    }

    private void chartsShowEachGroupsMeanAndRange() {
        var loaded = ExperimentCommands.load(SMOKE);
        ExperimentPlan plan = loaded.plan();
        var summary = ExperimentRunner.summarize(loaded.runner().run(plan));
        var data = ExperimentCommands.chart(plan, summary, Metric.FINAL_TERM);
        assertEquals("smoke: final_term", data.title());
        assertEquals(8, data.bars().size());
        var first = data.bars().getFirst();
        assertEquals("raft\njitter 0\nloss 0‰", first.label());
        // Long names wrap at - : / so that twins differing only at the end stay apart.
        assertEquals("script:\nelections-only-\nprevote.script", ExperimentCommands.wrap("script:elections-only-prevote.script"));
        assertEquals("script:\nelections-\nonly.script", ExperimentCommands.wrap("script:elections-only.script"));
        assertEquals("partition-\nmajority-leader-\nprevote", ExperimentCommands.wrap("partition-majority-leader-prevote"));
        assertEquals("partition-\nminority-leader", ExperimentCommands.wrap("partition-minority-leader"));
        assertEquals("averyverylongnamewithoutbreaks", ExperimentCommands.wrap("averyverylongnamewithoutbreaks"));
        // Up to ten bars a chart keeps its width; beyond, every bar keeps a ten-bar chart's slot.
        assertEquals(ExperimentCommands.CHART_WIDTH, ExperimentCommands.chartWidth(1));
        assertEquals(ExperimentCommands.CHART_WIDTH, ExperimentCommands.chartWidth(10));
        assertEquals(1320, ExperimentCommands.chartWidth(12));
        assertEquals(2200, ExperimentCommands.chartWidth(20));
        assertEquals("raft\njitter 2\nloss 50‰", data.bars().get(1).label());
        assertEquals(Double.parseDouble(summary.column("final_term_mean").getFirst()), first.value());
        assertEquals(Double.parseDouble(summary.column("final_term_min").getFirst()), first.low());
        assertEquals(Double.parseDouble(summary.column("final_term_max").getFirst()), first.high());
        // A metric with no values in a group (no leader ever) is drawn as an empty bar, labeled.
        var empty = new chronos.experiment.ResultTable(List.of("scenario", "jitter", "loss", "first_leader_tick_mean",
                "first_leader_tick_min", "first_leader_tick_max"), List.of(List.of("s", "0", "0", "", "", "")));
        var bars = ExperimentCommands.chart(plan, empty, Metric.FIRST_LEADER_TICK).bars();
        assertEquals("s\njitter 0\nloss 0‰\n(no data)", bars.getFirst().label());
        assertEquals(0.0, bars.getFirst().value());
    }

    /** The experiment plans and presentation scripts in docs/ are inputs too; they must keep parsing. */
    private void seriesPlansAlsoWriteTimelinesSeriesAndLineCharts() {
        Path dir = Path.of("build", "experiment-commands-test", "series");
        try {
            Files.createDirectories(dir);
            Path planFile = dir.resolve("timed.plan");
            Files.writeString(planFile, "# chronos-experiment/1 name=timed\nscenario raft\nscenario replicate\nseeds 1-2\n"
                    + "conditions jitter=0 loss=0\nconditions jitter=2 loss=50\nseries available\nseries term\n",
                    StandardCharsets.UTF_8);
            var loaded = ExperimentCommands.load(planFile.toString());
            var provenance = new Provenance("abc", "def", "25");
            var lines = ExperimentCommands.report(loaded, dir, provenance);
            // Runs and summary as before, no bar charts, then the timeline, the series, and one line
            // chart per series and conditions.
            assertEquals(2 + 2 + 2 * 2, lines.size());
            String header = "# chronos-results/1 experiment=timed runs=8 revision=abc sources=def java=25\n";
            assertEquals(header + ExperimentCommands.timelineCsv(loaded),
                    Files.readString(dir.resolve("timed-timeline.csv"), StandardCharsets.UTF_8));
            List<String> series = Files.readAllLines(dir.resolve("timed-series.csv"), StandardCharsets.UTF_8);
            assertEquals("scenario,jitter,loss,series,tick,runs,mean,min,max", series.get(1));
            for (String png : List.of("timed-available-j0-l0.png", "timed-available-j2-l50.png", "timed-term-j0-l0.png",
                    "timed-term-j2-l50.png")) {
                assertEquals(ExperimentCommands.CHART_WIDTH, ImageIO.read(dir.resolve(png).toFile()).getWidth());
            }
            // One line per scenario, in plan order, through the sampled means.
            var results = loaded.runner().execute(loaded.plan());
            var data = ExperimentCommands.lines(loaded.plan(), results.series(), Series.TERM,
                    loaded.plan().variations().getFirst());
            assertEquals("timed: term", data.title());
            assertEquals(List.of("raft", "replicate"), data.lines().stream().map(line -> line.label()).toList());
            var raft = data.lines().getFirst().points();
            assertEquals(0.0, raft.getFirst().x());
            assertEquals(10.0, raft.get(1).x() - raft.get(0).x());
            assertEquals(160.0, raft.getLast().x());
            // Each point's height is the sample's mean, not its minimum or maximum.
            var means = new java.util.ArrayList<Double>();
            var mins = new java.util.ArrayList<Double>();
            for (List<String> row : results.series().rows()) {
                if (row.subList(0, 4).equals(List.of("raft", "0", "0", "term"))) {
                    means.add(Double.parseDouble(row.get(6)));
                    mins.add(Double.parseDouble(row.get(7)));
                }
            }
            assertEquals(means, raft.stream().map(point -> point.y()).toList());
            assertFalse(means.equals(mins));
            // A plan with series lines may chart at most eight scenarios; it fails before running.
            Path wide = dir.resolve("wide.plan");
            var text = new StringBuilder("# chronos-experiment/1 name=wide\n");
            for (String demo : List.of("raft", "replicate", "partition-minority-leader", "partition-majority-leader",
                    "stale-leader", "raft-prevote", "replicate-prevote", "stale-leader-prevote", "stale-leader-checkquorum")) {
                text.append("scenario ").append(demo).append('\n');
            }
            Files.writeString(wide, text.append("seeds 1\nconditions jitter=0 loss=0\nseries term\n").toString(),
                    StandardCharsets.UTF_8);
            assertThrows(IllegalArgumentException.class,
                    () -> ExperimentCommands.report(ExperimentCommands.load(wide.toString()), dir, provenance));
            assertFalse(Files.exists(dir.resolve("wide-runs.csv")));
        } catch (IOException failed) {
            throw new AssertionError(failed);
        }
    }

    private void committedPlansAndFigureScriptsStillLoad() {
        String data = "docs/06-experiments/data/";
        assertEquals(List.of("exp-0002.plan", "exp-0011.plan", "exp-0013.plan", "exp-0014.plan", "exp-0015.plan",
                "exp-0016.plan", "exp-0017.plan", "exp-0018.plan"), files(data, ".plan"));
        for (String plan : files(data, ".plan")) {
            ExperimentCommands.load(data + plan);
        }
        String figures = "docs/10-presentation/figures/";
        assertEquals(List.of("elected.script", "healed.script", "split.script"), files(figures, ".script"));
        for (String script : files(figures, ".script")) {
            LabCommands.read(figures + script);
        }
    }

    /** File names (not paths, which differ by platform) in one directory, sorted. */
    private static List<String> files(String directory, String suffix) {
        try (var listing = Files.list(Path.of(directory))) {
            return listing.map(path -> path.getFileName().toString()).filter(name -> name.endsWith(suffix)).sorted()
                    .toList();
        } catch (IOException failed) {
            throw new AssertionError(failed);
        }
    }
}
