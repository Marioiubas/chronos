package chronos.experiment;

import chronos.consensus.ClientCommand;
import chronos.consensus.RaftCluster;
import chronos.core.SimTime;
import chronos.experiment.ExperimentPlan.Variation;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import java.util.ArrayList;
import java.util.List;
import java.util.OptionalInt;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class ExperimentRunnerTest {
    /** Its own cluster: the default five nodes and timing. */
    private static final ClusterShape OWN = ClusterShape.of(5, RunMetricsTest.CONFIG);

    /** Runs a cluster to t=100, optionally sending x=1 to the leader at t=50; it needs three nodes. */
    private record Quiet(String name, boolean command, int[] calls) implements Scenario {
        @Override
        public ClusterShape shape() {
            return OWN;
        }

        @Override
        public int minimumNodes() {
            return 3;
        }

        /** On its own cluster, as a plan without cluster lines runs it. */
        ScenarioRun run(NetworkConditions conditions) {
            return run(conditions, OWN);
        }

        @Override
        public ScenarioRun run(NetworkConditions conditions, ClusterShape shape) {
            calls[0]++;
            var cluster = new RaftCluster(Topology.fullMesh(shape.nodes(), shape.latencyOr(2)), shape.applyTo(RunMetricsTest.CONFIG),
                    conditions);
            long events = cluster.network().runUntil(new SimTime(50), 100_000);
            if (command) {
                cluster.currentLeader().ifPresent(leader ->
                        cluster.network().scheduleInput(new SimTime(50), leader, new ClientCommand("x=1")));
            }
            events += cluster.network().runUntil(new SimTime(100), 100_000);
            return new ScenarioRun(cluster, events);
        }
    }

    public static List<TestCase> cases() {
        var suite = new ExperimentRunnerTest();
        return List.of(
                new TestCase("ExperimentRunnerTest.oneRowPerRunInPlanOrder", suite::oneRowPerRunInPlanOrder),
                new TestCase("ExperimentRunnerTest.runsAreIndependentAndRepeatable", suite::runsAreIndependentAndRepeatable),
                new TestCase("ExperimentRunnerTest.unknownScenariosFailBeforeAnythingRuns", suite::unknownScenariosFailBeforeAnythingRuns),
                new TestCase("ExperimentRunnerTest.summaryHasOneRowPerScenarioAndConditions", suite::summaryHasOneRowPerScenarioAndConditions),
                new TestCase("ExperimentRunnerTest.missingValuesAreEmptyCellsNotZeros", suite::missingValuesAreEmptyCellsNotZeros),
                new TestCase("ExperimentRunnerTest.executeMeasuresEachRunOnceBothWays", suite::executeMeasuresEachRunOnceBothWays),
                new TestCase("ExperimentRunnerTest.seriesAreSampledPerGroupEveryTenTicks", suite::seriesAreSampledPerGroupEveryTenTicks),
                new TestCase("ExperimentRunnerTest.clusterPlansAddClusterColumnsToEveryTable", suite::clusterPlansAddClusterColumnsToEveryTable),
                new TestCase("ExperimentRunnerTest.clustersTooSmallForAScenarioFailBeforeAnythingRuns", suite::clustersTooSmallForAScenarioFailBeforeAnythingRuns),
                new TestCase("ExperimentRunnerTest.clusterLatencyIsAFifthColumnInEveryTable", suite::clusterLatencyIsAFifthColumnInEveryTable),
                new TestCase("ExperimentRunnerTest.driftIsAColumnAfterLossOnlyWhenNamed", suite::driftIsAColumnAfterLossOnlyWhenNamed),
                new TestCase("ExperimentRunnerTest.timelineSummaryDescribesEachGroupsTimeMetrics", suite::timelineSummaryDescribesEachGroupsTimeMetrics),
                new TestCase("ExperimentRunnerTest.clientMetricsAreColumnsOnlyWhenThePlanAsks", suite::clientMetricsAreColumnsOnlyWhenThePlanAsks),
                new TestCase("ExperimentRunnerTest.committingAddsTwoStallColumnsOnlyWhenAsked", suite::committingAddsTwoStallColumnsOnlyWhenAsked)
        );
    }

    private static ExperimentRunner runner(int[] calls) {
        return new ExperimentRunner(List.of(new Quiet("quiet", false, calls), new Quiet("command", true, calls)));
    }

    private static ExperimentPlan plan(List<String> scenarios, List<Long> seeds) {
        return new ExperimentPlan("p", scenarios, seeds, List.of(new Variation(0, 0), new Variation(2, 50)), List.of());
    }

    private static ExperimentPlan plan(List<String> scenarios, List<Long> seeds, List<Series> series) {
        return new ExperimentPlan("p", scenarios, seeds, List.of(new Variation(0, 0), new Variation(2, 50)), List.of(),
                series);
    }

    private void executeMeasuresEachRunOnceBothWays() {
        int[] calls = {0};
        var plan = plan(List.of("command", "quiet"), List.of(1L, 2L));
        var results = runner(calls).execute(plan);
        assertEquals(8, calls[0]);
        assertEquals(runner(calls).run(plan), results.runs());
        var columns = new ArrayList<>(ExperimentRunner.RUN_COLUMNS);
        columns.add("end_tick");
        // A plan without series confirmed reports the three time metrics it always did (ADR-0025).
        columns.addAll(List.of("unavailable_ticks", "stale_ticks", "settled_tick"));
        assertEquals(columns, results.timelines().columns());
        assertEquals(results.runs().column("seed"), results.timelines().column("seed"));
        assertEquals(results.runs().column("loss"), results.timelines().column("loss"));
        assertEquals(java.util.Collections.nCopies(8, "100"), results.timelines().column("end_tick"));
        // Each row is the timeline of that run, measured on its own.
        var alone = Timeline.of(new Quiet("quiet", false, new int[1]).run(new NetworkConditions(2, 2, 50)));
        assertEquals(Long.toString(alone.metric(TimeMetric.SETTLED_TICK).orElseThrow()),
                results.timelines().column("settled_tick").get(7));
        // Without series lines the series table has its columns and no rows.
        assertEquals(List.of("scenario", "jitter", "loss", "series", "tick", "runs", "mean", "min", "max"),
                results.series().columns());
        assertEquals(List.of(), results.series().rows());
    }

    private void seriesAreSampledPerGroupEveryTenTicks() {
        int[] calls = {0};
        // ADR-0025: a plan with series confirmed also reports unconfirmed_ticks, in the timeline table and its summary.
        var confirming = plan(List.of("quiet"), List.of(1L), List.of(Series.CONFIRMED));
        var timelines = runner(calls).execute(confirming).timelines();
        assertEquals("unconfirmed_ticks", timelines.columns().getLast());
        assertEquals("unconfirmed_ticks_max", ExperimentRunner.summarizeTimelines(confirming, timelines).columns().getLast());
        assertEquals(List.of(TimeMetric.UNAVAILABLE_TICKS, TimeMetric.STALE_TICKS, TimeMetric.SETTLED_TICK),
                TimeMetric.reported(List.of(Series.AVAILABLE)));
        calls[0] = 0;
        var results = runner(calls).execute(plan(List.of("command", "quiet"), List.of(1L, 2L),
                List.of(Series.AVAILABLE, Series.TERM)));
        // Four groups, two series, ticks 0, 10, ..., 100.
        var series = results.series();
        assertEquals(4 * 2 * 11, series.rows().size());
        assertEquals(List.of("command", "0", "0", "available", "0", "2", "0.00", "0", "0"), series.rows().get(0));
        assertEquals(List.of("command", "0", "0", "available", "100", "2", "1.00", "1", "1"), series.rows().get(10));
        assertEquals(List.of("command", "0", "0", "term", "0"), series.rows().get(11).subList(0, 5));
        // A sample is the group's runs at that tick, described as in a summary.
        var first = Timeline.of(new Quiet("quiet", false, new int[1]).run(new NetworkConditions(1, 2, 50)));
        var second = Timeline.of(new Quiet("quiet", false, new int[1]).run(new NetworkConditions(2, 2, 50)));
        long low = Math.min(first.value(Series.TERM, 30), second.value(Series.TERM, 30));
        long high = Math.max(first.value(Series.TERM, 30), second.value(Series.TERM, 30));
        var row = series.rows().stream().filter(cells -> cells.subList(0, 5).equals(List.of("quiet", "2", "50", "term", "30")))
                .findFirst().orElseThrow();
        assertEquals(List.of("2", Long.toString(low), Long.toString(high)), List.of(row.get(5), row.get(7), row.get(8)));
        assertEquals(String.format(java.util.Locale.ROOT, "%.2f", (low + high) / 2.0), row.get(6));
    }

    private void oneRowPerRunInPlanOrder() {
        int[] calls = {0};
        var table = runner(calls).run(plan(List.of("command", "quiet"), List.of(1L, 2L)));
        assertEquals(8, calls[0]);
        var columns = new ArrayList<>(ExperimentRunner.RUN_COLUMNS);
        for (Metric metric : Metric.values()) {
            if (metric.group() == Metric.Group.RUN) {
                columns.add(metric.column());
            }
        }
        assertEquals(columns, table.columns());
        assertEquals(List.of("command", "command", "command", "command", "quiet", "quiet", "quiet", "quiet"),
                table.column("scenario"));
        assertEquals(List.of("1", "2", "1", "2", "1", "2", "1", "2"), table.column("seed"));
        assertEquals(List.of("0", "0", "50", "50", "0", "0", "50", "50"), table.column("loss"));
        assertEquals(List.of("1", "1", "1", "1", "0", "0", "0", "0"), table.column("commands"));
        assertEquals(List.of("0", "0", "0", "0", "0", "0", "0", "0"), table.column("violations"));
        assertEquals(List.of("command", "quiet"), runner(calls).scenarioNames());
    }

    private void runsAreIndependentAndRepeatable() {
        int[] calls = {0};
        var full = runner(calls).run(plan(List.of("command", "quiet"), List.of(1L, 2L, 3L)));
        assertEquals(full, runner(calls).run(plan(List.of("command", "quiet"), List.of(1L, 2L, 3L))));
        // The row of (quiet, seed 3, jitter 2, loss 50) is the same when it is the plan's only seed.
        var alone = runner(calls).run(plan(List.of("quiet"), List.of(3L)));
        assertEquals(full.rows().get(full.rows().size() - 1), alone.rows().get(1));
    }

    private void unknownScenariosFailBeforeAnythingRuns() {
        int[] calls = {0};
        var runner = runner(calls);
        assertThrows(IllegalArgumentException.class, () -> runner.run(plan(List.of("quiet", "missing"), List.of(1L))));
        assertEquals(0, calls[0]);
        assertThrows(IllegalArgumentException.class,
                () -> new ExperimentRunner(List.of(new Quiet("a", false, calls), new Quiet("a", true, calls))));
    }

    private void summaryHasOneRowPerScenarioAndConditions() {
        int[] calls = {0};
        var plan = plan(List.of("command", "quiet"), List.of(1L, 2L, 3L));
        var summary = ExperimentRunner.summarize(plan, runner(calls).run(plan));
        assertEquals(4, summary.rows().size());
        assertEquals(List.of("3", "3", "3", "3"), summary.column("runs"));
        assertEquals(List.of("command", "command", "quiet", "quiet"), summary.column("scenario"));
        assertEquals(List.of("1.00", "1.00", "0.00", "0.00"), summary.column("commands_mean"));
        assertEquals(List.of("0", "50", "0", "50"), summary.column("loss"));
    }

    private void missingValuesAreEmptyCellsNotZeros() {
        // Stopped at t=10, before any election timeout: no leader was ever observed.
        Scenario early = new Scenario() {
            @Override
            public String name() {
                return "early";
            }

            @Override
            public ClusterShape shape() {
                return OWN;
            }

            @Override
            public int minimumNodes() {
                return 1;
            }

            @Override
            public ScenarioRun run(NetworkConditions conditions, ClusterShape shape) {
                var cluster = RunMetricsTest.cluster(conditions);
                return new ScenarioRun(cluster, cluster.network().runUntil(new SimTime(10), 100_000));
            }
        };
        var plan = plan(List.of("early"), List.of(1L));
        var table = new ExperimentRunner(List.of(early)).run(plan);
        assertEquals(List.of("", ""), table.column("first_leader_tick"));
        var summary = ExperimentRunner.summarize(plan, table);
        assertEquals(List.of("0", "0"), summary.column("first_leader_tick_n"));
        assertEquals(List.of("", ""), summary.column("first_leader_tick_mean"));
    }

    private static ExperimentPlan shapedPlan(List<String> scenarios, List<ClusterShape> clusters, List<Series> series) {
        return new ExperimentPlan("p", scenarios, List.of(1L, 2L), List.of(new Variation(0, 0), new Variation(2, 50)),
                List.of(), series, clusters);
    }

    private void clusterPlansAddClusterColumnsToEveryTable() {
        int[] calls = {0};
        var three = new ClusterShape(3, 20, 40, 8);
        var wide = new ClusterShape(5, 20, 40, 12);
        var plan = shapedPlan(List.of("command", "quiet"), List.of(three, wide), List.of(Series.TERM));
        var results = runner(calls).execute(plan);
        assertEquals(2 * 2 * 2 * 2, calls[0]);
        var identity = List.of("scenario", "nodes", "timeout_min", "timeout_max", "heartbeat", "seed", "jitter", "loss");
        assertEquals(identity, ExperimentRunner.runColumns(plan));
        assertEquals(List.of("scenario", "nodes", "timeout_min", "timeout_max", "heartbeat", "jitter", "loss"),
                ExperimentRunner.groupColumns(plan));
        assertEquals(identity, results.runs().columns().subList(0, identity.size()));
        assertEquals(Metric.values()[0].column(), results.runs().columns().get(identity.size()));
        assertEquals(identity, results.timelines().columns().subList(0, identity.size()));
        assertEquals("end_tick", results.timelines().columns().get(identity.size()));
        assertEquals(List.of("scenario", "nodes", "timeout_min", "timeout_max", "heartbeat", "jitter", "loss", "series",
                "tick", "runs", "mean", "min", "max"), results.series().columns());
        // Rows go scenario, cluster, conditions, seed, and carry their cluster's cells.
        assertEquals(List.of("command", "3", "20", "40", "8", "1", "0", "0"), results.runs().rows().get(0).subList(0, 8));
        assertEquals(List.of("command", "3", "20", "40", "8", "2", "2", "50"), results.runs().rows().get(3).subList(0, 8));
        assertEquals(List.of("command", "5", "20", "40", "12", "1", "0", "0"), results.runs().rows().get(4).subList(0, 8));
        assertEquals(List.of("quiet", "5", "20", "40", "12", "2", "2", "50"), results.runs().rows().get(15).subList(0, 8));
        // Each row is that run on that cluster, measured on its own.
        var alone = RunMetrics.of(new Quiet("quiet", false, new int[1]).run(new NetworkConditions(2, 2, 50), wide));
        assertEquals(Long.toString(alone.get(Metric.EVENTS).orElseThrow()), results.runs().column("events").get(15));
        var onThree = RunMetrics.of(new Quiet("quiet", false, new int[1]).run(new NetworkConditions(1, 0, 0), three));
        assertEquals(Long.toString(onThree.get(Metric.SENT).orElseThrow()), results.runs().column("sent").get(8));
        assertFalse(results.runs().column("sent").get(8).equals(results.runs().column("sent").get(12)));
        // One group per scenario, cluster, and conditions; the series table samples each.
        var summary = ExperimentRunner.summarize(plan, results.runs());
        assertEquals(8, summary.rows().size());
        assertEquals(List.of("command", "3", "20", "40", "8", "0", "0", "2"), summary.rows().get(0).subList(0, 8));
        assertEquals(8 * 11, results.series().rows().size());
        assertEquals(List.of("quiet", "5", "20", "40", "12", "2", "50", "term", "100"),
                results.series().rows().getLast().subList(0, 9));
        // On a plan without cluster lines the runner uses each scenario's own cluster and the old columns.
        var own = runner(calls).execute(plan(List.of("quiet"), List.of(1L, 2L)));
        assertEquals(ExperimentRunner.RUN_COLUMNS, own.runs().columns().subList(0, 4));
        assertEquals(ExperimentRunner.RUN_COLUMNS, ExperimentRunner.runColumns(plan(List.of("quiet"), List.of(1L))));
        assertEquals(ExperimentRunner.GROUP_COLUMNS, ExperimentRunner.groupColumns(plan(List.of("quiet"), List.of(1L))));
        var five = runner(calls).execute(shapedPlan(List.of("quiet"), List.of(OWN), List.of()));
        assertEquals(own.runs().column("events"), five.runs().column("events"));
    }

    private void clusterLatencyIsAFifthColumnInEveryTable() {
        // ADR-0017: clusters that name a latency add a latency column after heartbeat.
        int[] calls = {0};
        var three = new ClusterShape(3, 20, 40, 8);
        var plan = shapedPlan(List.of("quiet"), List.of(three.withLatency(1), three.withLatency(4)), List.of(Series.TERM));
        var results = runner(calls).execute(plan);
        assertEquals(2 * 2 * 2, calls[0]);
        var identity = List.of("scenario", "nodes", "timeout_min", "timeout_max", "heartbeat", "latency", "seed", "jitter",
                "loss");
        assertEquals(identity, ExperimentRunner.runColumns(plan));
        var group = List.of("scenario", "nodes", "timeout_min", "timeout_max", "heartbeat", "latency", "jitter", "loss");
        assertEquals(group, ExperimentRunner.groupColumns(plan));
        assertEquals(identity, results.runs().columns().subList(0, identity.size()));
        assertEquals(Metric.values()[0].column(), results.runs().columns().get(identity.size()));
        assertEquals(identity, results.timelines().columns().subList(0, identity.size()));
        assertEquals("end_tick", results.timelines().columns().get(identity.size()));
        assertEquals(group, results.series().columns().subList(0, group.size()));
        assertEquals("series", results.series().columns().get(group.size()));
        var summary = ExperimentRunner.summarize(plan, results.runs());
        assertEquals(group, summary.columns().subList(0, group.size()));
        assertEquals(4, summary.rows().size());
        assertEquals(group, ExperimentRunner.summarizeTimelines(plan, results.timelines()).columns().subList(0, group.size()));
        // Rows carry their cluster's latency, and each is that run on that latency.
        assertEquals(List.of("quiet", "3", "20", "40", "8", "1", "1", "0", "0"), results.runs().rows().get(0).subList(0, 9));
        assertEquals(List.of("quiet", "3", "20", "40", "8", "4", "2", "2", "50"), results.runs().rows().get(7).subList(0, 9));
        var slow = RunMetrics.of(new Quiet("quiet", false, new int[1]).run(new NetworkConditions(1, 0, 0), three.withLatency(4)));
        assertEquals(Long.toString(slow.get(Metric.FIRST_LEADER_TICK).orElseThrow()),
                results.runs().column("first_leader_tick").get(4));
        assertFalse(results.runs().column("first_leader_tick").get(0).equals(results.runs().column("first_leader_tick").get(4)));
        // A latency equal to the scenario's own changes no measurement, only the columns.
        var own = runner(calls).execute(shapedPlan(List.of("quiet"), List.of(three), List.of()));
        var same = runner(calls).execute(shapedPlan(List.of("quiet"), List.of(three.withLatency(2)), List.of()));
        assertEquals(own.runs().rows().size(), same.runs().rows().size());
        for (int i = 0; i < own.runs().rows().size(); i++) {
            var withLatency = new ArrayList<>(same.runs().rows().get(i));
            assertEquals("2", withLatency.remove(5));
            assertEquals(own.runs().rows().get(i), withLatency);
            var timeline = new ArrayList<>(same.timelines().rows().get(i));
            timeline.remove(5);
            assertEquals(own.timelines().rows().get(i), timeline);
        }
    }

    private void driftIsAColumnAfterLossOnlyWhenNamed() {
        // ADR-0029: conditions that name a drift add a drift column after loss in every table, and each run draws its
        // servers' clocks from it.
        int[] calls = {0};
        var three = new ClusterShape(3, 20, 40, 8);
        var drifts = List.of(new Variation(0, 0, OptionalInt.of(0)), new Variation(0, 0, OptionalInt.of(300)));
        var plan = new ExperimentPlan("p", List.of("quiet"), List.of(1L, 2L), drifts, List.of(), List.of(Series.TERM),
                List.of(three));
        var results = runner(calls).execute(plan);
        assertEquals(2 * 2, calls[0]);
        var identity = List.of("scenario", "nodes", "timeout_min", "timeout_max", "heartbeat", "seed", "jitter", "loss",
                "drift");
        assertEquals(identity, ExperimentRunner.runColumns(plan));
        var group = List.of("scenario", "nodes", "timeout_min", "timeout_max", "heartbeat", "jitter", "loss", "drift");
        assertEquals(group, ExperimentRunner.groupColumns(plan));
        assertEquals(identity, results.runs().columns().subList(0, identity.size()));
        assertEquals(Metric.values()[0].column(), results.runs().columns().get(identity.size()));
        assertEquals(identity, results.timelines().columns().subList(0, identity.size()));
        assertEquals("end_tick", results.timelines().columns().get(identity.size()));
        assertEquals(group, results.series().columns().subList(0, group.size()));
        assertEquals("series", results.series().columns().get(group.size()));
        var summary = ExperimentRunner.summarize(plan, results.runs());
        assertEquals(group, summary.columns().subList(0, group.size()));
        assertEquals(List.of("0", "300"), summary.column("drift"));
        var timelineSummary = ExperimentRunner.summarizeTimelines(plan, results.timelines());
        assertEquals(group, timelineSummary.columns().subList(0, group.size()));
        assertEquals(List.of("0", "300"), timelineSummary.column("drift"));
        // Rows carry their drift: runs go conditions, then seed.
        assertEquals(List.of("quiet", "3", "20", "40", "8", "1", "0", "0", "0"), results.runs().rows().get(0).subList(0, 9));
        assertEquals(List.of("quiet", "3", "20", "40", "8", "1", "0", "0", "300"), results.runs().rows().get(2).subList(0, 9));
        assertEquals(List.of("0", "0", "300", "300"), results.timelines().column("drift"));
        // Each drift-300 row is that run under drift 300. At seed 1 the three servers draw 1028, 1007, and 862: n3,
        // first to time out with exact clocks (31 ticks, leading at t=35), now fires at ceil(31000 / 862) = 36, after
        // n1's timeout of 32 at ceil(32000 / 1028) = 32, so n1 leads at t=36 instead.
        var drifted = RunMetrics.of(new Quiet("quiet", false, new int[1]).run(new NetworkConditions(1, 0, 0, 300), three));
        assertEquals(Long.toString(drifted.get(Metric.FIRST_LEADER_TICK).orElseThrow()),
                results.runs().column("first_leader_tick").get(2));
        assertEquals("35", results.runs().column("first_leader_tick").get(0));
        assertEquals("36", results.runs().column("first_leader_tick").get(2));
        // A drift of 0 draws nothing: each row is the row of the plan without a drift, less its drift cell.
        var zeroPlan = new ExperimentPlan("p", List.of("quiet"), List.of(1L, 2L), drifts.subList(0, 1), List.of(),
                List.of(Series.TERM), List.of(three));
        var plainPlan = new ExperimentPlan("p", List.of("quiet"), List.of(1L, 2L), List.of(new Variation(0, 0)),
                List.of(), List.of(Series.TERM), List.of(three));
        assertEquals(identity.subList(0, identity.size() - 1), ExperimentRunner.runColumns(plainPlan));
        assertEquals(group.subList(0, group.size() - 1), ExperimentRunner.groupColumns(plainPlan));
        var named = runner(calls).execute(zeroPlan);
        var unnamed = runner(calls).execute(plainPlan);
        assertEquals(2, named.runs().rows().size());
        assertEquals(unnamed.runs().rows().size(), named.runs().rows().size());
        for (int i = 0; i < named.runs().rows().size(); i++) {
            var row = new ArrayList<>(named.runs().rows().get(i));
            assertEquals("0", row.remove(8));
            assertEquals(unnamed.runs().rows().get(i), row);
            var timeline = new ArrayList<>(named.timelines().rows().get(i));
            assertEquals("0", timeline.remove(8));
            assertEquals(unnamed.timelines().rows().get(i), timeline);
        }
        for (int i = 0; i < named.series().rows().size(); i++) {
            var sample = new ArrayList<>(named.series().rows().get(i));
            assertEquals("0", sample.remove(7));
            assertEquals(unnamed.series().rows().get(i), sample);
        }
    }

    private void clustersTooSmallForAScenarioFailBeforeAnythingRuns() {
        int[] calls = {0};
        var runner = runner(calls);
        var plan = shapedPlan(List.of("quiet", "command"), List.of(new ClusterShape(5, 20, 40, 8),
                new ClusterShape(2, 20, 40, 8)), List.of());
        try {
            runner.execute(plan);
            throw new AssertionError("Expected a rejected cluster");
        } catch (IllegalArgumentException rejected) {
            assertEquals("Scenario quiet needs at least 3 nodes, not cluster nodes=2 timeout=20-40 heartbeat=8",
                    rejected.getMessage());
        }
        assertEquals(0, calls[0]);
        assertThrows(IllegalArgumentException.class, () -> runner.requireRunnable(plan));
        // Exactly the minimum is enough.
        runner.requireRunnable(shapedPlan(List.of("quiet"), List.of(new ClusterShape(3, 20, 40, 8)), List.of()));
        assertEquals(0, calls[0]);
    }

    private void timelineSummaryDescribesEachGroupsTimeMetrics() {
        int[] calls = {0};
        var plan = plan(List.of("command", "quiet"), List.of(1L, 2L, 3L));
        var timelines = runner(calls).execute(plan).timelines();
        var summary = ExperimentRunner.summarizeTimelines(plan, timelines);
        var columns = new ArrayList<>(ExperimentRunner.GROUP_COLUMNS);
        columns.add("runs");
        for (TimeMetric metric : TimeMetric.reported(plan.series())) {
            columns.addAll(List.of(metric.column() + "_n", metric.column() + "_mean", metric.column() + "_min",
                    metric.column() + "_max"));
        }
        assertEquals(columns, summary.columns());
        assertEquals(4, summary.rows().size());
        assertEquals(timelines.summary(ExperimentRunner.GROUP_COLUMNS, List.of("settled_tick")).column("settled_tick_mean"),
                summary.column("settled_tick_mean"));
        var shaped = shapedPlan(List.of("quiet"), List.of(new ClusterShape(3, 20, 40, 8)), List.of());
        assertEquals(ExperimentRunner.groupColumns(shaped), ExperimentRunner.summarizeTimelines(shaped,
                runner(calls).execute(shaped).timelines()).columns().subList(0, 7));
    }

    private void clientMetricsAreColumnsOnlyWhenThePlanAsks() {
        int[] calls = {0};
        var plain = plan(List.of("quiet"), List.of(1L));
        var measuring = new ExperimentPlan("p", List.of("quiet"), List.of(1L), List.of(new Variation(0, 0)), List.of(),
                List.of(), List.of(), java.util.Set.of(Metric.Group.CLIENTS));
        var run = java.util.Arrays.stream(Metric.values()).filter(metric -> metric.group() == Metric.Group.RUN).toList();
        assertEquals(run, ExperimentRunner.metrics(plain));
        assertEquals(java.util.Arrays.stream(Metric.values()).filter(metric -> metric.group() == Metric.Group.RUN
                || metric.group() == Metric.Group.CLIENTS).toList(), ExperimentRunner.metrics(measuring));
        var table = runner(calls).run(measuring);
        assertEquals(List.of("client_commands", "client_requests", "client_completed", "client_executed",
                "client_duplicates"), table.columns().subList(table.columns().size() - 5, table.columns().size()));
        // A run without clients measures 0 for each of them.
        assertEquals(List.of("0", "0", "0", "0", "0"), table.rows().getFirst().subList(table.columns().size() - 5,
                table.columns().size()));
        var summary = ExperimentRunner.summarize(measuring, table);
        assertEquals(List.of("0.00"), summary.column("client_duplicates_mean"));
        assertFalse(ExperimentRunner.summarize(plain, runner(calls).run(plain)).columns().contains("client_duplicates_n"));
        // ADR-0018: the read metrics come last, and only with metrics reads.
        var reading = new ExperimentPlan("p", List.of("quiet"), List.of(1L), List.of(new Variation(0, 0)), List.of(),
                List.of(), List.of(), java.util.Set.of(Metric.Group.READS));
        assertEquals(java.util.Arrays.stream(Metric.values()).filter(metric -> metric.group() == Metric.Group.RUN
                || metric.group() == Metric.Group.READS).toList(), ExperimentRunner.metrics(reading));
        var all = new ExperimentPlan("p", List.of("quiet"), List.of(1L), List.of(new Variation(0, 0)), List.of(),
                List.of(), List.of(), java.util.Set.of(Metric.Group.DISK, Metric.Group.SEEN, Metric.Group.PLACES,
                        Metric.Group.SIZES,
                        Metric.Group.RETENTION, Metric.Group.CLOCKS,
                        Metric.Group.FIFO,
                        Metric.Group.ROUNDS, Metric.Group.LEASE, Metric.Group.EXPIRY, Metric.Group.LOAD,
                        Metric.Group.SESSIONS, Metric.Group.MEMBERSHIP, Metric.Group.SNAPSHOTS, Metric.Group.TRANSFERS,
                        Metric.Group.READS, Metric.Group.CLIENTS));
        assertEquals(List.of(Metric.values()), ExperimentRunner.metrics(all));
        // ADR-0036: the seen metrics come after every other column, places included, so a plan that adds them keeps
        // the columns of the same plan without them as a prefix (EXP-0040's H1 compares EXP-0039's tables so).
        var placesAndSeen = ExperimentRunner.metrics(new ExperimentPlan("p", List.of("quiet"), List.of(1L),
                List.of(new Variation(0, 0)), List.of(), List.of(), List.of(),
                java.util.Set.of(Metric.Group.PLACES, Metric.Group.SEEN)));
        assertEquals(List.of(Metric.FAR_MESSAGES, Metric.FIRST_LEADER, Metric.MISSED_OWN_WRITES, Metric.BACKWARD_READS,
                Metric.HELD_READS), placesAndSeen.subList(placesAndSeen.size() - 5, placesAndSeen.size()));
        // ADR-0030: the retention metrics come last, and only with metrics retention; 0 without registered clients.
        var retaining = runner(calls).run(new ExperimentPlan("p", List.of("quiet"), List.of(1L),
                List.of(new Variation(0, 0)), List.of(), List.of(), List.of(), java.util.Set.of(Metric.Group.RETENTION)));
        int retentionColumns = retaining.columns().size();
        assertEquals(List.of("duplicate_registrations", "sessions_evicted", "sessions_peak", "sessions_lost",
                "keepalive_retries"), retaining.columns().subList(retentionColumns - 5, retentionColumns));
        assertEquals(List.of("0", "0", "0", "0", "0"),
                retaining.rows().getFirst().subList(retentionColumns - 5, retentionColumns));
        assertFalse(table.columns().contains("sessions_peak"));
        // ADR-0019: the transfer metrics come last, and only with metrics transfers; 0 without transfers.
        var transferring = runner(calls).run(new ExperimentPlan("p", List.of("quiet"), List.of(1L),
                List.of(new Variation(0, 0)), List.of(), List.of(), List.of(), java.util.Set.of(Metric.Group.TRANSFERS)));
        assertEquals(List.of("transfers", "transfers_completed", "transfers_aborted", "transfer_ticks"),
                transferring.columns().subList(transferring.columns().size() - 4, transferring.columns().size()));
        assertEquals(List.of("0", "0", "0", "0"), transferring.rows().getFirst().subList(transferring.columns().size() - 4,
                transferring.columns().size()));
        var read = runner(calls).run(reading);
        assertEquals(List.of("client_reads", "stale_reads", "read_ticks"),
                read.columns().subList(read.columns().size() - 3, read.columns().size()));
        assertEquals(List.of("0", "0", "0"), read.rows().getFirst().subList(read.columns().size() - 3, read.columns().size()));
        assertFalse(table.columns().contains("stale_reads"));
        // ADR-0020: the snapshot metrics come last, and only with metrics snapshots; 0 snapshots without a threshold.
        var compacting = runner(calls).run(new ExperimentPlan("p", List.of("quiet"), List.of(1L),
                List.of(new Variation(0, 0)), List.of(), List.of(), List.of(), java.util.Set.of(Metric.Group.SNAPSHOTS)));
        int columns = compacting.columns().size();
        assertEquals(List.of("snapshots_taken", "snapshots_sent", "snapshots_installed", "entries_sent", "max_log"),
                compacting.columns().subList(columns - 5, columns));
        assertEquals(List.of("0", "0", "0"), compacting.rows().getFirst().subList(columns - 5, columns - 2));
        assertFalse(table.columns().contains("max_log"));
        // ADR-0021: the membership metrics come last, and only with metrics membership; 0 without changes.
        var changing = runner(calls).run(new ExperimentPlan("p", List.of("quiet"), List.of(1L),
                List.of(new Variation(0, 0)), List.of(), List.of(), List.of(), java.util.Set.of(Metric.Group.MEMBERSHIP)));
        int changeColumns = changing.columns().size();
        assertEquals(List.of("membership_changes", "membership_committed", "membership_aborted", "membership_ticks"),
                changing.columns().subList(changeColumns - 4, changeColumns));
        assertEquals(List.of("0", "0", "0", "0"), changing.rows().getFirst().subList(changeColumns - 4, changeColumns));
        assertFalse(compacting.columns().contains("membership_changes"));
        // ADR-0022: the session and load metrics come last, and only when asked for; without clients the finish
        // tick is missing, an empty cell, and the rest are 0.
        var sessions = runner(calls).run(new ExperimentPlan("p", List.of("quiet"), List.of(1L),
                List.of(new Variation(0, 0)), List.of(), List.of(), List.of(),
                java.util.Set.of(Metric.Group.SESSIONS, Metric.Group.LOAD)));
        int sessionColumns = sessions.columns().size();
        assertEquals(List.of("client_finish", "reordered_writes", "session_size", "busiest_messages"),
                sessions.columns().subList(sessionColumns - 4, sessionColumns));
        assertEquals(List.of("", "0", "0"), sessions.rows().getFirst().subList(sessionColumns - 4, sessionColumns - 1));
        assertFalse(changing.columns().contains("client_finish"));
        // ADR-0023: the expiry metrics come last, and only with metrics expiry; 0 without registered sessions.
        var expiring = runner(calls).run(new ExperimentPlan("p", List.of("quiet"), List.of(1L),
                List.of(new Variation(0, 0)), List.of(), List.of(), List.of(), java.util.Set.of(Metric.Group.EXPIRY)));
        int expiryColumns = expiring.columns().size();
        assertEquals(List.of("registrations", "sessions_expired", "expired_replies", "sessions_live"),
                expiring.columns().subList(expiryColumns - 4, expiryColumns));
        assertEquals(List.of("0", "0", "0", "0"), expiring.rows().getFirst().subList(expiryColumns - 4, expiryColumns));
        assertFalse(sessions.columns().contains("sessions_live"));
    }

    private void committingAddsTwoStallColumnsOnlyWhenAsked() {
        // ADR-0031: series committing adds stalled_ticks and longest_stall, after unconfirmed_ticks when that is asked
        // for too, to the timeline table and its summary; without it the columns are as before.
        assertEquals(List.of(TimeMetric.UNAVAILABLE_TICKS, TimeMetric.STALE_TICKS, TimeMetric.SETTLED_TICK,
                TimeMetric.STALLED_TICKS, TimeMetric.LONGEST_STALL), TimeMetric.reported(List.of(Series.COMMITTING)));
        assertEquals(List.of(TimeMetric.values()), TimeMetric.reported(List.of(Series.COMMITTING, Series.CONFIRMED)));
        assertEquals(List.of(TimeMetric.UNAVAILABLE_TICKS, TimeMetric.STALE_TICKS, TimeMetric.SETTLED_TICK,
                TimeMetric.UNCONFIRMED_TICKS), TimeMetric.reported(List.of(Series.CONFIRMED, Series.AVAILABLE)));
        int[] calls = {0};
        var plan = new ExperimentPlan("p", List.of("command", "quiet"), List.of(1L), List.of(new Variation(0, 0)),
                List.of(), List.of(Series.CONFIRMED, Series.COMMITTING));
        var results = runner(calls).execute(plan);
        var timelines = results.timelines();
        int columns = timelines.columns().size();
        assertEquals(List.of("unconfirmed_ticks", "stalled_ticks", "longest_stall"),
                timelines.columns().subList(columns - 3, columns));
        // x=1 is handed to the leader at t=50 and appended; its AppendEntries arrive at t=52 and the replies at t=54,
        // when the leader commits it: committing at 54 to 73 (window 20), then 27 stalled ticks to t=100, one stall.
        // The quiet run commits nothing: both cells are empty.
        assertEquals(List.of("27", "27"), timelines.rows().get(0).subList(columns - 2, columns));
        assertEquals(List.of("", ""), timelines.rows().get(1).subList(columns - 2, columns));
        assertEquals("longest_stall_max", ExperimentRunner.summarizeTimelines(plan, timelines).columns().getLast());
        // The series table samples committing like any series: 1 at t=60 and 70, 0 at the other tens.
        var command = results.series().rows().stream().filter(row -> row.get(0).equals("command")
                && row.get(3).equals("committing")).map(row -> row.get(6)).toList();
        assertEquals(List.of("0.00", "0.00", "0.00", "0.00", "0.00", "0.00", "1.00", "1.00", "0.00", "0.00", "0.00"), command);
    }
}
