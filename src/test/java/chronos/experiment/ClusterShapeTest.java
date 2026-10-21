package chronos.experiment;

import chronos.consensus.RaftConfig;
import java.util.List;
import java.util.OptionalLong;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/**
 * The cluster a plan names (ADR-0015): its checks, its text, and the timing it gives a
 * configuration; and its optional latency (ADR-0017).
 */
public final class ClusterShapeTest {
    public static List<TestCase> cases() {
        var suite = new ClusterShapeTest();
        return List.of(
                new TestCase("ClusterShapeTest.validatesNodesAndTiming", suite::validatesNodesAndTiming),
                new TestCase("ClusterShapeTest.replacesOnlyTheTimingOfAConfiguration", suite::replacesOnlyTheTimingOfAConfiguration),
                new TestCase("ClusterShapeTest.formatsParsesAndNamesItself", suite::formatsParsesAndNamesItself),
                new TestCase("ClusterShapeTest.carriesAnOptionalLatency", suite::carriesAnOptionalLatency)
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

    private void carriesAnOptionalLatency() {
        var plain = new ClusterShape(5, 20, 40, 8);
        assertEquals(OptionalLong.empty(), plain.latency());
        assertEquals(2L, plain.latencyOr(2));
        assertEquals(ClusterShape.COLUMNS, plain.columns());

        var slow = plain.withLatency(4);
        assertEquals(new ClusterShape(5, 20, 40, 8, OptionalLong.of(4)), slow);
        assertFalse(slow.equals(plain));
        assertEquals(4L, slow.latencyOr(2));
        assertEquals(plain.applyTo(new RaftConfig(30, 60, 12, true, true)),
                slow.applyTo(new RaftConfig(30, 60, 12, true, true)));
        assertEquals("nodes=5 timeout=20-40 heartbeat=8 latency=4", slow.format());
        assertEquals(slow, ClusterShape.parse(slow.format()));
        // The tag says lat, because l already names the loss in chart files (-j0-l100).
        assertEquals("n5-t20-40-h8-lat4", slow.tag());
        assertEquals(List.of("5", "20", "40", "8", "4"), slow.cells());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "latency"), slow.columns());
        assertEquals(1L, plain.withLatency(1).latencyOr(2));

        assertThrows(IllegalArgumentException.class, () -> plain.withLatency(0));
        assertThrows(IllegalArgumentException.class, () -> plain.withLatency(-2));
        assertEquals("latency", assertThrows(NullPointerException.class, () -> new ClusterShape(5, 20, 40, 8, null))
                .getMessage());
        for (String bad : List.of("nodes=5 timeout=20-40 heartbeat=8 latency=0", "nodes=5 timeout=20-40 heartbeat=8 latency=",
                "nodes=5 timeout=20-40 heartbeat=8 latency=two", "nodes=5 timeout=20-40 heartbeat=8 delay=2",
                "nodes=5 timeout=20-40 latency=2 heartbeat=8", "latency=2 nodes=5 timeout=20-40 heartbeat=8",
                "nodes=5 timeout=20-40 heartbeat=8 latency=2 latency=2", "nodes=5 timeout=20-40 heartbeat=8 latency=2 ")) {
            assertThrows(IllegalArgumentException.class, () -> ClusterShape.parse(bad));
        }
    }
}
