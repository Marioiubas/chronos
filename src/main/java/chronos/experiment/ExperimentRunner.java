package chronos.experiment;

import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Objects;
import java.util.OptionalLong;
import java.util.TreeMap;

/**
 * Runs every run of a plan, one after another on the calling thread, and measures each
 * (ADR-0011): its metrics and its timeline (ADR-0014), both from the same finished run.
 * The scenario catalog is injected, so the runner knows no demo by name.
 */
public final class ExperimentRunner {
    /** The plan columns that identify a run, before the metric columns. */
    public static final List<String> RUN_COLUMNS = List.of("scenario", "seed", "jitter", "loss");
    /** The columns that identify a group of runs in a summary. */
    public static final List<String> GROUP_COLUMNS = List.of("scenario", "jitter", "loss");
    /** Ticks between the samples of the series table; the time metrics use every tick. */
    public static final long SERIES_STEP = 10;

    /**
     * What one execution of a plan measures. {@code runs} has one row per run with every
     * {@link Metric}; {@code timelines} one row per run with its last tick and every
     * {@link TimeMetric}; {@code series} one row per group, requested {@link Series}, and
     * sampled tick, with the runs that reached the tick and their mean, minimum, and maximum.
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

    /** Fails on the first scenario the catalog does not know, before anything runs. */
    public void requireKnown(ExperimentPlan plan) {
        for (String name : plan.scenarios()) {
            scenario(name);
        }
    }

    /** One row per run, in plan order: the run's identity, then every metric. */
    public ResultTable run(ExperimentPlan plan) {
        return execute(plan).runs();
    }

    /** Runs every run of the plan once and measures it both ways; rows are in plan order. */
    public Results execute(ExperimentPlan plan) {
        requireKnown(plan);
        var runColumns = new ArrayList<>(RUN_COLUMNS);
        for (Metric metric : Metric.values()) {
            runColumns.add(metric.column());
        }
        var timelineColumns = new ArrayList<>(RUN_COLUMNS);
        timelineColumns.add("end_tick");
        for (TimeMetric metric : TimeMetric.values()) {
            timelineColumns.add(metric.column());
        }
        var runRows = new ArrayList<List<String>>();
        var timelineRows = new ArrayList<List<String>>();
        var groups = new LinkedHashMap<List<String>, List<Timeline>>();
        for (ExperimentPlan.RunSpec spec : plan.runs()) {
            ScenarioRun run = scenario(spec.scenario()).run(spec.conditions());
            RunMetrics metrics = RunMetrics.of(run);
            Timeline timeline = Timeline.of(run);
            List<String> identity = List.of(spec.scenario(), Long.toString(spec.seed()),
                    Long.toString(spec.variation().jitter()), Integer.toString(spec.variation().loss()));
            var runRow = new ArrayList<>(identity);
            for (Metric metric : Metric.values()) {
                runRow.add(cell(metrics.get(metric)));
            }
            runRows.add(runRow);
            var timelineRow = new ArrayList<>(identity);
            timelineRow.add(Long.toString(timeline.end()));
            for (TimeMetric metric : TimeMetric.values()) {
                timelineRow.add(cell(timeline.metric(metric)));
            }
            timelineRows.add(timelineRow);
            groups.computeIfAbsent(List.of(identity.get(0), identity.get(2), identity.get(3)), key -> new ArrayList<>())
                    .add(timeline);
        }
        return new Results(new ResultTable(runColumns, runRows), new ResultTable(timelineColumns, timelineRows),
                sampleSeries(groups, plan.series()));
    }

    /** Every {@link #SERIES_STEP}th tick of each requested series, described over the group's runs that reached it. */
    private static ResultTable sampleSeries(LinkedHashMap<List<String>, List<Timeline>> groups, List<Series> requested) {
        var columns = new ArrayList<>(GROUP_COLUMNS);
        columns.addAll(List.of("series", "tick", "runs", "mean", "min", "max"));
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

    /** The per-group summary of a run table, over every metric. */
    public static ResultTable summarize(ResultTable runs) {
        var metrics = new ArrayList<String>();
        for (Metric metric : Metric.values()) {
            metrics.add(metric.column());
        }
        return runs.summary(GROUP_COLUMNS, metrics);
    }

    private Scenario scenario(String name) {
        Scenario scenario = catalog.get(name);
        if (scenario == null) {
            throw new IllegalArgumentException("Unknown scenario " + name + "; known: " + String.join(", ", catalog.keySet()));
        }
        return scenario;
    }
}
