package chronos.app;

import chronos.ui.LabController;
import chronos.ui.LabPanel;
import chronos.ui.LabWindow;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import chronos.visualization.TimeAxis;
import java.awt.image.BufferedImage;
import java.io.IOException;
import java.io.UncheckedIOException;
import java.lang.reflect.InvocationTargetException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Optional;
import javax.imageio.ImageIO;
import javax.swing.SwingUtilities;

/**
 * The laboratory's command-line side (ADR-0010): open the window, replay a script as a
 * trace, or render a script's end state to a PNG. File and image I/O stay here, out of
 * the UI and the deterministic packages.
 */
final class LabCommands {
    static final String SCENARIO = "lab-script";
    static final int RENDER_WIDTH = 1280;
    static final int RENDER_HEIGHT = 800;

    private LabCommands() {}

    /** Reads and parses a script file; any problem is reported as invalid input. */
    static LabScript read(String file) {
        try {
            return LabScript.parse(Files.readString(Path.of(file), StandardCharsets.UTF_8));
        } catch (IOException unreadable) {
            throw new IllegalArgumentException("Cannot read script " + file + ": " + unreadable.getMessage(), unreadable);
        }
    }

    /** The replayed run: header, trace, footer, per-node lines, and a summary with the monitor result. */
    static List<String> render(LabScript script) {
        LabSession session = LabSession.replay(script);
        var lines = RaftReport.body(RaftReport.name(SCENARIO, script.setup().config()), session.cluster(), session.events());
        lines.add("# lab actions=" + script.actions().size() + " leaders=" + RaftReport.leaders(session.cluster())
                + " converged=" + (session.cluster().converged() ? "yes" : "no")
                + " " + RaftReport.invariants(session.cluster()));
        return List.copyOf(lines);
    }

    /** The time axis of the replayed run as text (ADR-0037). */
    static String axis(LabScript script) {
        return TimeAxis.of(LabSession.replay(script)).format();
    }

    /**
     * Replays the script and writes a picture of the laboratory at its end tick, leader
     * selected. Returns a one-line summary for the console.
     */
    static String renderPng(LabScript script, Path png) {
        LabSession session = LabSession.replay(script);
        var image = new BufferedImage[1];
        onEventDispatchThread(() ->
                image[0] = new LabPanel(controllerFor(session)).snapshot(RENDER_WIDTH, RENDER_HEIGHT));
        try {
            if (!ImageIO.write(image[0], "png", png.toFile())) {
                throw new IllegalStateException("No PNG writer is available");
            }
        } catch (IOException failed) {
            throw new UncheckedIOException("Cannot write " + png, failed);
        }
        return "# wrote " + png + " (" + RENDER_WIDTH + "x" + RENDER_HEIGHT + ") at t="
                + session.now().ticks() + " after " + script.actions().size() + " actions";
    }

    /** A controller over the session with the current leader selected, so pictures show a log. */
    static LabController controllerFor(LabSession session) {
        var controller = new LabController(session);
        session.leader().ifPresent(leader -> controller.select(leader, false));
        return controller;
    }

    /**
     * What {@code lab} opens (ADR-0039): a new run of {@code setup}, or a recorded {@code run} read from a run file, and
     * where Save run writes, if anywhere. Exactly one of the setup and the run is present.
     */
    record Start(Optional<LabSetup> setup, Optional<LabScript> run, Optional<Path> out) {
        Start {
            if (setup.isPresent() == run.isPresent()) {
                throw new IllegalArgumentException("The laboratory opens a new run or a recorded one");
            }
        }
    }

    /**
     * The controller the window opens on: a new session of the setup, or tick 0 of the recorded run with the rest ahead
     * (ADR-0039), saving runs to {@code out} if it is given.
     */
    static LabController controller(Start start) {
        LabController controller = start.run().map(LabController::following)
                .orElseGet(() -> new LabController(new LabSession(start.setup().orElseThrow())));
        start.out().ifPresent(file -> controller.saveWith(ChronosApplication.runSaver(file)));
        return controller;
    }

    /** Opens the window on the Event Dispatch Thread; the program ends when it is closed. */
    static void open(Start start) {
        SwingUtilities.invokeLater(() -> LabWindow.open(controller(start)));
    }

    private static void onEventDispatchThread(Runnable work) {
        try {
            SwingUtilities.invokeAndWait(work);
        } catch (InvocationTargetException failed) {
            if (failed.getCause() instanceof RuntimeException runtime) {
                throw runtime;
            }
            throw new IllegalStateException(failed.getCause());
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
            throw new IllegalStateException("Interrupted while rendering", interrupted);
        }
    }
}
