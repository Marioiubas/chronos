package chronos.experiment;

import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Objects;
import java.util.TreeMap;

/**
 * Runs every run of a plan, one after another on the calling thread, and measures each
 * (ADR-0011). The scenario catalog is injected, so the runner knows no demo by name.
 */
public final class ExperimentRunner {
    /** The plan columns that identify a run, before the metric columns. */
    public static final List<String> RUN_COLUMNS = List.of("scenario", "seed", "jitter", "loss");
    /** The columns that identify a group of runs in a summary. */
    public static final List<String> GROUP_COLUMNS = List.of("scenario", "jitter", "loss");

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
        requireKnown(plan);
        var columns = new ArrayList<>(RUN_COLUMNS);
        for (Metric metric : Metric.values()) {
            columns.add(metric.column());
        }
        var rows = new ArrayList<List<String>>();
        for (ExperimentPlan.RunSpec spec : plan.runs()) {
            RunMetrics metrics = RunMetrics.of(scenario(spec.scenario()).run(spec.conditions()));
            var row = new ArrayList<>(List.of(spec.scenario(), Long.toString(spec.seed()),
                    Long.toString(spec.variation().jitter()), Integer.toString(spec.variation().loss())));
            for (Metric metric : Metric.values()) {
                var value = metrics.get(metric);
                row.add(value.isPresent() ? Long.toString(value.getAsLong()) : "");
            }
            rows.add(row);
        }
        return new ResultTable(columns, rows);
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
