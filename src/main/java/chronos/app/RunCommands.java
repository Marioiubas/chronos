package chronos.app;

import chronos.experiment.ClusterShape;
import chronos.experiment.ExperimentPlan;
import chronos.experiment.ExperimentRunner;
import chronos.experiment.Metric;
import chronos.experiment.ResultTable;
import chronos.experiment.RunMetrics;
import chronos.experiment.Scenario;
import chronos.experiment.ScenarioRun;
import chronos.network.Control;
import chronos.simulation.SplitMix64;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Optional;
import java.util.OptionalLong;
import java.util.TreeMap;
import java.util.stream.Stream;

/**
 * The run-file commands (ADR-0039): {@code record} writes run files from a lab script or from a plan's runs,
 * {@code replay} replays them from their data and compares, {@code replay-check} does both for every run of a plan in
 * one process and measures EXP-0043, and the laboratory opens and saves them. File I/O stays here.
 */
final class RunCommands {
    /**
     * The measures of {@code replay-check}, after a run's identity columns. The last three are 0 or 1 so that a group's
     * summary counts its runs with a control given ahead and those without, and how many of each replay differently at
     * the controls' ticks (the plan audit's M3): {@code ahead} is {@code given_ahead > 0}, {@code ahead_and_differs}
     * also {@code naive_match = 0}, and {@code none_and_differs} {@code given_ahead = 0} with {@code naive_match = 0}.
     */
    static final List<String> MEASURES = List.of("end_tick", "controls", "given_ahead", "trace_lines", "file_bytes",
            "digest_bytes", "match", "metrics_equal", "naive_match", "lab_match", "corrupted", "refused", "ahead",
            "ahead_and_differs", "none_and_differs");
    /** Each run's file is corrupted this many times, one byte each, and every corruption must be refused. */
    static final int CORRUPTIONS = 8;
    /** The key of the corruption streams; each run's stream is keyed by it and the run's number in the plan. */
    static final long CORRUPTION_KEY = 39;
    /** The suffix of a run file's name. */
    static final String SUFFIX = ".run";

    private RunCommands() {}

    /**
     * What {@code record} writes: the trace with its SHA-256, or the SHA-256 alone. Unless asked, a script's run keeps
     * its trace and a plan's runs, which may be many and long, their SHA-256 alone (ADR-0039, item 7).
     */
    enum Trace {
        FULL, DIGEST
    }

    /** One run of a plan, executed: its scenario name, the run, and, for a lab script, the session that ran it. */
    record Executed(String name, ScenarioRun run, Optional<LabSession> lab) {
        RunFile file(Provenance provenance, boolean withTrace) {
            return lab.map(session -> RunFile.ofLab(name, session, provenance, withTrace))
                    .orElseGet(() -> RunFile.of(name, run.cluster(), provenance, withTrace));
        }
    }

    /** Every scenario of {@code plan}, by name: the demos it names and its scripts, read relative to its directory. */
    static TreeMap<String, Scenario> scenarios(ExperimentPlan plan, Path planDirectory) {
        var demos = new TreeMap<String, Scenario>();
        ScenarioCatalog.demos().forEach(scenario -> demos.put(scenario.name(), scenario));
        var named = new TreeMap<String, Scenario>();
        for (String name : plan.scenarios()) {
            if (name.startsWith(ScenarioCatalog.SCRIPT_PREFIX)) {
                named.put(name, ScenarioCatalog.script(name, script(name, planDirectory)));
            } else if (demos.containsKey(name)) {
                named.put(name, demos.get(name));
            } else {
                throw new IllegalArgumentException("Unknown scenario " + name);
            }
        }
        return named;
    }

    private static LabScript script(String name, Path planDirectory) {
        return LabCommands.read(planDirectory.resolve(name.substring(ScenarioCatalog.SCRIPT_PREFIX.length())).toString());
    }

    /**
     * Executes one run of a plan as {@code experiment} does: a demo through the catalog, a lab script through a
     * laboratory session, so that its file carries the lab header.
     */
    static Executed execute(ExperimentPlan.RunSpec spec, Scenario scenario, Path planDirectory) {
        ClusterShape shape = spec.cluster().orElse(scenario.shape());
        if (spec.scenario().startsWith(ScenarioCatalog.SCRIPT_PREFIX)) {
            LabSession session = LabSession.replay(ScenarioCatalog.onRun(spec.scenario(),
                    script(spec.scenario(), planDirectory), spec.conditions(), shape));
            return new Executed(spec.scenario(), new ScenarioRun(session.cluster(), session.events()),
                    Optional.of(session));
        }
        return new Executed(spec.scenario(), scenario.run(spec.conditions(), shape), Optional.empty());
    }

