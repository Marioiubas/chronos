package chronos.visualization;

import chronos.consensus.DiskRestored;
import chronos.consensus.Halted;
import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.testing.TestSupport.TestCase;
import java.util.List;
import java.util.Optional;
import static chronos.testing.TestSupport.*;

/** ADR-0038: a disk in the laboratory's script header, and the marks a restore and a halt leave on the time axis. */
public final class DiskLabTest {
    public static List<TestCase> cases() {
        var suite = new DiskLabTest();
        return List.of(
                new TestCase("DiskLabTest.aScriptHeaderNamesTheDiskAfterTheAnchor", suite::aScriptHeaderNamesTheDiskAfterTheAnchor),
                new TestCase("DiskLabTest.aRestoreAndAHaltMarkTheAxis", suite::aRestoreAndAHaltMarkTheAxis)
        );
    }

    private void aScriptHeaderNamesTheDiskAfterTheAnchor() {
        String text = "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 anchor=on disk=3"
                + " persist=later torn=on clients=1\nt=40 crash n1\nt=60 end\n";
        var script = LabScript.parse(text);
        RaftConfig config = script.setup().config();
        assertEquals(3, config.diskDelay());
        assertTrue(config.persistLater() && config.tornWrites() && config.snapshotAnchor());
        assertEquals(text, script.format());
        // Persisting first and no tears are the defaults, written as nothing; a script without a disk is as before.
        var first = LabScript.parse("# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0"
                + " disk=3 persist=first torn=off\nt=60 end\n");
        assertEquals("# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 disk=3\nt=60 end\n",
                first.format());
        // persist= and torn= without a disk are refused, even with the defaults' values (plan audit m1).
        for (String options : List.of("persist=later", "persist=first", "torn=on", "torn=off", "disk=0 persist=first",
                "disk=3 persist=never")) {
            assertThrows(IllegalArgumentException.class, () -> LabScript.parse(
                    "# chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0 " + options
                            + "\nt=60 end\n"));
        }
    }

    private void aRestoreAndAHaltMarkTheAxis() {
        NodeId n2 = new NodeId(2);
        assertEquals(Optional.of(new TimeAxis.Mark(83, n2, TimeAxis.Kind.DISK, "2 of 3 unsynced writes lost")),
                TimeAxis.markOf(83, n2, new DiskRestored(1, 2, 1, null, 3)));
        assertEquals(Optional.of(new TimeAxis.Mark(90, n2, TimeAxis.Kind.DISK, "halted: Two leaders in term 1: n2 and n3")),
                TimeAxis.markOf(90, n2, new Halted("Two leaders in term 1: n2 and n3")));
    }
}
