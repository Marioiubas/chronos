package chronos.app;

import chronos.chart.BarChart;
import chronos.chart.ChartData;
import chronos.chart.LineChart;
import chronos.chart.LineData;
import chronos.experiment.ClusterShape;
import chronos.experiment.ExperimentPlan;
import chronos.experiment.ExperimentRunner;
import chronos.experiment.Metric;
import chronos.experiment.ResultTable;
import chronos.experiment.Series;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import javax.imageio.ImageIO;

/**
 * The experiment commands (ADR-0011): {@code experiment PLAN} prints one CSV row per
 * run; {@code report PLAN DIR} writes the run table and the summary with a provenance
 * line, and one bar chart per {@code chart} line (per cluster, in a plan with {@code cluster}
 * lines; ADR-0015). File and image I/O stay here.
 */
final class ExperimentCommands {
    /** The width of a chart with up to {@link #FULL_WIDTH_BARS} bars; wider charts keep their slot (see {@link #chartWidth}). */
    static final int CHART_WIDTH = 1100;
    static final int CHART_HEIGHT = 560;
    static final int FULL_WIDTH_BARS = 10;
    /** Characters per label line; one line fits a bar's slot in a ten-bar chart. */
    static final int LABEL_LINE = 16;

    private ExperimentCommands() {}

    /** A parsed plan with a runner that knows every scenario it names. */
    record Loaded(ExperimentPlan plan, ExperimentRunner runner) {}

    /** Reads, parses, and resolves a plan; any problem is reported as invalid input. */
    static Loaded load(String file) {
        Path path = Path.of(file);
        String text;
        try {
            text = Files.readString(path, StandardCharsets.UTF_8);
        } catch (IOException unreadable) {
            throw new IllegalArgumentException("Cannot read plan " + file + ": " + unreadable.getMessage(), unreadable);
        }
        ExperimentPlan plan = ExperimentPlan.parse(text);
        Path directory = path.toAbsolutePath().getParent();
        return new Loaded(plan, ScenarioCatalog.runnerFor(plan, directory));
    }

    /** The run table as CSV: deterministic, with no provenance, so it can be compared as a fixture. */
    static String csv(Loaded loaded) {
        return loaded.runner().run(loaded.plan()).toCsv();
    }

    /** The per-run timeline table as CSV (ADR-0014), like {@link #csv}: no provenance. */
    static String timelineCsv(Loaded loaded) {
        return loaded.runner().execute(loaded.plan()).timelines().toCsv();
    }

