package chronos.app;

import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.consensus.SessionPolicy;
import chronos.experiment.ClusterShape;
import chronos.experiment.ExperimentPlan;
import chronos.experiment.ExperimentRunner;
import chronos.experiment.Metric;
import chronos.experiment.Scenario;
import chronos.experiment.ScenarioRun;
import chronos.experiment.Series;
import chronos.experiment.TimeMetric;
import chronos.experiment.Timeline;
import chronos.network.NetworkConditions;
import chronos.network.TraceFormat;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Optional;
import java.util.OptionalLong;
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
                new TestCase("ExperimentCommandsTest.theWriterScriptsCommitFromTheirFirstCommandWithoutLoss", suite::theWriterScriptsCommitFromTheirFirstCommandWithoutLoss),
                new TestCase("ExperimentCommandsTest.seriesPlansAlsoWriteTimelinesSeriesAndLineCharts", suite::seriesPlansAlsoWriteTimelinesSeriesAndLineCharts),
                new TestCase("ExperimentCommandsTest.demosRunOnAPlansClusterKeepingTheirOptions", suite::demosRunOnAPlansClusterKeepingTheirOptions),
                new TestCase("ExperimentCommandsTest.scriptsRunOnAPlansClusterKeepingLatencyAndOptions", suite::scriptsRunOnAPlansClusterKeepingLatencyAndOptions),
                new TestCase("ExperimentCommandsTest.clusterPlansWriteClusterColumnsAndChartsPerCluster", suite::clusterPlansWriteClusterColumnsAndChartsPerCluster),
                new TestCase("ExperimentCommandsTest.aClusterEqualToEachScenariosOwnChangesNoRun", suite::aClusterEqualToEachScenariosOwnChangesNoRun),
                new TestCase("ExperimentCommandsTest.clustersWithALatencyReplaceEveryScenariosOwn", suite::clustersWithALatencyReplaceEveryScenariosOwn),
                new TestCase("ExperimentCommandsTest.aLatencyEqualToEachScenariosOwnChangesNoRun", suite::aLatencyEqualToEachScenariosOwnChangesNoRun),
                new TestCase("ExperimentCommandsTest.latencyPlansTagChartsAndCaptions", suite::latencyPlansTagChartsAndCaptions),
                new TestCase("ExperimentCommandsTest.driftPlansLabelChartsAndNameLineCharts", suite::driftPlansLabelChartsAndNameLineCharts)
        );
    }

    /** The catalog's demo with this name. */
    private static Scenario demo(String name) {
        return ScenarioCatalog.demos().stream().filter(scenario -> scenario.name().equals(name)).findFirst().orElseThrow();
    }

    /** A scenario's run on its own cluster, as in a plan without {@code cluster} lines. */
    private static ScenarioRun own(Scenario scenario, NetworkConditions conditions) {
        return scenario.run(conditions, scenario.shape());
    }

    private void catalogNamesTheDemosAndResolvesScripts() {
        // Forty-five demos in each of eight configurations, in this order; the vote lease's four last (ADR-0021).
        // The serializable readers demo follows the follower one (ADR-0035), and the six read-back demos the readers
        // demos, -seen before the configuration's suffixes (ADR-0036).
        // The automatic and down-server handover demos follow handover-lost-target (ADR-0033).
        // The FIFO pipeline demos follow the plain ones (ADR-0028), -fifo before the configuration's suffixes, and the
        // sessions demos with retried session requests follow the plain ones (ADR-0030), -retried likewise.
        // The ten drift demos follow them in the six configurations with a vote rule (ADR-0024), with the six of the
        // followers' clocks after them (ADR-0029), then the two readers demos with read batching in every
        // configuration, -batchreads after the configuration's suffixes (ADR-0027), then the two catch-up demos with
        // AppendEntries anchored at the snapshot, -anchor likewise (ADR-0034). catch-up-wide follows catch-up.
        var names = new java.util.ArrayList<String>();
        for (String suffix : List.of("", "-prevote", "-checkquorum", "-prevote-checkquorum", "-leasevote",
                "-prevote-leasevote", "-checkquorum-leasevote", "-prevote-checkquorum-leasevote")) {
            for (String demo : List.of("raft", "replicate", "partition-minority-leader", "partition-majority-leader",
                    "stale-leader", "client-at-most-once", "client-at-least-once", "client-exactly-once",
                    "stale-read-local", "stale-read-read-index", "handover-transfer", "handover-crash",
                    "handover-lost-target", "handover-auto", "handover-down-target", "handover-down-auto", "catch-up",
                    "catch-up-wide", "membership-add", "membership-remove",
                    "membership-remove-leader", "membership-add-ahead", "membership-replace",
                    "membership-replace-joint", "pipeline-1", "pipeline-2", "pipeline-4", "pipeline-8",
                    "pipeline-1-fifo", "pipeline-2-fifo", "pipeline-4-fifo", "pipeline-8-fifo", "readers-read-index", "readers-follower",
                    "readers-serializable", "read-back-read-index", "read-back-follower", "read-back-serializable",
                    "read-back-read-index-seen", "read-back-follower-seen", "read-back-serializable-seen",
                    "sessions-stop", "sessions-reregister",
                    "sessions-stop-retried", "sessions-reregister-retried")) {
                names.add(demo + suffix);
            }
            if (suffix.contains("prevote") || suffix.contains("leasevote")) {
                for (String mode : List.of("read-index", "lease")) {
                    for (int rate : List.of(1000, 950, 500, 250, 100)) {
                        names.add("drift-" + mode + "-" + rate + suffix);
                    }
                }
                for (String mode : List.of("read-index", "lease")) {
                    for (int rate : List.of(1100, 2000, 4000)) {
                        names.add("drift-" + mode + "-followers-" + rate + suffix);
                    }
                }
            }
            for (String mode : List.of("read-index", "follower")) {
                names.add("readers-" + mode + suffix + "-batchreads");
            }
            names.add("catch-up" + suffix + "-anchor");
            names.add("catch-up-wide" + suffix + "-anchor");
            // ADR-0038: the power-loss demos last in every configuration.
            names.add("power-loss-writes" + suffix);
            names.add("power-loss-election" + suffix);
        }
        assertEquals(names, ScenarioCatalog.demos().stream().map(scenario -> scenario.name()).toList());
        var loaded = ExperimentCommands.load(SMOKE);
        var known = new java.util.TreeSet<>(names);
        known.add("script:lab-session.script");
        assertEquals(List.copyOf(known), loaded.runner().scenarioNames());
        // The demo adapters return the demo's own run, with each option exactly in its twins.
        var run = own(demo("replicate"), NetworkConditions.FIXED);
        assertEquals(ReplicationScenario.run(RaftScenario.CONFIG, NetworkConditions.FIXED).cluster().network().trace(),
                run.cluster().network().trace());
        var quorum = own(demo("stale-leader-prevote-checkquorum"), NetworkConditions.FIXED);
        assertEquals(StaleLeaderScenario.run(RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true),
                NetworkConditions.FIXED).cluster().network().trace(), quorum.cluster().network().trace());
        assertTrue(quorum.cluster().network().trace().stream().anyMatch(event -> TraceFormat.line(event).contains(" quorum")));
        assertFalse(own(demo("stale-leader-prevote"), NetworkConditions.FIXED).cluster().network().trace().stream()
                .anyMatch(event -> TraceFormat.line(event).contains(" quorum")));
        // ADR-0028: a FIFO pipeline demo is the pipeline demo with a FIFO client.
        var conditions = new NetworkConditions(1, 2, 0);
        assertEquals(PipelineScenario.run(4, true, RaftScenario.NODES, RaftScenario.LATENCY, RaftScenario.CONFIG.withPreVote(true),
                conditions).cluster().network().trace(), own(demo("pipeline-4-fifo-prevote"), conditions).cluster().network().trace());
        // ADR-0036: a -seen read-back demo is the read-back demo whose clients track what they have seen.
        assertEquals(ReadBackScenario.run(ReadMode.SERIALIZABLE, true, RaftScenario.NODES, chronos.network.Mesh.uniform(2),
                RaftScenario.CONFIG.withPreVote(true), conditions).cluster().network().trace(),
                own(demo("read-back-serializable-seen-prevote"), conditions).cluster().network().trace());
        var twin = own(demo("partition-majority-leader-prevote"), NetworkConditions.FIXED);
        assertEquals(PartitionScenario.run(PartitionScenario.Placement.MAJORITY_LEADER, RaftScenario.CONFIG.withPreVote(true),
                NetworkConditions.FIXED).cluster().network().trace(), twin.cluster().network().trace());
        assertTrue(twin.cluster().network().trace().stream().anyMatch(event -> TraceFormat.line(event).contains("PreVote[")));
        assertFalse(own(demo("partition-majority-leader"), NetworkConditions.FIXED).cluster().network().trace().stream()
                .anyMatch(event -> TraceFormat.line(event).contains("PreVote[")));
        // ADR-0021: a lease twin is the demo's own run with the vote lease, and the lease changes the removal's run.
        var leased = own(demo("membership-remove-leasevote"), NetworkConditions.FIXED);
        assertEquals(MembershipScenario.run(MembershipScenario.Variant.REMOVE, RaftScenario.CONFIG.withVoteLease(true),
                NetworkConditions.FIXED).cluster().network().trace(), leased.cluster().network().trace());
        assertFalse(leased.cluster().network().trace().equals(
                own(demo("membership-remove"), NetworkConditions.FIXED).cluster().network().trace()));
        // ADR-0029: a followers demo is the drift demo with the followers' clocks changed, not the leader's.
        var fast = own(demo("drift-lease-followers-2000-prevote"), conditions);
        assertEquals(DriftScenario.run(ReadMode.LEASE, DriftScenario.Clock.FOLLOWERS, 2000, RaftScenario.NODES,
                RaftScenario.LATENCY, RaftScenario.CONFIG.withPreVote(true), conditions).cluster().network().trace(),
                fast.cluster().network().trace());
        assertFalse(fast.cluster().network().trace().equals(DriftScenario.run(ReadMode.LEASE, DriftScenario.Clock.LEADER,
                2000, RaftScenario.NODES, RaftScenario.LATENCY, RaftScenario.CONFIG.withPreVote(true), conditions)
                .cluster().network().trace()));
    }

    private void scriptScenariosTakeEachRunsConditions() {
        var script = LabCommands.read("src/test/fixtures/lab-session.script");
        var scenario = ScenarioCatalog.script("script:x", script);
        var conditions = new NetworkConditions(7, 2, 50);
        var run = own(scenario, conditions);
        assertEquals(conditions, run.cluster().network().conditions());
        assertEquals(200L, run.cluster().network().now().ticks());
        // With the script's own (fixed) conditions it is the recorded run.
        var own = own(scenario, NetworkConditions.FIXED);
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
            // ADR-0030: a bound on open sessions needs clients that register: the sessions demos' always do, a lab
            // script's only with clients and a session timeout, the other demos' never.
            String bounded = "cluster nodes=5 timeout=20-40 heartbeat=8 expiry=0 maxsessions=2\nseeds 1\nconditions jitter=0 loss=0\n";
            Path noClients = dir.resolve("bound-without-sessions.plan");
            Files.writeString(noClients, "# chronos-experiment/1 name=b\nscenario raft\nscenario pipeline-4\n" + bounded);
            assertEquals("Cluster nodes=5 timeout=20-40 heartbeat=8 expiry=0 maxsessions=2 bounds open sessions (ADR-0030),"
                    + " but no scenario in the plan has clients that register: the sessions-* scenarios do, and scripts"
                    + " with clients and expiry=T", assertThrows(IllegalArgumentException.class,
                    () -> ExperimentCommands.load(noClients.toString())).getMessage());
            Files.copy(Path.of("src/test/fixtures/lab-session.script"), dir.resolve("lab-session.script"),
                    java.nio.file.StandardCopyOption.REPLACE_EXISTING);
            Path script = dir.resolve("bound-script.plan");
            Files.writeString(script, "# chronos-experiment/1 name=s\nscenario sessions-stop\nscenario script:lab-session.script\n"
                    + bounded);
            assertEquals("Cluster nodes=5 timeout=20-40 heartbeat=8 expiry=0 maxsessions=2 bounds open sessions (ADR-0030),"
                    + " but script:lab-session.script has no clients that register under it: lab clients register only"
                    + " with expiry=T", assertThrows(IllegalArgumentException.class,
                    () -> ExperimentCommands.load(script.toString())).getMessage());
            Path sessions = dir.resolve("bound-sessions.plan");
            Files.writeString(sessions, "# chronos-experiment/1 name=k\nscenario sessions-stop\nscenario raft\n" + bounded);
            assertEquals(List.of("sessions-stop", "raft"), ExperimentCommands.load(sessions.toString()).plan().scenarios());
            // The script's clients register under the cluster line's timeout, not the script's own: lab-clients.script
            // names no expiry, so it registers under expiry=40, and a script without clients never registers.
            Files.copy(Path.of("src/test/fixtures/lab-clients.script"), dir.resolve("lab-clients.script"),
                    java.nio.file.StandardCopyOption.REPLACE_EXISTING);
            String timed = bounded.replace("expiry=0", "expiry=40");
            Path clientsScript = dir.resolve("bound-clients-script.plan");
            Files.writeString(clientsScript, "# chronos-experiment/1 name=c\nscenario script:lab-clients.script\n" + timed);
            assertEquals(List.of("script:lab-clients.script"), ExperimentCommands.load(clientsScript.toString()).plan()
                    .scenarios());
            Path timedNoClients = dir.resolve("bound-timed-script.plan");
            Files.writeString(timedNoClients, "# chronos-experiment/1 name=t\nscenario sessions-stop\n"
                    + "scenario script:lab-session.script\n" + timed);
            assertEquals("Cluster nodes=5 timeout=20-40 heartbeat=8 expiry=40 maxsessions=2 bounds open sessions (ADR-0030),"
                    + " but script:lab-session.script has no clients that register under it: lab clients register only"
                    + " with expiry=T", assertThrows(IllegalArgumentException.class,
                    () -> ExperimentCommands.load(timedNoClients.toString())).getMessage());
            // A bound of 0 bounds nothing, so it needs no registering client.
            Path unbounded = dir.resolve("unbounded.plan");
            Files.writeString(unbounded, "# chronos-experiment/1 name=u\nscenario raft\n"
                    + bounded.replace("maxsessions=2", "maxsessions=0"));
            assertEquals(List.of("raft"), ExperimentCommands.load(unbounded.toString()).plan().scenarios());
            // A script that bounds open sessions itself keeps its bound on a line without maxsessions=, so a line with
            // expiry=0 is refused before anything runs; one with a timeout, or with maxsessions=0, loads.
            Files.writeString(dir.resolve("bounded.script"), "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8"
                    + " seed=0 jitter=0 loss=0 expiry=40 maxsessions=2 clients=2\nt=50 command n6 x=1\nt=240 end\n");
            String untimed = "cluster nodes=5 timeout=20-40 heartbeat=8 expiry=0\nseeds 1\nconditions jitter=0 loss=0\n";
            Path ownBound = dir.resolve("own-bound.plan");
            Files.writeString(ownBound, "# chronos-experiment/1 name=o\nscenario sessions-stop\nscenario script:bounded.script\n"
                    + untimed);
            assertEquals("Cluster nodes=5 timeout=20-40 heartbeat=8 expiry=0 sets expiry=0, but script:bounded.script bounds"
                    + " open sessions with maxsessions=2, which needs expiry=T in the lab (ADR-0030)",
                    assertThrows(IllegalArgumentException.class, () -> ExperimentCommands.load(ownBound.toString()))
                            .getMessage());
            Path ownBoundTimed = dir.resolve("own-bound-timed.plan");
            Files.writeString(ownBoundTimed, "# chronos-experiment/1 name=p\nscenario script:bounded.script\n"
                    + untimed.replace("expiry=0", "expiry=30"));
            assertEquals(List.of("script:bounded.script"), ExperimentCommands.load(ownBoundTimed.toString()).plan()
                    .scenarios());
            Path ownBoundLifted = dir.resolve("own-bound-lifted.plan");
            Files.writeString(ownBoundLifted, "# chronos-experiment/1 name=q\nscenario script:bounded.script\n"
                    + untimed.replace("expiry=0", "expiry=0 maxsessions=0"));
            assertEquals(List.of("script:bounded.script"), ExperimentCommands.load(ownBoundLifted.toString()).plan()
                    .scenarios());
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
        var summary = ExperimentRunner.summarize(plan, loaded.runner().run(plan));
        var data = ExperimentCommands.chart(plan, summary, Metric.FINAL_TERM, Optional.empty());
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
        var bars = ExperimentCommands.chart(plan, empty, Metric.FIRST_LEADER_TICK, Optional.empty()).bars();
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
            // Runs and summary as before, no bar charts, then the timeline, its summary (ADR-0015), the
            // series, and one line chart per series and conditions.
            assertEquals(2 + 3 + 2 * 2, lines.size());
            String header = "# chronos-results/1 experiment=timed runs=8 revision=abc sources=def java=25\n";
            assertEquals(header + ExperimentCommands.timelineCsv(loaded),
                    Files.readString(dir.resolve("timed-timeline.csv"), StandardCharsets.UTF_8));
            List<String> timelineSummary = Files.readAllLines(dir.resolve("timed-timeline-summary.csv"), StandardCharsets.UTF_8);
            assertEquals(header.strip(), timelineSummary.getFirst());
            assertEquals("scenario,jitter,loss,runs,unavailable_ticks_n,unavailable_ticks_mean,unavailable_ticks_min,"
                    + "unavailable_ticks_max,stale_ticks_n,stale_ticks_mean,stale_ticks_min,stale_ticks_max,settled_tick_n,"
                    + "settled_tick_mean,settled_tick_min,settled_tick_max", timelineSummary.get(1));
            assertEquals(1 + 1 + 4, timelineSummary.size());
            assertEquals(ExperimentRunner.summarizeTimelines(loaded.plan(), loaded.runner().execute(loaded.plan()).timelines())
                    .toCsv(), String.join("\n", timelineSummary.subList(1, timelineSummary.size())) + "\n");
            List<String> series = Files.readAllLines(dir.resolve("timed-series.csv"), StandardCharsets.UTF_8);
            assertEquals("scenario,jitter,loss,series,tick,runs,mean,min,max", series.get(1));
            for (String png : List.of("timed-available-j0-l0.png", "timed-available-j2-l50.png", "timed-term-j0-l0.png",
                    "timed-term-j2-l50.png")) {
                assertEquals(ExperimentCommands.CHART_WIDTH, ImageIO.read(dir.resolve(png).toFile()).getWidth());
            }
            // One line per scenario, in plan order, through the sampled means.
            var results = loaded.runner().execute(loaded.plan());
            var data = ExperimentCommands.lines(loaded.plan(), results.series(), Series.TERM,
                    loaded.plan().variations().getFirst(), Optional.empty());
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
                "exp-0016.plan", "exp-0017.plan", "exp-0018.plan", "exp-0019.plan", "exp-0020.plan", "exp-0021-long.plan",
                "exp-0021-short.plan", "exp-0022.plan", "exp-0023-base.plan", "exp-0023-checkquorum.plan", "exp-0024.plan",
                "exp-0025-addition.plan", "exp-0025-removal.plan", "exp-0026-pipeline.plan",
                "exp-0026-readers.plan", "exp-0027.plan", "exp-0028.plan", "exp-0029.plan", "exp-0030.plan",
                "exp-0031-readers.plan", "exp-0032-pipeline.plan", "exp-0033-drift.plan", "exp-0033-followers.plan",
                "exp-0034-bound.plan", "exp-0034-retries.plan", "exp-0035-dense.plan", "exp-0035-load.plan",
                "exp-0036-ahead.plan", "exp-0036-replace.plan", "exp-0037-base.plan", "exp-0037-checkquorum.plan",
                "exp-0037-down.plan", "exp-0037-leasevote.plan", "exp-0038-anchor.plan", "exp-0038-sizes.plan",
                "exp-0039-control.plan", "exp-0039-regions.plan", "exp-0040-read-back.plan", "exp-0041.plan",
                "exp-0042-control.plan", "exp-0042-cost.plan", "exp-0042-power.plan"),
                files(data, ".plan"));
        for (String plan : files(data, ".plan")) {
            ExperimentCommands.load(data + plan);
        }
        String figures = "docs/10-presentation/figures/";
        assertEquals(List.of("elected.script", "healed.script", "split.script"), files(figures, ".script"));
        for (String script : files(figures, ".script")) {
            LabCommands.read(figures + script);
        }
    }

    private void demosRunOnAPlansClusterKeepingTheirOptions() {
        // Each demo's own cluster is the demos' five nodes and timing; each needs a size its faults make sense on.
        var all = ScenarioCatalog.demos();
        assertEquals(new ClusterShape(5, 20, 40, 8), ScenarioCatalog.DEMO_SHAPE);
        for (Scenario demo : all) {
            assertEquals(ScenarioCatalog.DEMO_SHAPE, demo.shape());
        }
        // The drift demos (ADR-0024) and the readers demos with read batching (ADR-0027) need three; the others come in
        // blocks of forty-five per configuration, the four FIFO pipeline demos (ADR-0028) after the plain ones, the
        // serializable readers demo (ADR-0035) after the follower one, the six read-back demos (ADR-0036) after the
        // readers demos, and the sessions demos with retried session requests (ADR-0030) after the plain ones.
        assertEquals(96L, all.stream().filter(demo -> demo.name().startsWith("drift-")).count());
        assertTrue(all.stream().filter(demo -> demo.name().startsWith("drift-")).allMatch(demo -> demo.minimumNodes() == 3));
        assertEquals(16L, all.stream().filter(demo -> demo.name().endsWith("-batchreads")).count());
        assertTrue(all.stream().filter(demo -> demo.name().endsWith("-batchreads")).allMatch(demo -> demo.minimumNodes() == 3));
        // ADR-0034: the anchored catch-up demos need three, like the others.
        assertEquals(16L, all.stream().filter(demo -> demo.name().endsWith("-anchor")).count());
        assertTrue(all.stream().filter(demo -> demo.name().endsWith("-anchor")).allMatch(demo -> demo.minimumNodes() == 3));
        // ADR-0038: the power-loss demos need three.
        assertEquals(16L, all.stream().filter(demo -> demo.name().startsWith("power-loss-")).count());
        assertTrue(all.stream().filter(demo -> demo.name().startsWith("power-loss-")).allMatch(demo -> demo.minimumNodes() == 3));
        var demos = all.stream().filter(demo -> !demo.name().startsWith("drift-") && !demo.name().endsWith("-batchreads")
                && !demo.name().endsWith("-anchor") && !demo.name().startsWith("power-loss-")).toList();
        assertEquals(List.of(3, 3, 5, 5, 3, 3, 3, 3, 3, 3, 3, 3, 5, 3, 5, 5, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
                3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3), demos.subList(0, 45).stream().map(Scenario::minimumNodes).toList());
        assertEquals(8 * 45, demos.size());
        for (int config = 1; config < 8; config++) {
            assertEquals(demos.subList(0, 45).stream().map(Scenario::minimumNodes).toList(),
                    demos.subList(45 * config, 45 * config + 45).stream().map(Scenario::minimumNodes).toList());
        }
        // On a plan's cluster a demo takes its nodes and timing, and keeps its PreVote and CheckQuorum.
        var conditions = new NetworkConditions(3, 1, 100);
        var seven = new ClusterShape(7, 30, 50, 12);
        var timing = new RaftConfig(30, 50, 12);
        assertEquals(RaftScenario.run(7, RaftScenario.LATENCY, timing.withPreVote(true).withCheckQuorum(true), conditions).cluster().network()
                .trace(), demo("raft-prevote-checkquorum").run(conditions, seven).cluster().network().trace());
        assertEquals(ReplicationScenario.run(7, RaftScenario.LATENCY, timing, conditions).cluster().network().trace(),
                demo("replicate").run(conditions, seven).cluster().network().trace());
        assertEquals(PartitionScenario.run(PartitionScenario.Placement.MINORITY_LEADER, 7, RaftScenario.LATENCY, timing.withPreVote(true),
                conditions).cluster().network().trace(), demo("partition-minority-leader-prevote").run(conditions, seven).cluster().network().trace());
        assertEquals(PartitionScenario.run(PartitionScenario.Placement.MAJORITY_LEADER, 7, RaftScenario.LATENCY, timing.withCheckQuorum(true),
                conditions).cluster().network().trace(), demo("partition-majority-leader-checkquorum").run(conditions, seven).cluster().network().trace());
        assertEquals(StaleLeaderScenario.run(7, RaftScenario.LATENCY, timing.withCheckQuorum(true), conditions).cluster().network().trace(),
                demo("stale-leader-checkquorum").run(conditions, seven).cluster().network().trace());
        for (var mode : chronos.consensus.RaftClient.Mode.values()) {
            assertEquals(ClientScenario.run(mode, 7, RaftScenario.LATENCY, timing.withPreVote(true), conditions).cluster().network().trace(),
                    demo("client-" + mode.label() + "-prevote").run(conditions, seven).cluster().network().trace());
            assertEquals(ClientScenario.run(mode, RaftScenario.CONFIG, NetworkConditions.FIXED).cluster().network().trace(),
                    own(demo("client-" + mode.label()), NetworkConditions.FIXED).cluster().network().trace());
        }
        assertEquals(7, demo("stale-leader-checkquorum").run(conditions, seven).cluster().members().size());
        // ADR-0020: a cluster's snapshot threshold replaces the demo's 0; without one the demo keeps it.
        assertEquals(CatchUpScenario.run(7, RaftScenario.LATENCY, timing.withCheckQuorum(true).withSnapshotThreshold(4),
                conditions).cluster().network().trace(),
                demo("catch-up-checkquorum").run(conditions, seven.withSnapshot(4)).cluster().network().trace());
        assertEquals(CatchUpScenario.run(7, RaftScenario.LATENCY, timing, conditions).cluster().network().trace(),
                demo("catch-up").run(conditions, seven).cluster().network().trace());
        assertThrows(IllegalArgumentException.class, () -> demo("catch-up").run(conditions, new ClusterShape(2, 20, 40, 8)));
        // ADR-0021: the membership demos keep the vote lease on a plan's cluster.
        assertEquals(MembershipScenario.run(MembershipScenario.Variant.ADD, 7, RaftScenario.LATENCY,
                timing.withVoteLease(true), conditions).cluster().network().trace(),
                demo("membership-add-leasevote").run(conditions, seven).cluster().network().trace());
        assertThrows(IllegalArgumentException.class,
                () -> demo("membership-remove-leader").run(conditions, new ClusterShape(2, 20, 40, 8)));
        // ADR-0023: the sessions demos expire after 60 ticks on any plan's cluster unless it names a timeout, 0
        // included; another demo takes a cluster's timeout too.
        var sessionsTiming = timing.withPreVote(true);
        assertEquals(SessionsScenario.run(SessionPolicy.AfterExpiry.STOP, 7, RaftScenario.LATENCY,
                sessionsTiming.withSessionTimeout(SessionsScenario.EXPIRY), conditions).cluster().network().trace(),
                demo("sessions-stop-prevote").run(conditions, seven).cluster().network().trace());
        assertEquals(SessionsScenario.run(SessionPolicy.AfterExpiry.REREGISTER, 7, RaftScenario.LATENCY,
                timing.withSessionTimeout(0), conditions).cluster().network().trace(),
                demo("sessions-reregister").run(conditions, seven.withExpiry(0)).cluster().network().trace());
        assertEquals(SessionsScenario.run(SessionPolicy.AfterExpiry.STOP, RaftScenario.CONFIG.withSessionTimeout(60),
                NetworkConditions.FIXED).cluster().network().trace(),
                own(demo("sessions-stop"), NetworkConditions.FIXED).cluster().network().trace());
        // ADR-0030: the -retried demos retry their clients' session requests on a plan's cluster, which may bound the
        // open sessions. A plan's sessions-stop-retried at expiry=60 runs what the command line's sessions stop
        // retried=on expiry=60 runs, drift included (EXP-0034 counts lost sessions from the command line).
        var drifting = new NetworkConditions(7, 1, 50, 47);
        assertEquals(SessionsScenario.run(SessionPolicy.AfterExpiry.STOP, true, RaftScenario.NODES, RaftScenario.LATENCY,
                RaftScenario.CONFIG.withSessionTimeout(60), drifting).cluster().network().trace(),
                demo("sessions-stop-retried").run(drifting, ScenarioCatalog.DEMO_SHAPE.withExpiry(60)).cluster().network()
                        .trace());
        assertEquals(SessionsScenario.run(SessionPolicy.AfterExpiry.STOP, true, RaftScenario.NODES, RaftScenario.LATENCY,
                ChronosApplication.sessionsOptions(List.of("expiry=60", "seed=7", "jitter=1", "loss=50", "drift=47"))
                        .config(), ChronosApplication.sessionsOptions(List.of("expiry=60", "seed=7", "jitter=1", "loss=50",
                        "drift=47")).conditions()).cluster().network().trace(),
                demo("sessions-stop-retried").run(drifting, ScenarioCatalog.DEMO_SHAPE.withExpiry(60)).cluster().network()
                        .trace());
        assertEquals(SessionsScenario.run(SessionPolicy.AfterExpiry.REREGISTER, true, 7, RaftScenario.LATENCY,
                timing.withSessionTimeout(0).withMaxSessions(4), conditions).cluster().network().trace(),
                demo("sessions-reregister-retried").run(conditions, seven.withExpiry(0).withMaxSessions(4)).cluster()
                        .network().trace());
        assertEquals(PipelineScenario.run(2, 7, RaftScenario.LATENCY, timing.withSessionTimeout(30), conditions).cluster()
                .network().trace(), demo("pipeline-2").run(conditions, seven.withExpiry(30)).cluster().network().trace());
        // The cluster is used, not ignored: three nodes give a different run than five.
        var three = demo("raft").run(conditions, new ClusterShape(3, 20, 40, 8));
        assertEquals(3, three.cluster().members().size());
        assertFalse(three.cluster().network().trace().equals(own(demo("raft"), conditions).cluster().network().trace()));
        // A demo on too few nodes fails explicitly instead of running a schedule that means nothing.
        assertThrows(IllegalArgumentException.class, () -> demo("partition-minority-leader").run(conditions, new ClusterShape(4, 20, 40, 8)));
        assertThrows(IllegalArgumentException.class, () -> demo("stale-leader").run(conditions, new ClusterShape(2, 20, 40, 8)));
    }

    private void scriptsRunOnAPlansClusterKeepingLatencyAndOptions() {
        // ADR-0022: a script with clients keeps them, its read mode, and its window, on its own number of servers
        // only, since clients are numbered after the servers.
        var withClients = LabScript.parse("# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0"
                + " loss=0 clients=1 reads=follower window=2\nt=50 command n6 x=1\nt=60 command n6 ?x\nt=100 end\n");
        var clientScenario = ScenarioCatalog.script("script:c", withClients);
        assertEquals(1, clientScenario.minimumNodes());
        var onOwn = clientScenario.run(NetworkConditions.FIXED, new ClusterShape(5, 30, 50, 10));
        assertEquals(2, onOwn.cluster().clients().get(new chronos.core.NodeId(6)).policy().window());
        assertEquals(2, onOwn.cluster().clients().get(new chronos.core.NodeId(6)).operations().size());
        assertThrows(IllegalArgumentException.class,
                () -> clientScenario.run(NetworkConditions.FIXED, new ClusterShape(7, 20, 40, 8)));
        // Even a script whose actions would still be valid there: on seven servers its client n6 would be a server.
        var writes = ScenarioCatalog.script("script:w", LabScript.parse("# chronos-lab/1 nodes=5 latency=2 timeout=20-40"
                + " heartbeat=8 seed=0 jitter=0 loss=0 clients=1\nt=50 command n6 x=1\nt=100 end\n"));
        assertEquals(1, writes.run(NetworkConditions.FIXED, new ClusterShape(5, 20, 40, 8)).cluster().clients().size());
        assertThrows(IllegalArgumentException.class,
                () -> writes.run(NetworkConditions.FIXED, new ClusterShape(7, 20, 40, 8)));
        // ADR-0026: so does a script with spares, numbered after the members.
        var spares = ScenarioCatalog.script("script:s", LabScript.parse("# chronos-lab/1 nodes=5 latency=2 timeout=20-40"
                + " heartbeat=8 seed=0 jitter=0 loss=0 spares=1\nt=40 add n1 n6\nt=100 end\n"));
        assertEquals(List.of(new chronos.core.NodeId(1), new chronos.core.NodeId(2), new chronos.core.NodeId(3),
                new chronos.core.NodeId(4), new chronos.core.NodeId(5), new chronos.core.NodeId(6)),
                List.copyOf(spares.run(NetworkConditions.FIXED, new ClusterShape(5, 20, 40, 8)).cluster().committedMembership()
                        .members()));
        assertThrows(IllegalArgumentException.class,
                () -> spares.run(NetworkConditions.FIXED, new ClusterShape(7, 20, 40, 8)));
        var text = "# chronos-lab/1 nodes=5 latency=3 timeout=25-45 heartbeat=6 seed=0 jitter=0 loss=0 prevote=on\n"
                + "t=60 crash n4\nt=120 end\n";
        LabScript script = LabScript.parse(text);
        var scenario = ScenarioCatalog.script("script:s", script);
        // Its own cluster is its header's nodes and timing; it needs the highest node its actions name.
        assertEquals(new ClusterShape(5, 25, 45, 6), scenario.shape());
        assertEquals(4, scenario.minimumNodes());
        var conditions = new NetworkConditions(9, 0, 50);
        var shape = new ClusterShape(4, 20, 30, 5);
        var expected = LabSession.replay(new LabScript(new LabSetup(4, 3, new RaftConfig(20, 30, 5).withPreVote(true),
                conditions), script.actions(), script.end()));
        var run = scenario.run(conditions, shape);
        assertEquals(expected.cluster().network().trace(), run.cluster().network().trace());
        assertEquals(4, run.cluster().members().size());
        assertEquals(3L, run.cluster().network().topology().latency(new chronos.core.NodeId(1),
                new chronos.core.NodeId(2)).orElseThrow());
        assertThrows(IllegalArgumentException.class, () -> scenario.run(conditions, new ClusterShape(3, 20, 30, 5)));
    }

    private void clusterPlansWriteClusterColumnsAndChartsPerCluster() {
        Path dir = Path.of("build", "experiment-commands-test", "clusters");
        try {
            Files.createDirectories(dir);
            Path planFile = dir.resolve("shaped.plan");
            Files.writeString(planFile, "# chronos-experiment/1 name=shaped\nscenario raft\nscenario raft-prevote\n"
                    + "cluster nodes=3 timeout=20-40 heartbeat=8\ncluster nodes=5 timeout=20-40 heartbeat=12\nseeds 1-2\n"
                    + "conditions jitter=0 loss=0\nconditions jitter=0 loss=100\nchart leader_terms\nseries available\n",
                    StandardCharsets.UTF_8);
            var loaded = ExperimentCommands.load(planFile.toString());
            var provenance = new Provenance("abc", "def", "25");
            var lines = ExperimentCommands.report(loaded, dir, provenance);
            // Runs, summary, one bar chart per cluster, the timeline, its summary, the series, and one line
            // chart per series, cluster, and conditions.
            assertEquals(2 + 2 + 3 + 2 * 2, lines.size());
            List<String> runs = Files.readAllLines(dir.resolve("shaped-runs.csv"), StandardCharsets.UTF_8);
            assertEquals(1 + 1 + 2 * 2 * 2 * 2, runs.size());
            assertTrue(runs.get(1).startsWith("scenario,nodes,timeout_min,timeout_max,heartbeat,seed,jitter,loss,events,"));
            assertEquals("raft,3,20,40,8,1,0,0,", runs.get(2).substring(0, "raft,3,20,40,8,1,0,0,".length()));
            assertTrue(runs.get(6).startsWith("raft,5,20,40,12,1,0,0,"));
            assertTrue(runs.get(10).startsWith("raft-prevote,3,20,40,8,1,0,0,"));
            List<String> summary = Files.readAllLines(dir.resolve("shaped-summary.csv"), StandardCharsets.UTF_8);
            assertTrue(summary.get(1).startsWith("scenario,nodes,timeout_min,timeout_max,heartbeat,jitter,loss,runs,"));
            assertEquals(1 + 1 + 8, summary.size());
            List<String> timelineSummary = Files.readAllLines(dir.resolve("shaped-timeline-summary.csv"),
                    StandardCharsets.UTF_8);
            assertTrue(timelineSummary.get(1).startsWith("scenario,nodes,timeout_min,timeout_max,heartbeat,jitter,loss,runs,"));
            List<String> series = Files.readAllLines(dir.resolve("shaped-series.csv"), StandardCharsets.UTF_8);
            assertEquals("scenario,nodes,timeout_min,timeout_max,heartbeat,jitter,loss,series,tick,runs,mean,min,max",
                    series.get(1));
            for (String png : List.of("shaped-leader_terms-n3-t20-40-h8.png", "shaped-leader_terms-n5-t20-40-h12.png",
                    "shaped-available-n3-t20-40-h8-j0-l0.png", "shaped-available-n5-t20-40-h12-j0-l100.png")) {
                assertEquals(ExperimentCommands.CHART_WIDTH, ImageIO.read(dir.resolve(png).toFile()).getWidth());
            }
            assertFalse(Files.exists(dir.resolve("shaped-leader_terms.png")));
            // A cluster's bar chart has that cluster's groups only, and says which cluster it is.
            ExperimentPlan plan = loaded.plan();
            var results = loaded.runner().execute(plan);
            var allGroups = ExperimentRunner.summarize(plan, results.runs());
            var three = Optional.of(plan.clusters().getFirst());
            var bars = ExperimentCommands.chart(plan, allGroups, Metric.LEADER_TERMS, three);
            assertEquals(4, bars.bars().size());
            assertTrue(bars.valueLabel().startsWith("cluster nodes=3 timeout=20-40 heartbeat=8; mean per group"));
            // Groups 0, 1, 4, and 5 of the summary are the three-node ones.
            assertEquals(Double.parseDouble(allGroups.column("leader_terms_mean").get(4)), bars.bars().get(2).value());
            // A cluster's line chart has one line per scenario through that cluster's samples.
            var data = ExperimentCommands.lines(plan, results.series(), Series.AVAILABLE, plan.variations().get(1),
                    Optional.of(plan.clusters().get(1)));
            assertTrue(data.subtitle().startsWith("cluster nodes=5 timeout=20-40 heartbeat=12; jitter 0, loss 100‰"));
            assertEquals(List.of("raft", "raft-prevote"), data.lines().stream().map(line -> line.label()).toList());
            var expected = results.series().rowsWhere(java.util.Map.of("scenario", "raft-prevote", "nodes", "5",
                    "heartbeat", "12", "loss", "100", "series", "available")).column("mean");
            assertEquals(expected.stream().map(Double::parseDouble).toList(),
                    data.lines().get(1).points().stream().map(point -> point.y()).toList());
            // A cluster too small for a scenario fails at load, before anything runs.
            Path small = dir.resolve("small.plan");
            Files.writeString(small, "# chronos-experiment/1 name=small\nscenario raft\nscenario partition-minority-leader\n"
                    + "cluster nodes=4 timeout=20-40 heartbeat=8\nseeds 1\nconditions jitter=0 loss=0\n", StandardCharsets.UTF_8);
            try {
                ExperimentCommands.load(small.toString());
                throw new AssertionError("Expected a rejected cluster");
            } catch (IllegalArgumentException rejected) {
                assertEquals("Scenario partition-minority-leader needs at least 5 nodes, not cluster nodes=4 timeout=20-40"
                        + " heartbeat=8", rejected.getMessage());
            }
        } catch (IOException failed) {
            throw new AssertionError(failed);
        }
    }

    /** ADR-0017: a cluster's latency replaces every demo's and a script's own, and nothing else. */
    private void clustersWithALatencyReplaceEveryScenariosOwn() {
        var slow = ScenarioCatalog.DEMO_SHAPE.withLatency(4);
        var n1 = new chronos.core.NodeId(1);
        for (Scenario demo : ScenarioCatalog.demos()) {
            var run = demo.run(NetworkConditions.FIXED, slow);
            var topology = run.cluster().network().topology();
            for (var to : topology.nodes()) {
                if (!to.equals(n1)) {
                    assertEquals(4L, topology.latency(n1, to).orElseThrow());
                }
            }
            assertEquals(5, run.cluster().members().size());
            // On the demos' own latency the run is the demo's own run.
            assertEquals(own(demo, NetworkConditions.FIXED).cluster().network().trace(),
                    demo.run(NetworkConditions.FIXED, ScenarioCatalog.DEMO_SHAPE.withLatency(RaftScenario.LATENCY))
                            .cluster().network().trace());
        }
        // The client's own links take the latency too.
        var client = demo("client-exactly-once").run(NetworkConditions.FIXED, slow);
        assertEquals(4L, client.cluster().network().topology().latency(new chronos.core.NodeId(6), n1).orElseThrow());
        // The demos run the same schedule on the slower links, each built as its own run would build it.
        var conditions = new NetworkConditions(3, 1, 100);
        var timing = new RaftConfig(30, 50, 12);
        var seven = new ClusterShape(7, 30, 50, 12).withLatency(3);
        assertEquals(RaftScenario.run(7, 3, timing.withPreVote(true), conditions).cluster().network().trace(),
                demo("raft-prevote").run(conditions, seven).cluster().network().trace());
        assertEquals(ReplicationScenario.run(7, 3, timing.withCheckQuorum(true), conditions).cluster().network().trace(),
                demo("replicate-checkquorum").run(conditions, seven).cluster().network().trace());
        assertEquals(HandoverScenario.run(HandoverScenario.Variant.LOST_TARGET, 7, 3, timing.withPreVote(true), conditions)
                .cluster().network().trace(), demo("handover-lost-target-prevote").run(conditions, seven).cluster().network()
                .trace());
        assertEquals(PartitionScenario.run(PartitionScenario.Placement.MAJORITY_LEADER, 7, 3, timing, conditions).cluster()
                .network().trace(), demo("partition-majority-leader").run(conditions, seven).cluster().network().trace());
        assertEquals(StaleLeaderScenario.run(7, 3, timing.withPreVote(true).withCheckQuorum(true), conditions).cluster()
                .network().trace(), demo("stale-leader-prevote-checkquorum").run(conditions, seven).cluster().network().trace());
        assertEquals(ClientScenario.run(chronos.consensus.RaftClient.Mode.AT_LEAST_ONCE, 7, 3, timing, conditions).cluster()
                .network().trace(), demo("client-at-least-once").run(conditions, seven).cluster().network().trace());
        assertFalse(demo("raft").run(NetworkConditions.FIXED, slow).cluster().network().trace()
                .equals(own(demo("raft"), NetworkConditions.FIXED).cluster().network().trace()));
        // A script takes the cluster's latency instead of its header's, and keeps its options.
        var text = "# chronos-lab/1 nodes=5 latency=3 timeout=25-45 heartbeat=6 seed=0 jitter=0 loss=0 prevote=on\n"
                + "t=60 crash n4\nt=120 end\n";
        LabScript script = LabScript.parse(text);
        var scenario = ScenarioCatalog.script("script:s", script);
        var shape = new ClusterShape(4, 20, 30, 5).withLatency(5);
        var expected = LabSession.replay(new LabScript(new LabSetup(4, 5, new RaftConfig(20, 30, 5).withPreVote(true),
                conditions), script.actions(), script.end()));
        var run = scenario.run(conditions, shape);
        assertEquals(expected.cluster().network().trace(), run.cluster().network().trace());
        assertEquals(5L, run.cluster().network().topology().latency(n1, new chronos.core.NodeId(2)).orElseThrow());
        assertEquals(scenario.run(conditions, new ClusterShape(4, 20, 30, 5)).cluster().network().trace(),
                scenario.run(conditions, new ClusterShape(4, 20, 30, 5).withLatency(3)).cluster().network().trace());
    }

    /** EXP-0021's control in miniature: naming the scenarios' own latency only adds the fifth column. */
    private void aLatencyEqualToEachScenariosOwnChangesNoRun() {
        var loaded = ExperimentCommands.load(SMOKE);
        ExperimentPlan plain = loaded.plan();
        var shaped = new ExperimentPlan(plain.name(), plain.scenarios(), plain.seeds(), plain.variations(), plain.charts(),
                plain.series(), List.of(ScenarioCatalog.DEMO_SHAPE));
        var timed = new ExperimentPlan(plain.name(), plain.scenarios(), plain.seeds(), plain.variations(), plain.charts(),
                plain.series(), List.of(ScenarioCatalog.DEMO_SHAPE.withLatency(RaftScenario.LATENCY)));
        var shapedResults = loaded.runner().execute(shaped);
        var timedResults = loaded.runner().execute(timed);
        for (var pair : List.of(List.of(shapedResults.runs(), timedResults.runs()),
                List.of(shapedResults.timelines(), timedResults.timelines()))) {
            var rows = pair.get(1).rows().stream().map(row -> {
                var cells = new java.util.ArrayList<>(row);
                assertEquals("2", cells.remove(1 + ClusterShape.COLUMNS.size()));
                return List.copyOf(cells);
            }).toList();
            assertEquals(pair.get(0).rows(), rows);
        }
    }

    private void latencyPlansTagChartsAndCaptions() {
        Path dir = Path.of("build", "experiment-commands-test", "latency");
        try {
            Files.createDirectories(dir);
            Path planFile = dir.resolve("timed.plan");
            Files.writeString(planFile, "# chronos-experiment/1 name=timed\nscenario raft\n"
                    + "cluster nodes=3 timeout=20-40 heartbeat=8 latency=1\ncluster nodes=3 timeout=20-40 heartbeat=8 latency=4\n"
                    + "seeds 1-2\nconditions jitter=0 loss=100\nchart leader_terms\nseries available\n", StandardCharsets.UTF_8);
            var loaded = ExperimentCommands.load(planFile.toString());
            var lines = ExperimentCommands.report(loaded, dir, new Provenance("abc", "def", "25"));
            assertEquals(2 + 2 + 3 + 2, lines.size());
            List<String> runs = Files.readAllLines(dir.resolve("timed-runs.csv"), StandardCharsets.UTF_8);
            assertTrue(runs.get(1).startsWith("scenario,nodes,timeout_min,timeout_max,heartbeat,latency,seed,jitter,loss,events,"));
            assertTrue(runs.get(2).startsWith("raft,3,20,40,8,1,1,0,100,"));
            assertTrue(runs.get(5).startsWith("raft,3,20,40,8,4,2,0,100,"));
            List<String> summary = Files.readAllLines(dir.resolve("timed-summary.csv"), StandardCharsets.UTF_8);
            assertTrue(summary.get(1).startsWith("scenario,nodes,timeout_min,timeout_max,heartbeat,latency,jitter,loss,runs,"));
            for (String png : List.of("timed-leader_terms-n3-t20-40-h8-lat1.png", "timed-leader_terms-n3-t20-40-h8-lat4.png",
                    "timed-available-n3-t20-40-h8-lat1-j0-l100.png", "timed-available-n3-t20-40-h8-lat4-j0-l100.png")) {
                assertTrue(Files.exists(dir.resolve(png)));
            }
            ExperimentPlan plan = loaded.plan();
            var results = loaded.runner().execute(plan);
            var allGroups = ExperimentRunner.summarize(plan, results.runs());
            var slow = Optional.of(plan.clusters().get(1));
            var bars = ExperimentCommands.chart(plan, allGroups, Metric.LEADER_TERMS, slow);
            assertEquals(1, bars.bars().size());
            assertEquals(Double.parseDouble(allGroups.column("leader_terms_mean").get(1)), bars.bars().getFirst().value());
            assertTrue(bars.valueLabel().startsWith("cluster nodes=3 timeout=20-40 heartbeat=8 latency=4; mean per group"));
            var data = ExperimentCommands.lines(plan, results.series(), Series.AVAILABLE, plan.variations().getFirst(), slow);
            assertTrue(data.subtitle().startsWith("cluster nodes=3 timeout=20-40 heartbeat=8 latency=4; jitter 0"));
            var expected = results.series().rowsWhere(java.util.Map.of("latency", "4", "series", "available")).column("mean");
            assertEquals(expected.stream().map(Double::parseDouble).toList(),
                    data.lines().getFirst().points().stream().map(point -> point.y()).toList());
        } catch (IOException failed) {
            throw new AssertionError(failed);
        }
    }

    private void driftPlansLabelChartsAndNameLineCharts() {
        // ADR-0029: conditions that name a drift add a drift column after loss, end each bar label with the drift, and
        // name each line chart with -dD; a line chart's lines go through its own drift's samples only. The two
        // conditions differ in their drift alone, so a line that ignored the drift would take both drifts' samples.
        Path dir = Path.of("build", "experiment-commands-test", "drift");
        try {
            Files.createDirectories(dir);
            Path planFile = dir.resolve("drifted.plan");
            Files.writeString(planFile, "# chronos-experiment/1 name=drifted\nscenario raft\nscenario raft-prevote\n"
                    + "seeds 1-2\nconditions jitter=0 loss=0 drift=0\nconditions jitter=0 loss=0 drift=300\n"
                    + "chart first_leader_tick\nseries term\n", StandardCharsets.UTF_8);
            var loaded = ExperimentCommands.load(planFile.toString());
            var provenance = new Provenance("abc", "def", "25");
            var written = ExperimentCommands.report(loaded, dir, provenance);
            // Runs, summary, one bar chart, the timeline, its summary, the series, and a line chart per drift.
            assertEquals(2 + 1 + 3 + 2, written.size());
            List<String> runs = Files.readAllLines(dir.resolve("drifted-runs.csv"), StandardCharsets.UTF_8);
            assertTrue(runs.get(1).startsWith("scenario,seed,jitter,loss,drift,events,"));
            assertTrue(runs.get(2).startsWith("raft,1,0,0,0,"));
            assertTrue(runs.get(4).startsWith("raft,1,0,0,300,"));
            List<String> summary = Files.readAllLines(dir.resolve("drifted-summary.csv"), StandardCharsets.UTF_8);
            assertTrue(summary.get(1).startsWith("scenario,jitter,loss,drift,runs,"));
            for (String png : List.of("drifted-term-j0-l0-d0.png", "drifted-term-j0-l0-d300.png")) {
                assertEquals(ExperimentCommands.CHART_WIDTH, ImageIO.read(dir.resolve(png).toFile()).getWidth());
            }
            ExperimentPlan plan = loaded.plan();
            var results = loaded.runner().execute(plan);
            var bars = ExperimentCommands.chart(plan, ExperimentRunner.summarize(plan, results.runs()),
                    Metric.FIRST_LEADER_TICK, Optional.empty());
            assertEquals(4, bars.bars().size());
            assertTrue(bars.bars().get(0).label().endsWith("\nloss 0‰\ndrift 0‰"));
            assertTrue(bars.bars().get(1).label().endsWith("\nloss 0‰\ndrift 300‰"));
            var data = ExperimentCommands.lines(plan, results.series(), Series.TERM, plan.variations().get(1),
                    Optional.empty());
            assertTrue(data.subtitle().startsWith("jitter 0, loss 0‰, drift 300‰; mean over 2 seeds"));
            var samples = results.series().rowsWhere(java.util.Map.of("scenario", "raft", "drift", "300", "series",
                    "term"));
            assertFalse(samples.rows().isEmpty());
            assertEquals(samples.column("tick").stream().map(Double::parseDouble).toList(),
                    data.lines().getFirst().points().stream().map(point -> point.x()).toList());
            assertEquals(samples.column("mean").stream().map(Double::parseDouble).toList(),
                    data.lines().getFirst().points().stream().map(point -> point.y()).toList());
            // A plan that pairs a rate with a drift that could push it beyond 4000 per thousand fails at its first such
            // run, before anything is written (ADR-0029, item 6).
            Path refused = dir.resolve("refused.plan");
            Files.writeString(refused, "# chronos-experiment/1 name=refused\nscenario drift-lease-1000-leasevote\n"
                    + "scenario drift-lease-followers-4000-leasevote\nseeds 1\nconditions jitter=0 loss=0 drift=1\n",
                    StandardCharsets.UTF_8);
            assertEquals("A rate of 4000 under drift 1 could run a clock at 4004 per thousand, beyond 1 to 4000",
                    assertThrows(IllegalArgumentException.class, () -> ExperimentCommands.report(
                            ExperimentCommands.load(refused.toString()), dir, provenance)).getMessage());
            assertFalse(Files.exists(dir.resolve("refused-runs.csv")));
        } catch (IOException failed) {
            throw new AssertionError(failed);
        }
    }

    /** EXP-0019's control in miniature: naming the scenarios' own cluster only adds the four columns. */
    private void aClusterEqualToEachScenariosOwnChangesNoRun() {
        var loaded = ExperimentCommands.load(SMOKE);
        ExperimentPlan plain = loaded.plan();
        var shaped = new ExperimentPlan(plain.name(), plain.scenarios(), plain.seeds(), plain.variations(), plain.charts(),
                plain.series(), List.of(ScenarioCatalog.DEMO_SHAPE));
        var plainResults = loaded.runner().execute(plain);
        var shapedResults = loaded.runner().execute(shaped);
        for (var pair : List.of(List.of(plainResults.runs(), shapedResults.runs()),
                List.of(plainResults.timelines(), shapedResults.timelines()))) {
            var rows = pair.get(1).rows().stream().map(row -> {
                var cells = new java.util.ArrayList<>(row);
                cells.subList(1, 1 + ClusterShape.COLUMNS.size()).clear();
                return List.copyOf(cells);
            }).toList();
            assertEquals(pair.get(0).rows(), rows);
            assertEquals(List.of("5", "20", "40", "8"), pair.get(1).rows().getFirst().subList(1, 5));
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

    private void theWriterScriptsCommitFromTheirFirstCommandWithoutLoss() {
        // ADR-0031: EXP-0035's writers at their own seed 0 without loss. n1 leads term 1 from t=27, confirmed at once
        // by its votes. Writing every 10 ticks, it commits x=1 and x=3 at t=36, x=2 at t=38, and then x=i at 10i + 6;
        // writing every 5, x=1 and x=5 at t=31, x=2 to x=4 at t=32 to 34, and then x=i at 5i + 6. Either way it is
        // committing from its first client commit to t=400: no stall.
        String data = "docs/06-experiments/data/";
        List<String> scripts = List.of("writes-every-10.script", "writes-every-5.script");
        List<Long> firstCommits = List.of(36L, 31L);
        for (int i = 0; i < scripts.size(); i++) {
            var writer = ScenarioCatalog.script("script:" + scripts.get(i), LabCommands.read(data + scripts.get(i)));
            var timeline = Timeline.of(writer.run(new NetworkConditions(0, 0, 0), writer.shape()));
            long first = firstCommits.get(i);
            assertEquals(0L, timeline.value(Series.CONFIRMED, 26));
            assertEquals(1L, timeline.value(Series.CONFIRMED, 27));
            assertEquals(0L, timeline.value(Series.COMMITTING, first - 1));
            for (long tick = first; tick <= 400; tick++) {
                assertEquals(1L, timeline.value(Series.COMMITTING, tick));
            }
            assertEquals(OptionalLong.of(0), timeline.metric(TimeMetric.STALLED_TICKS));
            assertEquals(OptionalLong.of(0), timeline.metric(TimeMetric.LONGEST_STALL));
        }
        // ADR-0031's exception on a real run: writing every 10 ticks at seed 45 and 300 per mille, n4 commits x=8 at
        // t=97 on n1's reply of t=89 and n2's of t=97. At t=108 n1's reply (89 > 88) and n2's of t=105 are in the
        // window: confirmed, and committing (97 > 88). At t=109 n1's reply has left the window and n3's and n5's were
        // lost since t=81: only n2 is heard, unconfirmed, yet still committing. At t=110 n3's reply arrives and n4
        // commits x=5: both. The run also depends on the laboratory's same-tick order and the client's retry rule.
        var writer = ScenarioCatalog.script("script:writes-every-10.script", LabCommands.read(data + "writes-every-10.script"));
        var lossy = Timeline.of(writer.run(new NetworkConditions(45, 0, 300), writer.shape()));
        assertEquals(List.of(1L, 1L, 1L), List.of(lossy.value(Series.COMMITTING, 108), lossy.value(Series.COMMITTING, 109),
                lossy.value(Series.COMMITTING, 110)));
        assertEquals(List.of(1L, 0L, 1L), List.of(lossy.value(Series.CONFIRMED, 108), lossy.value(Series.CONFIRMED, 109),
                lossy.value(Series.CONFIRMED, 110)));
    }
}