    // ---- record ----

    /**
     * Writes run files: for a lab script ({@code # chronos-lab/1}), its run to {@code out}, with its trace unless
     * {@code trace} says otherwise; for a plan ({@code # chronos-experiment/1}), every run (or those of {@code scenario}
     * and {@code seed}) into the directory {@code out}, as {@code NAME-NNNNN.run} numbered in plan order, with the
     * trace's SHA-256 alone unless {@code trace} says otherwise. Returns the lines to print.
     */
    static List<String> record(Path input, Path out, Optional<Trace> trace, Optional<String> scenario,
            OptionalLong seed, Provenance provenance) {
        String text = read(input);
        if (text.startsWith("# " + LabScript.SCHEMA)) {
            boolean withTrace = trace.orElse(Trace.FULL) == Trace.FULL;
            if (scenario.isPresent() || seed.isPresent()) {
                throw new IllegalArgumentException("scenario= and seed= choose runs of a plan, not of a lab script");
            }
            LabScript script = LabScript.parse(text);
            LabSession session = LabSession.replay(script);
            RunFile file = RunFile.ofLab(RunFile.labName(script.setup()), session, provenance, withTrace);
            write(out, file.format());
            return List.of("# wrote " + out + " (" + file.controls().size() + " calls, " + file.traceLines()
                    + " trace lines)");
        }
        boolean withTrace = trace.orElse(Trace.DIGEST) == Trace.FULL;
        ExperimentCommands.Loaded loaded = ExperimentCommands.load(input.toString());
        ExperimentPlan plan = loaded.plan();
        Path planDirectory = input.toAbsolutePath().getParent();
        TreeMap<String, Scenario> scenarios = scenarios(plan, planDirectory);
        var written = new ArrayList<String>();
        int number = 0;
        long bytes = 0;
        for (ExperimentPlan.RunSpec spec : plan.runs()) {
            number++;
            if (scenario.filter(name -> !name.equals(spec.scenario())).isPresent()
                    || (seed.isPresent() && seed.getAsLong() != spec.seed())) {
                continue;
            }
            String formatted = execute(spec, scenarios.get(spec.scenario()), planDirectory).file(provenance, withTrace)
                    .format();
            Path file = out.resolve(String.format(Locale.ROOT, "%s-%05d%s", plan.name(), number, SUFFIX));
            write(file, formatted);
            bytes += formatted.getBytes(StandardCharsets.UTF_8).length;
            written.add(file.toString());
        }
        if (written.isEmpty()) {
            throw new IllegalArgumentException("No run of plan " + plan.name() + " matches");
        }
        return List.of("# wrote " + written.size() + " run files of plan " + plan.name() + " into " + out + " ("
                + bytes + " bytes)");
    }

    /**
     * What {@code record} can check before anything runs (the build audit's B28-m3): the input can be read and parsed,
     * a lab script takes no {@code scenario=} or {@code seed=}, and a plan's choice names at least one of its runs.
     */
    static void checkRecord(Path input, Optional<String> scenario, OptionalLong seed) {
        String text = read(input);
        if (text.startsWith("# " + LabScript.SCHEMA)) {
            if (scenario.isPresent() || seed.isPresent()) {
                throw new IllegalArgumentException("scenario= and seed= choose runs of a plan, not of a lab script");
            }
            LabScript.parse(text);
            return;
        }
        ExperimentPlan plan = ExperimentCommands.load(input.toString()).plan();
        boolean chosen = plan.runs().stream().anyMatch(spec -> scenario.map(spec.scenario()::equals).orElse(true)
                && (seed.isEmpty() || seed.getAsLong() == spec.seed()));
        if (!chosen) {
            throw new IllegalArgumentException("No run of plan " + plan.name() + " matches");
        }
    }

    // ---- replay ----

    /** What a replay printed and how it ended: 0 for a match, 1 for a mismatch or a stop. */
    record Outcome(List<String> lines, int status) {}

