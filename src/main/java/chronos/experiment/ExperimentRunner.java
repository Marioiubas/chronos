package chronos.experiment;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Objects;
import java.util.OptionalLong;
import java.util.TreeMap;

/**
 * Runs every run of a plan, one after another on the calling thread, and measures each
 * (ADR-0011): its metrics and its timeline (ADR-0014), both from the same finished run.
 * The scenario catalog is injected, so the runner knows no demo by name. A run without a
 * plan cluster uses its scenario's own (ADR-0015).
 */
public final class ExperimentRunner {
    /** The plan columns that identify a run, before the metric columns. */
    public static final List<String> RUN_COLUMNS = List.of("scenario", "seed", "jitter", "loss");
    /** The columns that identify a group of runs in a summary. */
    public static final List<String> GROUP_COLUMNS = List.of("scenario", "jitter", "loss");
    /** The columns after the group's in the series table. */
    public static final List<String> SAMPLE_COLUMNS = List.of("series", "tick", "runs", "mean", "min", "max");
    /** Ticks between the samples of the series table; the time metrics use every tick. */
    public static final long SERIES_STEP = 10;

    /**
     * What one execution of a plan measures. {@code runs} has one row per run with every
     * {@link Metric} the plan reports ({@link #metrics}); {@code timelines} one row per run with its last tick and every
     * {@link TimeMetric}; {@code series} one row per group, requested {@link Series}, and
     * sampled tick, with the runs that reached the tick and their mean, minimum, and maximum.
     * In a plan with {@code cluster} lines, every table has {@link ExperimentPlan#clusterColumns()}
     * after the scenario.
     */
    public record Results(ResultTable runs, ResultTable timelines, ResultTable series) {}

    private final TreeMap<String, Scenario> catalog = new TreeMap<>();

    public ExperimentRunner(Collection<? extends Scenario> scenarios) {
        for (Scenario scenario : scenarios) {
            if (catalog.put(Objects.requireNonNull(scenario.name(), "name"), scenario) != null) {
                throw new IllegalArgumentException("Two scenarios are named " + scenario.name());
            }
        }
    }

    /** The scenario names this runner can run, in alphabetical order. */
    public List<String> scenarioNames() {
        return List.copyOf(catalog.keySet());
    }

    /**
     * Fails on the first scenario the catalog does not know, or the first plan cluster with
     * fewer nodes than a scenario needs, before anything runs.
     */
    public void requireRunnable(ExperimentPlan plan) {
        for (String name : plan.scenarios()) {
            Scenario scenario = scenario(name);
            for (ClusterShape cluster : plan.clusters()) {
                if (cluster.nodes() < scenario.minimumNodes()) {
                    throw new IllegalArgumentException("Scenario " + name + " needs at least "
                            + scenario.minimumNodes() + " nodes, not cluster " + cluster.format());
                }
            }
        }
    }

    /**
     * The columns that identify a run of {@code plan}: {@link #RUN_COLUMNS}, with the cluster's if it has any, and
     * {@code drift} after {@code loss} if its conditions name one (ADR-0029).
     */
    public static List<String> runColumns(ExperimentPlan plan) {
        return withClusters(plan, RUN_COLUMNS);
    }

    /**
     * The columns that identify a group of {@code plan}: {@link #GROUP_COLUMNS}, with the cluster's if it has any,
     * and {@code drift} after {@code loss} if its conditions name one (ADR-0029).
     */
    public static List<String> groupColumns(ExperimentPlan plan) {
        return withClusters(plan, GROUP_COLUMNS);
    }

    /**
     * {@code columns} with the plan's cluster columns after the first, none without {@code cluster} lines, and the
     * drift column last (after {@code loss}) when the plan's conditions name a drift.
     */
    private static List<String> withClusters(ExperimentPlan plan, List<String> columns) {
        var all = new ArrayList<String>();
        all.add(columns.getFirst());
        all.addAll(plan.clusterColumns());
        all.addAll(columns.subList(1, columns.size()));
        if (plan.namesDrift()) {
            all.add(ExperimentPlan.Variation.DRIFT_COLUMN);
        }
        return List.copyOf(all);
    }

    /** One row per run, in plan order: the run's identity, then every metric the plan reports. */
    public ResultTable run(ExperimentPlan plan) {
        return execute(plan).runs();
    }

