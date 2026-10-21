package chronos.app;

import chronos.core.NodeId;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import java.awt.image.BufferedImage;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.Set;
import javax.imageio.ImageIO;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The laboratory's command-line side: script replay text and PNG rendering. */
public final class LabCommandsTest {
    public static List<TestCase> cases() {
        var suite = new LabCommandsTest();
        return List.of(
                new TestCase("LabCommandsTest.scriptReplayPrintsTheRunAndItsSummary", suite::scriptReplayPrintsTheRunAndItsSummary),
                new TestCase("LabCommandsTest.renderWritesAPictureOfTheEndState", suite::renderWritesAPictureOfTheEndState),
                new TestCase("LabCommandsTest.picturesSelectTheCurrentLeader", suite::picturesSelectTheCurrentLeader)
        );
    }

    private static LabScript fixture() {
        return LabCommands.read("src/test/fixtures/lab-session.script");
    }

    private void scriptReplayPrintsTheRunAndItsSummary() {
        var lines = LabCommands.render(fixture());
        assertEquals(lines, LabCommands.render(fixture()));
        assertTrue(lines.getFirst().startsWith("# chronos-trace/4 scenario=lab-script nodes=5 links=20"));
        assertTrue(lines.contains("t=110 CRASH n5"));
        assertTrue(lines.contains("t=55 INPUT n1 ClientCommand[command=lost=1]"));
        assertEquals("# lab actions=7 leaders=term1:n1,term2:n5,term3:n3 converged=yes invariants=ok", lines.getLast());
        assertTrue(lines.stream().noneMatch(line -> line.startsWith("# node") && line.contains("lost=1")));
        // A script with prevote=on runs PreVote, and its trace says so in the scenario name.
        var preVote = new LabScript(fixture().setup().withPreVote(true), fixture().actions(), fixture().end());
        var preVoteLines = LabCommands.render(preVote);
        assertTrue(preVoteLines.getFirst().startsWith("# chronos-trace/4 scenario=lab-script-prevote nodes=5"));
        assertTrue(preVoteLines.contains("t=23 NOTE n1 RaftState[term=0, role=PRE_CANDIDATE, votedFor=null, leader=null]"));
        assertTrue(preVoteLines.getLast().endsWith("invariants=ok"));
    }

    private void picturesSelectTheCurrentLeader() {
        var session = LabSession.replay(fixture());
        assertEquals(Set.of(new NodeId(3)), LabCommands.controllerFor(session).selection());
        // With no leader yet (t=0), nothing is selected.
        var empty = new LabSession(LabSetup.DEFAULT);
        assertEquals(Set.of(), LabCommands.controllerFor(empty).selection());
    }

    private void renderWritesAPictureOfTheEndState() {
        Path png = Path.of("build", "lab-commands-test.png");
        try {
            Files.createDirectories(png.getParent());
            Files.deleteIfExists(png);
            assertEquals("# wrote " + png + " (1280x800) at t=200 after 7 actions", LabCommands.renderPng(fixture(), png));
            BufferedImage image = ImageIO.read(png.toFile());
            assertEquals(LabCommands.RENDER_WIDTH, image.getWidth());
            assertEquals(LabCommands.RENDER_HEIGHT, image.getHeight());
        } catch (IOException failed) {
            throw new AssertionError(failed);
        }
    }
}