    /**
     * Replays one run file and prints the run as {@code script} does (its trace, footer, and the final state of every
     * server), then {@code # replay} and the comparison; or, for a directory, replays every {@code .run} file in it in
     * name order, one line each, and a summary. A file that cannot be read is refused before anything runs.
     */
    static Outcome replay(Path path, Provenance current) {
        if (Files.isDirectory(path)) {
            List<Path> files = runFiles(path);
            List<RunFile> parsed = parseAll(path);
            var lines = new ArrayList<String>();
            int matches = 0;
            for (int i = 0; i < files.size(); i++) {
                RunFile file = parsed.get(i);
                RunFile.Replayed replayed = file.replay();
                matches += file.matches(replayed) ? 1 : 0;
                lines.add(files.get(i).getFileName() + " " + file.compare(replayed) + "; " + file.writtenBy(current));
            }
            lines.add("# replay " + matches + " of " + files.size() + " files matched");
            return new Outcome(List.copyOf(lines), matches == files.size() ? 0 : 1);
        }
        RunFile file = parse(path);
        RunFile.Replayed replayed = file.replay();
        var lines = new ArrayList<>(RaftReport.body(file.name(), replayed.cluster(),
                replayed.cluster().network().events()));
        lines.add("# replay " + file.compare(replayed) + "; " + file.writtenBy(current));
        return new Outcome(List.copyOf(lines), file.matches(replayed) ? 0 : 1);
    }

    /** The {@code .run} files in {@code directory}, in name order; refused if there is none. */
    static List<Path> runFiles(Path directory) {
        List<Path> files;
        try (Stream<Path> listed = Files.list(directory)) {
            files = listed.filter(file -> file.getFileName().toString().endsWith(SUFFIX)).sorted().toList();
        } catch (IOException unreadable) {
            throw new IllegalArgumentException("Cannot list " + directory + ": " + unreadable.getMessage(), unreadable);
        }
        if (files.isEmpty()) {
            throw new IllegalArgumentException("No " + SUFFIX + " file in " + directory);
        }
        return files;
    }

    /** Every run file in {@code directory}, read and parsed in name order; the first that cannot be is refused. */
    static List<RunFile> parseAll(Path directory) {
        var parsed = new ArrayList<RunFile>();
        for (Path file : runFiles(directory)) {
            parsed.add(parse(file));
        }
        return List.copyOf(parsed);
    }

    /** Reads and parses a run file; any problem is reported as invalid input: one it cannot read, or with the line refused. */
    static RunFile parse(Path file) {
        String text = read(file);
        try {
            return RunFile.parse(text);
        } catch (IllegalArgumentException refused) {
            throw new IllegalArgumentException("Refused " + file + ": " + refused.getMessage(), refused);
        }
    }

    // ---- replay-check (EXP-0043) ----

    /**
     * What {@code replay-check} finds for a plan: one row of {@link #MEASURES} per run, and the run table the replayed
     * runs give, exactly as {@code experiment} writes the plan's run table (its identity columns and the metrics it
     * reports), so that it can be compared with a committed one row for row.
     */
    record Checked(ResultTable measures, ResultTable replayedRuns) {}

    /**
     * Every run of {@code plan}, in plan order, executed as {@code experiment} does, written as a run file with its
     * trace, read back from the text, and replayed from its data; then replayed with every control given at its own
     * tick (the control), compared with the laboratory's own replay for a lab script, and corrupted {@link #CORRUPTIONS}
     * times. One row per run: the identity cells as the experiment runner writes them, then {@link #MEASURES}.
     */
    static ResultTable check(ExperimentPlan plan, Path planDirectory) {
        return checked(plan, planDirectory).measures();
    }

