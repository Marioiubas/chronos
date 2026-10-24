package chronos.experiment;

import chronos.consensus.RaftConfig;
import java.util.List;
import java.util.OptionalInt;
import java.util.OptionalLong;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/**
 * The cluster a plan names (ADR-0015): its checks, its text, and the timing it gives a
 * configuration; its optional latency (ADR-0017); its optional snapshot threshold (ADR-0020); and its
 * optional session timeout (ADR-0023).
 */
public final class ClusterShapeTest {
    public static List<TestCase> cases() {
        var suite = new ClusterShapeTest();
        return List.of(
                new TestCase("ClusterShapeTest.validatesNodesAndTiming", suite::validatesNodesAndTiming),
                new TestCase("ClusterShapeTest.replacesOnlyTheTimingOfAConfiguration", suite::replacesOnlyTheTimingOfAConfiguration),
                new TestCase("ClusterShapeTest.formatsParsesAndNamesItself", suite::formatsParsesAndNamesItself),
                new TestCase("ClusterShapeTest.carriesAnOptionalLatency", suite::carriesAnOptionalLatency),
                new TestCase("ClusterShapeTest.carriesAnOptionalSnapshotThreshold", suite::carriesAnOptionalSnapshotThreshold),
                new TestCase("ClusterShapeTest.carriesAnOptionalSessionTimeout", suite::carriesAnOptionalSessionTimeout)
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
        // ADR-0027: read batching is a configuration flag the shape's timing keeps.
        assertTrue(shape.applyTo(base.withBatchReads(true)).batchReads());
        assertEquals(timing.withBatchReads(true), shape.applyTo(base.withBatchReads(true)));
        assertFalse(shape.applyTo(base).batchReads());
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
        assertEquals(new ClusterShape(5, 20, 40, 8, OptionalLong.of(4), OptionalInt.empty()), slow);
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
        assertEquals("latency", assertThrows(NullPointerException.class, () -> new ClusterShape(5, 20, 40, 8, null, OptionalInt.empty()))
                .getMessage());
        for (String bad : List.of("nodes=5 timeout=20-40 heartbeat=8 latency=0", "nodes=5 timeout=20-40 heartbeat=8 latency=",
                "nodes=5 timeout=20-40 heartbeat=8 latency=two", "nodes=5 timeout=20-40 heartbeat=8 delay=2",
                "nodes=5 timeout=20-40 latency=2 heartbeat=8", "latency=2 nodes=5 timeout=20-40 heartbeat=8",
                "nodes=5 timeout=20-40 heartbeat=8 latency=2 latency=2", "nodes=5 timeout=20-40 heartbeat=8 latency=2 ")) {
            assertThrows(IllegalArgumentException.class, () -> ClusterShape.parse(bad));
        }
    }

    private void carriesAnOptionalSnapshotThreshold() {
        var plain = new ClusterShape(5, 20, 40, 8);
        var base = new RaftConfig(30, 60, 12, true, false);
        assertEquals(OptionalInt.empty(), plain.snapshot());
        // Without a threshold a configuration keeps its own; with one, the shape's replaces it, 0 included.
        assertEquals(3, plain.applyTo(base.withSnapshotThreshold(3)).snapshotThreshold());
        var compacting = plain.withSnapshot(8);
        assertEquals(new ClusterShape(5, 20, 40, 8, OptionalLong.empty(), OptionalInt.of(8)), compacting);
        assertEquals(new RaftConfig(20, 40, 8, true, false, 8), compacting.applyTo(base.withSnapshotThreshold(3)));
        assertEquals(0, plain.withSnapshot(0).applyTo(base.withSnapshotThreshold(3)).snapshotThreshold());
        assertEquals("nodes=5 timeout=20-40 heartbeat=8 snapshot=8", compacting.format());
        assertEquals(compacting, ClusterShape.parse(compacting.format()));
        assertEquals("n5-t20-40-h8-snap8", compacting.tag());
        assertEquals(List.of("5", "20", "40", "8", "8"), compacting.cells());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "snapshot"), compacting.columns());
        // With a latency too, the threshold comes last everywhere.
        var both = plain.withLatency(2).withSnapshot(16);
        assertEquals(both, plain.withSnapshot(16).withLatency(2));
        assertEquals("nodes=5 timeout=20-40 heartbeat=8 latency=2 snapshot=16", both.format());
        assertEquals(both, ClusterShape.parse(both.format()));
        assertEquals("n5-t20-40-h8-lat2-snap16", both.tag());
        assertEquals(List.of("5", "20", "40", "8", "2", "16"), both.cells());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "latency", "snapshot"), both.columns());

        assertThrows(IllegalArgumentException.class, () -> plain.withSnapshot(-1));
        assertEquals("snapshot", assertThrows(NullPointerException.class,
                () -> new ClusterShape(5, 20, 40, 8, OptionalLong.empty(), null)).getMessage());
        for (String bad : List.of("nodes=5 timeout=20-40 heartbeat=8 snapshot=-1", "nodes=5 timeout=20-40 heartbeat=8 snapshot=",
                "nodes=5 timeout=20-40 heartbeat=8 snapshot=x", "nodes=5 timeout=20-40 heartbeat=8 snapshot=8 latency=2",
                "nodes=5 timeout=20-40 heartbeat=8 snapshot=8 snapshot=8", "nodes=5 timeout=20-40 heartbeat=8 snapshot=8 ",
                "nodes=5 timeout=20-40 snapshot=8 heartbeat=8")) {
            assertThrows(IllegalArgumentException.class, () -> ClusterShape.parse(bad));
        }
    }

    private void carriesAnOptionalSessionTimeout() {
        var plain = new ClusterShape(5, 20, 40, 8);
        var base = new RaftConfig(30, 60, 12, true, false, 4, true);
        assertEquals(OptionalLong.empty(), plain.expiry());
        // Without a timeout a configuration keeps its own; with one, the shape's replaces it, 0 included; the
        // threshold and the options stay.
        assertEquals(90L, plain.applyTo(base.withSessionTimeout(90)).sessionTimeout());
        var expiring = plain.withExpiry(60);
        assertEquals(new ClusterShape(5, 20, 40, 8, OptionalLong.empty(), OptionalInt.empty(), OptionalLong.of(60)),
                expiring);
        assertEquals(new RaftConfig(20, 40, 8, true, false, 4, true, 60), expiring.applyTo(base.withSessionTimeout(90)));
        assertEquals(0L, plain.withExpiry(0).applyTo(base.withSessionTimeout(90)).sessionTimeout());
        assertEquals("nodes=5 timeout=20-40 heartbeat=8 expiry=60", expiring.format());
        assertEquals(expiring, ClusterShape.parse(expiring.format()));
        assertEquals("n5-t20-40-h8-exp60", expiring.tag());
        assertEquals(List.of("5", "20", "40", "8", "60"), expiring.cells());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "expiry"), expiring.columns());
        // With a latency and a threshold too, the timeout comes last everywhere; each change keeps the others.
        var all = plain.withExpiry(150).withLatency(2).withSnapshot(16);
        assertEquals(all, plain.withLatency(2).withSnapshot(16).withExpiry(150));
        assertEquals("nodes=5 timeout=20-40 heartbeat=8 latency=2 snapshot=16 expiry=150", all.format());
        assertEquals(all, ClusterShape.parse(all.format()));
        assertEquals(plain.withSnapshot(16).withExpiry(150), ClusterShape.parse(
                "nodes=5 timeout=20-40 heartbeat=8 snapshot=16 expiry=150"));
        assertEquals("n5-t20-40-h8-lat2-snap16-exp150", all.tag());
        assertEquals(List.of("5", "20", "40", "8", "2", "16", "150"), all.cells());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "latency", "snapshot", "expiry"),
                all.columns());

        assertThrows(IllegalArgumentException.class, () -> plain.withExpiry(-1));
        assertEquals("expiry", assertThrows(NullPointerException.class,
                () -> new ClusterShape(5, 20, 40, 8, OptionalLong.empty(), OptionalInt.empty(), null)).getMessage());
        for (String bad : List.of("nodes=5 timeout=20-40 heartbeat=8 expiry=-1", "nodes=5 timeout=20-40 heartbeat=8 expiry=",
                "nodes=5 timeout=20-40 heartbeat=8 expiry=soon", "nodes=5 timeout=20-40 heartbeat=8 expiry=60 snapshot=8",
                "nodes=5 timeout=20-40 heartbeat=8 expiry=60 latency=2", "nodes=5 timeout=20-40 heartbeat=8 expiry=6 expiry=6")) {
            assertThrows(IllegalArgumentException.class, () -> ClusterShape.parse(bad));
        }
    }
}
