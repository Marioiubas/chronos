package chronos.app;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.ClusterShape;
import chronos.experiment.ExperimentPlan;
import chronos.experiment.ExperimentRunner;
import chronos.experiment.ResultTable;
import chronos.experiment.Scenario;
import chronos.ui.LabController;
import chronos.visualization.ClusterView;
import chronos.visualization.LabAction;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.NodeView;
import chronos.visualization.TimeAxis;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * The time axis check (ADR-0037, EXP-0041): {@code axis-check PLAN [DIR]} runs every run of a plan whose scenarios are
 * all lab scripts, one tick at a time, and compares the time axis of the finished run with the view the laboratory
 * showed at the end of every tick, and the run with its replay in one jump. Then, from a set of return ticks, it goes
 * back with the laboratory's own controller as a click on the axis does, steps once along the run the click kept
 * ahead, clicks the run's end, and compares what it finds with what the run showed. One row per run; without
 * {@code DIR} the table is printed without provenance, with it written to {@code NAME-axis.csv} with provenance.
 */
final class AxisCheck {
    /** The measures after a run's identity columns. */
    static final List<String> MEASURES = List.of("end_tick", "actions", "spans", "marks", "status_mismatches",
            "leader_mismatches", "side_mismatches", "shifted_mismatches", "jump_equal", "returns", "return_mismatches");
    /** Besides every action's tick and the tick before it, the check goes back to every this many ticks. */
    static final long RETURN_STEP = 25;

    private AxisCheck() {}

    /** What the view showed at the end of one tick: each server's status and term, the leader, and the cut side. */
    record Shown(List<NodeView.Status> statuses, List<Long> terms, Optional<NodeId> leader, List<NodeId> side) {}

    /**
     * A run executed one tick at a time: the session at its end, what its view showed at the end of every tick, and
     * the whole view at each return tick.
     */
    record Stepped(LabSession session, List<Shown> shown, Map<Long, ClusterView> kept) {}

    /** Fails unless every scenario of the plan is a lab script, before anything runs. */
    static void requireScripts(ExperimentPlan plan) {
        for (String name : plan.scenarios()) {
            if (!name.startsWith(ScenarioCatalog.SCRIPT_PREFIX)) {
                throw new IllegalArgumentException("The axis check runs lab scripts only, not " + name);
            }
        }
    }

    /**
     * The table of a plan's runs, in plan order: the identity cells as the experiment runner writes them (scenario,
     * the cluster's cells, seed, jitter, loss, and the drift when the plan names one), then {@link #MEASURES}.
     */
    static ResultTable table(ExperimentPlan plan, Path planDirectory) {
        requireScripts(plan);
        var scripts = new TreeMap<String, LabScript>();
        for (String name : plan.scenarios()) {
            scripts.put(name, LabCommands.read(planDirectory.resolve(name.substring(
                    ScenarioCatalog.SCRIPT_PREFIX.length())).toString()));
        }
        var columns = new ArrayList<>(ExperimentRunner.runColumns(plan));
        columns.addAll(MEASURES);
        var rows = new ArrayList<List<String>>();
        for (ExperimentPlan.RunSpec spec : plan.runs()) {
            LabScript script = scripts.get(spec.scenario());
            Scenario scenario = ScenarioCatalog.script(spec.scenario(), script);
            ClusterShape shape = spec.cluster().orElse(scenario.shape());
            var row = new ArrayList<String>();
            row.add(spec.scenario());
            spec.cluster().ifPresent(cluster -> row.addAll(cluster.cells()));
            row.addAll(List.of(Long.toString(spec.seed()), Long.toString(spec.variation().jitter()),
                    Integer.toString(spec.variation().loss())));
            spec.variation().drift().ifPresent(drift -> row.add(Integer.toString(drift)));
            for (long value : check(ScenarioCatalog.onRun(spec.scenario(), script, spec.conditions(), shape))) {
                row.add(Long.toString(value));
            }
            rows.add(row);
        }
        return new ResultTable(columns, rows);
    }

    /** Writes {@code NAME-axis.csv} with a provenance line into {@code directory}; returns the line to print. */
    static String report(ExperimentPlan plan, Path planDirectory, Path directory, Provenance provenance) {
        ResultTable table = table(plan, planDirectory);
        Path file = directory.resolve(plan.name() + "-axis.csv");
        try {
            Files.createDirectories(directory);
            Files.writeString(file, provenance.line(plan.name(), table.rows().size()) + "\n" + table.toCsv(),
                    StandardCharsets.UTF_8);
        } catch (IOException failed) {
            throw new UncheckedIOException("Cannot write " + file, failed);
        }
        return "# wrote " + file + " (" + table.rows().size() + " runs)";
    }

    /** The measures of one run of {@code script}, in {@link #MEASURES} order. */
    static long[] check(LabScript script) {
        return measure(script, step(script), LabSession.replay(script));
    }

    /** Executes {@code script} one tick at a time, keeping what the view showed at the end of every tick. */
    static Stepped step(LabScript script) {
        long end = script.end().ticks();
        var session = new LabSession(script.setup());
        TreeSet<Long> returnTicks = returnTicks(script);
        var shown = new ArrayList<Shown>();
        var kept = new TreeMap<Long, ClusterView>();
        for (long tick = 0; tick <= end; tick++) {
            session.follow(script, new SimTime(tick));
            ClusterView view = session.view();
            shown.add(shown(view));
            if (returnTicks.contains(tick)) {
                kept.put(tick, view);
            }
        }
        return new Stepped(session, shown, kept);
    }