    /** {@link #check}, with the run table of the replayed runs beside it. */
    static Checked checked(ExperimentPlan plan, Path planDirectory) {
        TreeMap<String, Scenario> scenarios = scenarios(plan, planDirectory);
        var columns = new ArrayList<>(ExperimentRunner.runColumns(plan));
        columns.addAll(MEASURES);
        List<Metric> metrics = ExperimentRunner.metrics(plan);
        var runColumns = new ArrayList<>(ExperimentRunner.runColumns(plan));
        metrics.forEach(metric -> runColumns.add(metric.column()));
        var rows = new ArrayList<List<String>>();
        var runRows = new ArrayList<List<String>>();
        long number = 0;
        Provenance none = new Provenance(Provenance.UNKNOWN, Provenance.UNKNOWN, Provenance.UNKNOWN);
        for (ExperimentPlan.RunSpec spec : plan.runs()) {
            number++;
            Executed executed = execute(spec, scenarios.get(spec.scenario()), planDirectory);
            var identity = new ArrayList<String>();
            identity.add(spec.scenario());
            spec.cluster().ifPresent(cluster -> identity.addAll(cluster.cells()));
            identity.addAll(List.of(Long.toString(spec.seed()), Long.toString(spec.variation().jitter()),
                    Integer.toString(spec.variation().loss())));
            spec.variation().drift().ifPresent(drift -> identity.add(Integer.toString(drift)));
            var replayed = new RunMetrics[1];
            var row = new ArrayList<>(identity);
            row.addAll(measure(executed, none, number, replayed));
            rows.add(row);
            var runRow = new ArrayList<>(identity);
            for (Metric metric : metrics) {
                OptionalLong value = replayed[0].get(metric);
                runRow.add(value.isPresent() ? Long.toString(value.getAsLong()) : "");
            }
            runRows.add(runRow);
        }
        return new Checked(new ResultTable(columns, rows), new ResultTable(runColumns, runRows));
    }

    /** The measures of one executed run, in {@link #MEASURES} order; {@code number} keys its corruption stream. */
    static List<String> measure(Executed executed, Provenance provenance, long number) {
        return measure(executed, provenance, number, new RunMetrics[1]);
    }

    /** Like the other, keeping the replayed run's metrics in {@code replayed[0]}. */
    private static List<String> measure(Executed executed, Provenance provenance, long number, RunMetrics[] replayed) {
        RunFile written = executed.file(provenance, true);
        String text = written.format();
        RunFile file = RunFile.parse(text);
        RunFile.Replayed replay = file.replay();
        boolean match = file.matches(replay);
        RunMetrics before = RunMetrics.of(executed.run());
        RunMetrics after = RunMetrics.of(new ScenarioRun(replay.cluster(), replay.cluster().network().events()));
        replayed[0] = after;
        boolean metricsEqual = true;
        for (Metric metric : Metric.values()) {
            metricsEqual &= before.get(metric).equals(after.get(metric));
        }
        boolean naive = file.matches(file.replayAtTheirTicks());
        String lab = file.lab().isPresent() ? flag(file.labDigest(file.labScript()).equals(file.traceDigest())) : "";
        long ahead = givenAhead(file.controls());
        int refused = 0;
        SplitMix64 corruption = SplitMix64.stream(CORRUPTION_KEY, number);
        byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
        for (int i = 0; i < CORRUPTIONS; i++) {
            byte[] changed = bytes.clone();
            int at = Math.toIntExact(corruption.nextLong(changed.length));
            // Any other printable character or a line break, drawn uniformly: 95 printable ASCII and '\n', less one.
            int choice = Math.toIntExact(corruption.nextLong(95));
            byte replacement = choice == 94 ? (byte) '\n' : (byte) (' ' + choice);
            if (replacement == changed[at]) {
                replacement = (byte) '~' == changed[at] ? (byte) '\n' : (byte) '~';
            }
            changed[at] = replacement;
            try {
                RunFile.parse(new String(changed, StandardCharsets.UTF_8));
            } catch (IllegalArgumentException expected) {
                refused++;
            }
        }
        return List.of(Long.toString(file.end()), Long.toString(file.controls().size()), Long.toString(ahead),
                Integer.toString(file.traceLines()), Integer.toString(bytes.length),
                Integer.toString(file.withoutTrace().format().getBytes(StandardCharsets.UTF_8).length), flag(match),
                flag(metricsEqual), flag(naive), lab, Integer.toString(CORRUPTIONS), Integer.toString(refused),
                flag(ahead > 0), flag(ahead > 0 && !naive), flag(ahead == 0 && !naive));
    }

    /**
     * The controls whose replay at their own tick may differ from the run (ADR-0039, item 11; EXP-0043's control): one
     * given two or more ticks before the tick it takes effect, or one tick before when a control for the tick it was
     * given at still had to run after it: one in its gap of calls, or in a later gap while the clock read that tick
     * (before any run, the nodes' starts at tick 0 play that part). Such a control can queue an event for the next tick
     * behind the one given ahead (a request over a one-tick link, a clock change that re-times a timer), which a replay
     * at its tick would put first. Every other event of a tick is queued by the end of the tick before, ahead of a
     * control given then, as of one given at its tick.
     */
    static long givenAhead(List<Control> controls) {
        long ahead = 0;
        long run = 0;
        boolean ran = false;
        int gap = 0;
        for (int i = 0; i < controls.size(); i++) {
            Control control = controls.get(i);
            if (control instanceof Control.Run(var to)) {
                run = to.ticks();
                ran = true;
                gap = i + 1;
                continue;
            }
            long at = control.at().ticks();
            if (at >= run + 2 || (at == run + 1 && (!ran || controlFor(controls, gap, run)))) {
                ahead++;
            }
        }
        return ahead;
    }