    /**
     * Runs the plan and writes its files into {@code directory}; returns one line per file
     * written. A plan with {@code series} lines also gets its timeline table, the timeline's
     * summary (ADR-0015), the series table, and one line chart per series and conditions
     * (ADR-0014). In a plan with {@code cluster} lines, every chart is drawn once per cluster,
     * with the cluster's tag in its file name. A line chart's file name ends with its conditions'
     * jitter and loss, and with a drift, {@code -dD} after the loss (ADR-0029).
     */
    static List<String> report(Loaded loaded, Path directory, Provenance provenance) {
        ExperimentPlan plan = loaded.plan();
        if (!plan.series().isEmpty() && plan.scenarios().size() > LineData.MAX_LINES) {
            throw new IllegalArgumentException("A plan with series lines can chart at most " + LineData.MAX_LINES
                    + " scenarios, not " + plan.scenarios().size());
        }
        ExperimentRunner.Results results = loaded.runner().execute(plan);
        ResultTable runs = results.runs();
        ResultTable summary = ExperimentRunner.summarize(plan, runs);
        List<Optional<ClusterShape>> clusters = plan.clusters().isEmpty() ? List.of(Optional.empty())
                : plan.clusters().stream().map(Optional::of).toList();
        String header = provenance.line(plan.name(), runs.rows().size()) + "\n";
        var written = new ArrayList<String>();
        try {
            Files.createDirectories(directory);
            Path runsFile = directory.resolve(plan.name() + "-runs.csv");
            Files.writeString(runsFile, header + runs.toCsv(), StandardCharsets.UTF_8);
            written.add("# wrote " + runsFile + " (" + runs.rows().size() + " runs)");
            Path summaryFile = directory.resolve(plan.name() + "-summary.csv");
            Files.writeString(summaryFile, header + summary.toCsv(), StandardCharsets.UTF_8);
            written.add("# wrote " + summaryFile + " (" + summary.rows().size() + " groups)");
            for (Metric metric : plan.charts()) {
                for (Optional<ClusterShape> cluster : clusters) {
                    Path png = directory.resolve(plan.name() + "-" + metric.column() + tag(cluster) + ".png");
                    ChartData data = chart(plan, summary, metric, cluster);
                    var image = new BarChart(data, chartWidth(data.bars().size()), CHART_HEIGHT).render();
                    if (!ImageIO.write(image, "png", png.toFile())) {
                        throw new IllegalStateException("No PNG writer is available");
                    }
                    written.add("# wrote " + png + " (chart of " + metric.column() + ")");
                }
            }
            if (!plan.series().isEmpty()) {
                Path timelineFile = directory.resolve(plan.name() + "-timeline.csv");
                Files.writeString(timelineFile, header + results.timelines().toCsv(), StandardCharsets.UTF_8);
                written.add("# wrote " + timelineFile + " (" + results.timelines().rows().size() + " runs)");
                ResultTable timelineSummary = ExperimentRunner.summarizeTimelines(plan, results.timelines());
                Path timelineSummaryFile = directory.resolve(plan.name() + "-timeline-summary.csv");
                Files.writeString(timelineSummaryFile, header + timelineSummary.toCsv(), StandardCharsets.UTF_8);
                written.add("# wrote " + timelineSummaryFile + " (" + timelineSummary.rows().size() + " groups)");
                Path seriesFile = directory.resolve(plan.name() + "-series.csv");
                Files.writeString(seriesFile, header + results.series().toCsv(), StandardCharsets.UTF_8);
                written.add("# wrote " + seriesFile + " (" + results.series().rows().size() + " samples)");
                for (Series series : plan.series()) {
                    for (Optional<ClusterShape> cluster : clusters) {
                        for (ExperimentPlan.Variation variation : plan.variations()) {
                            Path png = directory.resolve(plan.name() + "-" + series.column() + tag(cluster) + "-j"
                                    + variation.jitter() + "-l" + variation.loss()
                                    + (variation.drift().isPresent() ? "-d" + variation.drift().getAsInt() : "")
                                    + ".png");
                            var image = new LineChart(lines(plan, results.series(), series, variation, cluster),
                                    CHART_WIDTH, CHART_HEIGHT).render();
                            if (!ImageIO.write(image, "png", png.toFile())) {
                                throw new IllegalStateException("No PNG writer is available");
                            }
                            written.add("# wrote " + png + " (line chart of " + series.column() + ")");
                        }
                    }
                }
            }
        } catch (IOException failed) {
            throw new UncheckedIOException("Cannot write the report into " + directory, failed);
        }
        return List.copyOf(written);
    }

    /**
     * {@link #CHART_WIDTH}, widened in proportion beyond {@link #FULL_WIDTH_BARS} bars so every
     * bar keeps the slot of a ten-bar chart and a {@link #LABEL_LINE}-character line still fits.
     */
    static int chartWidth(int bars) {
        return Math.max(CHART_WIDTH, CHART_WIDTH * bars / FULL_WIDTH_BARS);
    }

    /**
     * {@code -n5-t20-40-h8} for a plan cluster ({@code -n5-t20-40-h8-lat2} with a latency, and
     * {@code -snap16} after it with a snapshot threshold), and nothing without one, as in the
     * earlier file names.
     */
    static String tag(Optional<ClusterShape> cluster) {
        return cluster.map(shape -> "-" + shape.tag()).orElse("");
    }

    /** The cells of a cluster's identity columns, or none without a cluster. */
    private static Map<String, String> cells(Optional<ClusterShape> cluster) {
        var cells = new LinkedHashMap<String, String>();
        cluster.ifPresent(shape -> {
            for (int i = 0; i < shape.columns().size(); i++) {
                cells.put(shape.columns().get(i), shape.cells().get(i));
            }
        });
        return cells;
    }

    /** The cluster as a subtitle prefix, or nothing without one. */
    private static String caption(Optional<ClusterShape> cluster) {
        return cluster.map(shape -> "cluster " + shape.format() + "; ").orElse("");
    }