    /**
     * The measures of {@code script}'s run executed tick by tick ({@code stepped}), given the run of the same script
     * replayed in one jump ({@code jumped}): the axis against what was shown at every tick, at once and one tick late;
     * whether the two runs are the same run; and the return points that lead elsewhere.
     */
    static long[] measure(LabScript script, Stepped stepped, LabSession jumped) {
        TimeAxis axis = TimeAxis.of(stepped.session());
        long[] same = compare(axis, stepped.shown(), 0);
        long[] late = compare(axis, stepped.shown(), 1);
        long spans = axis.lanes().stream().mapToLong(lane -> lane.spans().size()).sum();
        return new long[] {script.end().ticks(), script.actions().size(), spans, axis.marks().size(), same[0], same[1],
                same[2], late[0], sameRun(jumped, stepped.session()) ? 1 : 0, stepped.kept().size(),
                returnMismatches(stepped.session(), stepped.kept(), stepped.session().script().format(),
                        stepped.session().view(), axis)};
    }

    /**
     * How often the axis read {@code lag} ticks earlier differs from what was shown at the end of each tick from
     * {@code lag} on: server-ticks whose status or term differ, ticks whose leader differs, and ticks whose cut side
     * differs. With a lag of 0 it is the check itself; with a lag of 1, the control that the check resolves one tick.
     */
    static long[] compare(TimeAxis axis, List<Shown> shown, long lag) {
        long statuses = 0;
        long leaders = 0;
        long sides = 0;
        List<NodeId> servers = axis.lanes().stream().filter(TimeAxis.Lane::server).map(TimeAxis.Lane::node).toList();
        for (long tick = lag; tick < shown.size(); tick++) {
            Shown view = shown.get((int) tick);
            long read = tick - lag;
            for (int i = 0; i < servers.size(); i++) {
                NodeId server = servers.get(i);
                if (axis.status(server, read) != view.statuses().get(i) || axis.term(server, read) != view.terms().get(i)) {
                    statuses++;
                }
            }
            if (!axis.leader(read).equals(view.leader())) {
                leaders++;
            }
            if (!axis.side(read).equals(view.side())) {
                sides++;
            }
        }
        return new long[] {statuses, leaders, sides};
    }

    /** Whether two sessions ran the same run: the same trace and the same view now. */
    static boolean sameRun(LabSession first, LabSession second) {
        return first.cluster().network().trace().equals(second.cluster().network().trace())
                && first.view().equals(second.view());
    }

    /**
     * From each kept tick, the clicks a student makes in the window: a {@link LabController} over {@code run}, at the
     * run's end, goes back to the tick ({@link LabController#goTo}), which re-executes the run there and keeps it as the
     * recording ahead; then it steps one tick along the recording and clicks the run's end. Counts the return points
     * where the view gone back to differs from the one kept for that tick, or where the controller, come back, has
     * another script text than {@code script}, another view than {@code last}, or another time axis than {@code axis},
     * or still keeps a recording. {@code run} itself is never moved: the controller re-executes into sessions of its
     * own. The check passes the run's own script, view, and axis; a test passes others, one at a time.
     */
    static long returnMismatches(LabSession run, Map<Long, ClusterView> kept, String script, ClusterView last,
            TimeAxis axis) {
        long end = run.now().ticks();
        long mismatches = 0;
        for (Map.Entry<Long, ClusterView> back : kept.entrySet()) {
            long tick = back.getKey();
            var controller = new LabController(run);
            controller.goTo(tick);
            boolean wentBack = controller.view().equals(back.getValue());
            if (tick < end) {
                if (controller.aheadTo().isEmpty()) {
                    // The click back was refused: the controller still holds the run itself, which must not move.
                    mismatches++;
                    continue;
                }
                controller.step(1);
                controller.goTo(end);
            }
            boolean cameBack = controller.script().equals(script) && controller.view().equals(last)
                    && controller.axis().equals(axis) && controller.aheadTo().isEmpty();
            if (!wentBack || !cameBack) {
                mismatches++;
            }
        }
        return mismatches;
    }

    /** Every {@link #RETURN_STEP}th tick, and every action's tick and the tick before it, within the run. */
    static TreeSet<Long> returnTicks(LabScript script) {
        var ticks = new TreeSet<Long>();
        long end = script.end().ticks();
        for (long tick = 0; tick <= end; tick += RETURN_STEP) {
            ticks.add(tick);
        }
        for (LabAction action : script.actions()) {
            ticks.add(action.at().ticks());
            if (action.at().ticks() > 0) {
                ticks.add(action.at().ticks() - 1);
            }
        }
        return ticks;
    }

    static Shown shown(ClusterView view) {
        var statuses = new ArrayList<NodeView.Status>();
        var terms = new ArrayList<Long>();
        for (NodeView node : view.nodes()) {
            statuses.add(node.status());
            terms.add(node.term());
        }
        return new Shown(statuses, terms, view.leader(), view.partitionSide());
    }
}
