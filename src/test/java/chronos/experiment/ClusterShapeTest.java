package chronos.experiment;

import chronos.consensus.RaftConfig;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The cluster a plan names (ADR-0015): its checks, its text, and the timing it gives a configuration. */
public final class ClusterShapeTest {
    public static List<TestCase> cases() {
        var suite = new ClusterShapeTest();
        return List.of(
                new TestCase("ClusterShapeTest.validatesNodesAndTiming", suite::validatesNodesAndTiming),
                new TestCase("ClusterShapeTest.replacesOnlyTheTimingOfAConfiguration", suite::replacesOnlyTheTimingOfAConfiguration),
                new TestCase("ClusterShapeTest.formatsParsesAndNamesItself", suite::formatsParsesAndNamesItself)
        );
    }

    private void validatesNodesAndTiming() {
        assertEquals(1, new ClusterShape(1, 2, 2, 1).nodes());
        assertThrows(IllegalArgumentException.class, () -> new ClusterShape(0, 20, 40, 8));
        assertThrows(IllegalArgumentException.class, () -> new ClusterShape(-3, 20, 40, 8));
        // The timing rules are RaftConfig's: 1 <= heartbeat < minimum timeout <= maximum timeout.
        assertThrows(IllegalArgumentException.class, () -> new ClusterShape(5, 20, 40, 20));
        assertThrows(IllegalArgumentException.class, () -> new ClusterShape(5, 20, 40, 0));
        assertThrows(IllegalArgumentException.class, () -> new ClusterShape(5, 40, 20, 8));
        assertEquals(19L, new ClusterShape(5, 20, 20, 19).heartbeat());
    }

    private void replacesOnlyTheTimingOfAConfiguration() {
        var shape = new ClusterShape(7, 30, 60, 12);
        var timing = new RaftConfig(30, 60, 12);
        var base = new RaftConfig(20, 40, 8);
        assertEquals(timing, shape.applyTo(base));
        assertEquals(timing.withPreVote(true), shape.applyTo(base.withPreVote(true)));
        assertEquals(timing.withCheckQuorum(true), shape.applyTo(base.withCheckQuorum(true)));
        assertEquals(timing.withPreVote(true).withCheckQuorum(true),
                shape.applyTo(base.withPreVote(true).withCheckQuorum(true)));
        assertEquals(new ClusterShape(5, 20, 40, 8), ClusterShape.of(5, base.withCheckQuorum(true)));
        assertEquals(shape, ClusterShape.of(7, shape.applyTo(base)));
    }

    private void formatsParsesAndNamesItself() {
        var shape = new ClusterShape(7, 30, 60, 12);
        assertEquals("nodes=7 timeout=30-60 heartbeat=12", shape.format());
        assertEquals(shape, ClusterShape.parse(shape.format()));
        assertEquals("n7-t30-60-h12", shape.tag());
        assertEquals(List.of("7", "30", "60", "12"), shape.cells());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat"), ClusterShape.COLUMNS);
        for (String bad : List.of("", "nodes=7", "nodes=7 timeout=30-60", "nodes=7 timeout=30-60 heartbeat=12 ",
                " nodes=7 timeout=30-60 heartbeat=12", "timeout=30-60 nodes=7 heartbeat=12",
                "nodes=7 timeout=30-60 beat=12", "nodes=7 timeout=30 heartbeat=12", "nodes=7 timeout=30-40-60 heartbeat=12",
                "nodes=7 timeout=-30-60 heartbeat=12", "nodes=seven timeout=30-60 heartbeat=12",
                "nodes=7 timeout=30-60 heartbeat=", "nodes=7  timeout=30-60 heartbeat=12")) {
            assertThrows(IllegalArgumentException.class, () -> ClusterShape.parse(bad));
        }
    }
}