    /**
     * One line per scenario: the series' mean over the group's runs at each sampled tick, for
     * one set of conditions (with a drift, only that drift's group: ADR-0029) and, in a plan with
     * {@code cluster} lines, one cluster.
     */
    static LineData lines(ExperimentPlan plan, ResultTable series, Series which, ExperimentPlan.Variation variation,
            Optional<ClusterShape> cluster) {
        String jitter = Long.toString(variation.jitter());
        String loss = Integer.toString(variation.loss());
        var lines = new ArrayList<LineData.Line>();
        for (String scenario : plan.scenarios()) {
            var wanted = cells(cluster);
            wanted.putAll(Map.of("scenario", scenario, "jitter", jitter, "loss", loss, "series", which.column()));
            variation.drift().ifPresent(drift -> wanted.put(ExperimentPlan.Variation.DRIFT_COLUMN,
                    Integer.toString(drift)));
            ResultTable samples = series.rowsWhere(wanted);
            List<String> ticks = samples.column("tick");
            List<String> means = samples.column("mean");
            var points = new ArrayList<LineData.Point>();
            for (int i = 0; i < ticks.size(); i++) {
                points.add(new LineData.Point(Double.parseDouble(ticks.get(i)), Double.parseDouble(means.get(i))));
            }
            lines.add(new LineData.Line(scenario, points));
        }
        String drift = variation.drift().isPresent() ? ", drift " + variation.drift().getAsInt() + "‰" : "";
        return new LineData(plan.name() + ": " + which.column(), caption(cluster) + "jitter " + jitter + ", loss " + loss
                + "‰" + drift + "; mean over " + plan.seeds().size() + " seeds, every " + ExperimentRunner.SERIES_STEP
                + " ticks", "tick", lines);
    }

    /**
     * One bar per group, for the groups of one cluster in a plan with {@code cluster} lines:
     * the metric's mean, with a whisker from its minimum to its maximum. A plan that names a
     * drift adds it to each label (ADR-0029).
     */
    static ChartData chart(ExperimentPlan plan, ResultTable allGroups, Metric metric, Optional<ClusterShape> cluster) {
        ResultTable summary = allGroups.rowsWhere(cells(cluster));
        String column = metric.column();
        List<String> means = summary.column(column + "_mean");
        List<String> lows = summary.column(column + "_min");
        List<String> highs = summary.column(column + "_max");
        List<String> scenarios = summary.column("scenario");
        List<String> jitters = summary.column("jitter");
        List<String> losses = summary.column("loss");
        List<String> drifts = plan.namesDrift() ? summary.column(ExperimentPlan.Variation.DRIFT_COLUMN) : null;
        var bars = new ArrayList<ChartData.Bar>();
        for (int i = 0; i < means.size(); i++) {
            String label = wrap(scenarios.get(i)) + "\njitter " + jitters.get(i) + "\nloss " + losses.get(i) + "‰"
                    + (drifts == null ? "" : "\ndrift " + drifts.get(i) + "‰");
            if (means.get(i).isEmpty()) {
                bars.add(new ChartData.Bar(label + "\n(no data)", 0, 0, 0));
            } else {
                bars.add(new ChartData.Bar(label, Double.parseDouble(means.get(i)), Double.parseDouble(lows.get(i)),
                        Double.parseDouble(highs.get(i))));
            }
        }
        return new ChartData(plan.name() + ": " + column, caption(cluster) + "mean per group over "
                + plan.seeds().size() + " seeds; whisker from minimum to maximum", bars);
    }

    /**
     * A scenario name as label lines of at most {@link #LABEL_LINE} characters, broken after
     * {@code -}, {@code :}, or {@code /}, so that names differing only at the end (such as a
     * {@code -prevote} twin) stay distinguishable instead of being cut off. A part longer than a
     * line keeps its own line, and the chart shortens it.
     */
    static String wrap(String name) {
        var lines = new ArrayList<String>();
        var line = new StringBuilder();
        int start = 0;
        for (int i = 0; i < name.length(); i++) {
            char c = name.charAt(i);
            if (c == '-' || c == ':' || c == '/' || i == name.length() - 1) {
                String part = name.substring(start, i + 1);
                if (!line.isEmpty() && line.length() + part.length() > LABEL_LINE) {
                    lines.add(line.toString());
                    line.setLength(0);
                }
                line.append(part);
                start = i + 1;
            }
        }
        lines.add(line.toString());
        return String.join("\n", lines);
    }
}