    /**
     * True when a control for tick {@code tick} is given from index {@code from} on while the clock still reads it: in
     * that gap or a later one at the same tick, before a run past it.
     */
    private static boolean controlFor(List<Control> controls, int from, long tick) {
        for (Control call : controls.subList(from, controls.size())) {
            if (call instanceof Control.Run(var to)) {
                if (to.ticks() > tick) {
                    return false;
                }
            } else if (call.at().ticks() == tick) {
                return true;
            }
        }
        return false;
    }

    private static String flag(boolean value) {
        return value ? "1" : "0";
    }

    /**
     * Writes {@code NAME-replay.csv} (the measures), {@code NAME-replay-summary.csv} (their summary per group, as
     * {@code report} summarizes a run table), and {@code NAME-replayed-runs.csv} (the replayed runs' run table), each
     * with a provenance line, into {@code directory}; returns the lines to print.
     */
    static List<String> checkReport(ExperimentPlan plan, Path planDirectory, Path directory, Provenance provenance) {
        Checked checked = checked(plan, planDirectory);
        String header = provenance.line(plan.name(), checked.measures().rows().size()) + "\n";
        Path measures = directory.resolve(plan.name() + "-replay.csv");
        Path summary = directory.resolve(plan.name() + "-replay-summary.csv");
        Path runs = directory.resolve(plan.name() + "-replayed-runs.csv");
        ResultTable summarized = checked.measures().summary(ExperimentRunner.groupColumns(plan), MEASURES);
        write(measures, header + checked.measures().toCsv());
        write(summary, header + summarized.toCsv());
        write(runs, header + checked.replayedRuns().toCsv());
        return List.of("# wrote " + measures + " (" + checked.measures().rows().size() + " runs)",
                "# wrote " + summary + " (" + summarized.rows().size() + " groups)",
                "# wrote " + runs + " (" + checked.replayedRuns().rows().size() + " runs)");
    }

    // ---- the laboratory ----

    /**
     * The lab script of a run file the laboratory can open: written by the laboratory, every control given as the
     * laboratory gives it, and its script's replay giving the recorded trace. Refused otherwise, before the window
     * opens.
     */
    static LabScript openable(Path path) {
        RunFile file = parse(path);
        LabScript script = file.labScript();
        if (!file.labDigest(script).equals(file.traceDigest())) {
            throw new IllegalArgumentException("Refused " + path + ": the laboratory's replay of it gives another trace"
                    + " than the one recorded; replay FILE shows where it differs");
        }
        return script;
    }

    /**
     * Writes the run of a laboratory session to {@code out} with its trace; returns the message the window shows. A
     * failure to write becomes an {@link IllegalStateException} with the reason, which the window shows instead.
     */
    static String save(LabSession run, Path out, Provenance provenance) {
        RunFile file = RunFile.ofLab(RunFile.labName(run.setup()), run, provenance, true);
        try {
            Path parent = out.toAbsolutePath().getParent();
            if (parent != null) {
                Files.createDirectories(parent);
            }
            Files.writeString(out, file.format(), StandardCharsets.UTF_8);
        } catch (IOException failed) {
            throw new IllegalStateException("Cannot write " + out + ": " + failed.getMessage(), failed);
        }
        return "Saved the run to t=" + file.end() + " in " + out;
    }

    // ---- files ----

    private static String read(Path file) {
        try {
            return Files.readString(file, StandardCharsets.UTF_8);
        } catch (IOException unreadable) {
            throw new IllegalArgumentException("Cannot read " + file + ": " + unreadable.getMessage(), unreadable);
        }
    }

    private static void write(Path file, String text) {
        try {
            Path parent = file.toAbsolutePath().getParent();
            if (parent != null) {
                Files.createDirectories(parent);
            }
            Files.writeString(file, text, StandardCharsets.UTF_8);
        } catch (IOException failed) {
            throw new UncheckedIOException("Cannot write " + file, failed);
        }
    }
}
