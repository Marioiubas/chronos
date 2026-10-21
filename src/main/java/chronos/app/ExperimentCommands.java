package chronos.app;

import chronos.chart.BarChart;
import chronos.chart.ChartData;
import chronos.experiment.ExperimentPlan;
import chronos.experiment.ExperimentRunner;
import chronos.experiment.Metric;
import chronos.experiment.ResultTable;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import javax.imageio.ImageIO;

/**
 * The experiment commands (ADR-0011): {@code experiment PLAN} prints one CSV row per
 * run; {@code report PLAN DIR} writes the run table and the summary with a provenance
 * line, and one bar chart per {@code chart} line. File and image I/O stay here.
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

    /** Runs the plan and writes its files into {@code directory}; returns one line per file written. */
    static List<String> report(Loaded loaded, Path directory, Provenance provenance) {
        ExperimentPlan plan = loaded.plan();
        ResultTable runs = loaded.runner().run(plan);
        ResultTable summary = ExperimentRunner.summarize(runs);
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
                Path png = directory.resolve(plan.name() + "-" + metric.column() + ".png");
                ChartData data = chart(plan, summary, metric);
                var image = new BarChart(data, chartWidth(data.bars().size()), CHART_HEIGHT).render();
                if (!ImageIO.write(image, "png", png.toFile())) {
                    throw new IllegalStateException("No PNG writer is available");
                }
                written.add("# wrote " + png + " (chart of " + metric.column() + ")");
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

    /** One bar per group: the metric's mean, with a whisker from its minimum to its maximum. */
    static ChartData chart(ExperimentPlan plan, ResultTable summary, Metric metric) {
        String column = metric.column();
        List<String> means = summary.column(column + "_mean");
        List<String> lows = summary.column(column + "_min");
        List<String> highs = summary.column(column + "_max");
        List<String> scenarios = summary.column("scenario");
        List<String> jitters = summary.column("jitter");
        List<String> losses = summary.column("loss");
        var bars = new ArrayList<ChartData.Bar>();
        for (int i = 0; i < means.size(); i++) {
            String label = wrap(scenarios.get(i)) + "\njitter " + jitters.get(i) + "\nloss " + losses.get(i) + "‰";
            if (means.get(i).isEmpty()) {
                bars.add(new ChartData.Bar(label + "\n(no data)", 0, 0, 0));
            } else {
                bars.add(new ChartData.Bar(label, Double.parseDouble(means.get(i)), Double.parseDouble(lows.get(i)),
                        Double.parseDouble(highs.get(i))));
            }
        }
        return new ChartData(plan.name() + ": " + column,
                "mean per group over " + plan.seeds().size() + " seeds; whisker from minimum to maximum", bars);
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
