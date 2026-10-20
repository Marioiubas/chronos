package chronos.app;

import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The command line is validated before any demo runs. */
public final class CommandLineTest {
    public static List<TestCase> cases() {
        var suite = new CommandLineTest();
        return List.of(
                new TestCase("CommandLineTest.validDemosAreSelectedWithoutRunning", suite::validDemosAreSelectedWithoutRunning),
                new TestCase("CommandLineTest.invalidCommandLinesAreRejected", suite::invalidCommandLinesAreRejected)
        );
    }

    private void validDemosAreSelectedWithoutRunning() {
        assertTrue(ChronosApplication.select("flood", List.of("seed=1")) != null);
        assertTrue(ChronosApplication.select("raft", List.of()) != null);
        assertTrue(ChronosApplication.select("replicate", List.of("loss=100")) != null);
        assertTrue(ChronosApplication.select("partition", List.of("majority-leader", "seed=4")) != null);
        assertTrue(ChronosApplication.select("ordering", List.of()) != null);
    }

    private void invalidCommandLinesAreRejected() {
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("gossip", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("partition", List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("partition", List.of("seed=1")));
        assertThrows(IllegalArgumentException.class,
                () -> ChronosApplication.select("partition", List.of("minority-leader", "seed=x")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("replicate", List.of("minority-leader")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.select("ordering", List.of("seed=1")));
    }
}
