package chronos.ui;

import chronos.core.SimTime;
import chronos.testing.TestSupport.TestCase;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import java.lang.reflect.InvocationTargetException;
import java.util.ArrayList;
import java.util.List;
import java.util.OptionalLong;
import javax.swing.SwingUtilities;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0039: the laboratory opens a recorded run at tick 0 with the rest ahead, and Save run hands the run the window
 * holds (the recording ahead, which the session begins, or the session's own run) to the saver it was given.
 */
public final class RunLabTest {
    private static final LabScript RUN = LabScript.parse("# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8"
            + " seed=0 jitter=0 loss=0\nt=0 crash n3\nt=40 command n1 x=1\nt=60 recover n3\nt=100 end\n");

    public static List<TestCase> cases() {
        var suite = new RunLabTest();
        return List.of(
                new TestCase("RunLabTest.aRecordedRunOpensAtTickZeroWithTheRestAhead",
                        suite::aRecordedRunOpensAtTickZeroWithTheRestAhead),
                new TestCase("RunLabTest.saveRunHandsTheWholeRunToTheSaver", suite::saveRunHandsTheWholeRunToTheSaver),
                new TestCase("RunLabTest.theSaveButtonNeedsASaver", () -> onEdt(suite::theSaveButtonNeedsASaver))
        );
    }

    private void aRecordedRunOpensAtTickZeroWithTheRestAhead() {
        LabController controller = LabController.following(RUN);
        assertEquals(0L, controller.view().now().ticks());
        assertEquals(OptionalLong.of(100), controller.aheadTo());
        assertEquals("Opened a run to t=100: step, play, or click the time axis to follow it", controller.message());
        // The action at tick 0 is applied, as a click back to tick 0 applies it.
        assertEquals("# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0\n"
                + "t=0 crash n3\nt=0 end\n", controller.script());
        // Steps follow the run: at t=50 the command at t=40 has been applied.
        controller.step(50);
        assertTrue(controller.script().contains("t=40 command n1 x=1\nt=50 end\n"));
        assertEquals(OptionalLong.of(100), controller.aheadTo());
        // At its end the run is the one recorded, and nothing is ahead.
        controller.goTo(100);
        assertEquals(RUN.format(), controller.script());
        assertEquals(OptionalLong.empty(), controller.aheadTo());
        assertEquals(LabSession.replay(RUN).view().recentEvents(), controller.view().recentEvents());
        // A run that ends at tick 0 has nothing ahead.
        LabScript instant = LabScript.parse("# chronos-lab/1 nodes=3 latency=2 timeout=20-40 heartbeat=8 seed=0"
                + " jitter=0 loss=0\nt=0 crash n3\nt=0 end\n");
        LabController still = LabController.following(instant);
        assertEquals(OptionalLong.empty(), still.aheadTo());
        assertEquals(instant.format(), still.script());
    }

    private void saveRunHandsTheWholeRunToTheSaver() {
        LabController controller = LabController.following(RUN);
        assertFalse(controller.canSave());
        controller.save();
        assertEquals("Start the laboratory with out=FILE to save its runs", controller.message());
        var saved = new ArrayList<LabScript>();
        controller.saveWith(session -> {
            saved.add(session.script());
            return "Saved the run to t=" + session.now().ticks();
        });
        assertTrue(controller.canSave());
        // With the run ahead, the whole run is saved, not the session's beginning of it.
        controller.step(20);
        controller.save();
        assertEquals(List.of(RUN), saved);
        assertEquals("Saved the run to t=100", controller.message());
        // A control branches off the run: then the session's own run is saved.
        controller.select(new chronos.core.NodeId(1), false);
        controller.crashSelected();
        assertEquals(OptionalLong.empty(), controller.aheadTo());
        controller.save();
        assertEquals(new SimTime(20), saved.getLast().end());
        assertEquals(List.of(RUN.actions().getFirst(), new chronos.visualization.LabAction.Crash(new SimTime(20),
                new chronos.core.NodeId(1))), saved.getLast().actions());
        // A saver that cannot write says why, in the message.
        controller.saveWith(session -> {
            throw new IllegalStateException("Cannot write out.run: disk full");
        });
        controller.save();
        assertEquals("Cannot write out.run: disk full", controller.message());
    }

    private void theSaveButtonNeedsASaver() {
        LabController controller = LabController.following(RUN);
        var panel = new LabPanel(controller);
        assertFalse(panel.saveRun.isEnabled());
        var saved = new ArrayList<Long>();
        controller.saveWith(session -> {
            saved.add(session.now().ticks());
            return "saved";
        });
        assertTrue(panel.saveRun.isEnabled());
        panel.saveRun.doClick();
        assertEquals(List.of(100L), saved);
        assertEquals("saved", panel.messageText());
    }

    private static void onEdt(Runnable body) {
        try {
            SwingUtilities.invokeAndWait(body);
        } catch (InvocationTargetException failed) {
            if (failed.getCause() instanceof RuntimeException runtime) {
                throw runtime;
            }
            if (failed.getCause() instanceof Error error) {
                throw error;
            }
            throw new IllegalStateException(failed.getCause());
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
            throw new IllegalStateException(interrupted);
        }
    }
}