    /** Runs every run of the plan once and measures it both ways; rows are in plan order. */
    public Results execute(ExperimentPlan plan) {
        requireRunnable(plan);
        List<Metric> measured = metrics(plan);
        var runColumns = new ArrayList<>(runColumns(plan));
        for (Metric metric : measured) {
            runColumns.add(metric.column());
        }
        var timelineColumns = new ArrayList<>(runColumns(plan));
        timelineColumns.add("end_tick");
        List<TimeMetric> timeMetrics = TimeMetric.reported(plan.series());
        for (TimeMetric metric : timeMetrics) {
            timelineColumns.add(metric.column());
        }
        var runRows = new ArrayList<List<String>>();
        var timelineRows = new ArrayList<List<String>>();
        var groups = new LinkedHashMap<List<String>, List<Timeline>>();
        for (ExperimentPlan.RunSpec spec : plan.runs()) {
            Scenario scenario = scenario(spec.scenario());
            ScenarioRun run = scenario.run(spec.conditions(), spec.cluster().orElse(scenario.shape()));
            RunMetrics metrics = RunMetrics.of(run);
            Timeline timeline = Timeline.of(run);
            var group = new ArrayList<String>();
            group.add(spec.scenario());
            spec.cluster().ifPresent(cluster -> group.addAll(cluster.cells()));
            String jitter = Long.toString(spec.variation().jitter());
            String loss = Integer.toString(spec.variation().loss());
            var identity = new ArrayList<>(group);
            identity.addAll(List.of(Long.toString(spec.seed()), jitter, loss));
            group.addAll(List.of(jitter, loss));
            // ADR-0029: the drift, when the plan names one, is the last identity and group cell.
            spec.variation().drift().ifPresent(drift -> {
                identity.add(Integer.toString(drift));
                group.add(Integer.toString(drift));
            });
            var runRow = new ArrayList<>(identity);
            for (Metric metric : measured) {
                runRow.add(cell(metrics.get(metric)));
            }
            runRows.add(runRow);
            var timelineRow = new ArrayList<>(identity);
            timelineRow.add(Long.toString(timeline.end()));
            for (TimeMetric metric : timeMetrics) {
                timelineRow.add(cell(timeline.metric(metric)));
            }
            timelineRows.add(timelineRow);
            groups.computeIfAbsent(List.copyOf(group), key -> new ArrayList<>()).add(timeline);
        }
        return new Results(new ResultTable(runColumns, runRows), new ResultTable(timelineColumns, timelineRows),
                sampleSeries(groupColumns(plan), groups, plan.series()));
    }

    /** Every {@link #SERIES_STEP}th tick of each requested series, described over the group's runs that reached it. */
    private static ResultTable sampleSeries(List<String> groupColumns, LinkedHashMap<List<String>, List<Timeline>> groups,
            List<Series> requested) {
        var columns = new ArrayList<>(groupColumns);
        columns.addAll(SAMPLE_COLUMNS);
        var rows = new ArrayList<List<String>>();
        for (var group : groups.entrySet()) {
            long last = group.getValue().stream().mapToLong(Timeline::end).max().orElseThrow();
            for (Series series : requested) {
                for (long tick = 0; tick <= last; tick += SERIES_STEP) {
                    var cells = new ArrayList<String>();
                    for (Timeline timeline : group.getValue()) {
                        if (tick <= timeline.end()) {
                            cells.add(Long.toString(timeline.value(series, tick)));
                        }
                    }
                    var row = new ArrayList<>(group.getKey());
                    row.add(series.column());
                    row.add(Long.toString(tick));
                    row.addAll(ResultTable.describe(cells));
                    rows.add(row);
                }
            }
        }
        return new ResultTable(columns, rows);
    }

    private static String cell(OptionalLong value) {
        return value.isPresent() ? Long.toString(value.getAsLong()) : "";
    }

    /** The metrics a run of {@code plan} reports: every {@link Metric.Group#RUN} one, and each group it measures. */
    public static List<Metric> metrics(ExperimentPlan plan) {
        return Arrays.stream(Metric.values()).filter(metric -> plan.measures(metric.group())).toList();
    }

    /** The per-group summary of {@code plan}'s run table, over every metric it reports. */
    public static ResultTable summarize(ExperimentPlan plan, ResultTable runs) {
        var metrics = new ArrayList<String>();
        for (Metric metric : metrics(plan)) {
            metrics.add(metric.column());
        }
        return runs.summary(groupColumns(plan), metrics);
    }

    /** The per-group summary of {@code plan}'s timeline table, over every time metric it reports (ADR-0015, ADR-0025). */
    public static ResultTable summarizeTimelines(ExperimentPlan plan, ResultTable timelines) {
        var metrics = new ArrayList<String>();
        for (TimeMetric metric : TimeMetric.reported(plan.series())) {
            metrics.add(metric.column());
        }
        return timelines.summary(groupColumns(plan), metrics);
    }

    private Scenario scenario(String name) {
        Scenario scenario = catalog.get(name);
        if (scenario == null) {
            throw new IllegalArgumentException("Unknown scenario " + name + "; known: " + String.join(", ", catalog.keySet()));
        }
        return scenario;
    }
}
