package chronos.experiment;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Mesh;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import java.util.List;
import java.util.Optional;
import java.util.OptionalInt;
import java.util.OptionalLong;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** ADR-0035: regions in cluster lines, and the metrics that read a placement. */
public final class RegionsTest {
    private record Note(String text) implements MessageBody {}

    public static List<TestCase> cases() {
        var suite = new RegionsTest();
        return List.of(
                new TestCase("RegionsTest.clusterLinesPlaceTheirServersInRegions", suite::clusterLinesPlaceTheirServersInRegions),
                new TestCase("RegionsTest.regionsAreValidatedAndAllOrNone", suite::regionsAreValidatedAndAllOrNone),
                new TestCase("RegionsTest.farMessagesCrossALinkSlowerThanTheFastest", suite::farMessagesCrossALinkSlowerThanTheFastest)
        );
    }

    private void clusterLinesPlaceTheirServersInRegions() {
        var shape = ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 regions=abbaa far=8");
        assertEquals(new ClusterShape(5, 20, 40, 8, OptionalLong.of(2), OptionalInt.empty(), OptionalLong.empty(),
                OptionalInt.empty(), OptionalInt.empty(), OptionalInt.empty(), Optional.of("abbaa"), OptionalLong.of(8)),
                shape);
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "latency", "regions", "far"),
                shape.columns());
        assertEquals(List.of("5", "20", "40", "8", "2", "abbaa", "8"), shape.cells());
        assertEquals("nodes=5 timeout=20-40 heartbeat=8 latency=2 regions=abbaa far=8", shape.format());
        assertEquals("n5-t20-40-h8-lat2-regions-abbaa-far8", shape.tag());
        assertEquals(Mesh.placed(2, "abbaa", 8), shape.meshOr(9));
        // Without regions the mesh is uniform: the line's latency, else the scenario's own.
        assertEquals(Mesh.uniform(2), ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2").meshOr(9));
        assertEquals(Mesh.uniform(9), ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8").meshOr(9));
        // Regions come right after the latency, before the bandwidth, the threshold, the chunk, the timeout, and the
        // bound (ADR-0034's fields included), and round-trip.
        String full = "nodes=5 timeout=20-40 heartbeat=8 latency=1 regions=abbaa far=6 snapshot=4 expiry=60 maxsessions=3";
        assertEquals(full, ClusterShape.parse(full).format());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "latency", "regions", "far", "snapshot",
                "expiry", "max_sessions"), ClusterShape.parse(full).columns());
        assertEquals("n5-t20-40-h8-lat1-regions-abbaa-far6-snap4-exp60-max3", ClusterShape.parse(full).tag());
        String sized = "nodes=5 timeout=20-40 heartbeat=8 latency=1 regions=abbaa far=6 bandwidth=2 snapshot=4 chunk=2"
                + " expiry=60 maxsessions=3";
        var parsed = ClusterShape.parse(sized);
        assertEquals(sized, parsed.format());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "latency", "regions", "far", "bandwidth",
                "snapshot", "chunk", "expiry", "max_sessions"), parsed.columns());
        assertEquals(List.of("5", "20", "40", "8", "1", "abbaa", "6", "2", "4", "2", "60", "3"), parsed.cells());
        assertEquals("n5-t20-40-h8-lat1-regions-abbaa-far6-bw2-snap4-chunk2-exp60-max3", parsed.tag());
        assertEquals(Mesh.placed(1, "abbaa", 6), parsed.meshOr(9));
        assertEquals(OptionalInt.of(2), parsed.bandwidth());
        assertEquals(OptionalInt.of(2), parsed.chunk());
        // Every wither keeps the regions and the far latency, ADR-0034's two included (parse calls them after the
        // regions, so a wither that dropped them would lose a placed line's regions).
        var changed = shape.withSnapshot(4).withExpiry(60).withMaxSessions(2).withBandwidth(2).withChunk(4)
                .withLatency(1);
        assertEquals(shape.regions(), changed.regions());
        assertEquals(OptionalLong.of(8), changed.far());
        for (ClusterShape each : List.of(shape.withLatency(1), shape.withSnapshot(4), shape.withExpiry(60),
                shape.withMaxSessions(2), shape.withBandwidth(2), shape.withChunk(4))) {
            assertEquals(List.of(Optional.of("abbaa"), OptionalLong.of(8)), List.of(each.regions(), each.far()));
        }
    }

    private void regionsAreValidatedAndAllOrNone() {
        assertThrows(IllegalArgumentException.class,
                () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 regions=abbaa far=8"));
        assertThrows(IllegalArgumentException.class,
                () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 regions=abba far=8"));
        assertThrows(IllegalArgumentException.class,
                () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 regions=abbaa"));
        assertThrows(IllegalArgumentException.class,
                () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 far=8"));
        assertThrows(IllegalArgumentException.class,
                () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 regions=abbaa far=1"));
        assertThrows(IllegalArgumentException.class,
                () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 regions=aBbaa far=8"));
        assertThrows(IllegalArgumentException.class,
                () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 snapshot=4 regions=abbaa far=8"));
        // Regions come before ADR-0034's bandwidth, not after it.
        assertThrows(IllegalArgumentException.class,
                () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 bandwidth=2 regions=abbaa far=8"));
        assertThrows(IllegalArgumentException.class, () -> new ClusterShape(5, 20, 40, 8, OptionalLong.of(2),
                OptionalInt.empty(), OptionalLong.empty(), OptionalInt.empty(), OptionalInt.empty(), OptionalInt.empty(),
                Optional.of("abbaa"), OptionalLong.empty()));
        var placed = ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 regions=abbaa far=8");
        var plain = ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2");
        var error = assertThrows(IllegalArgumentException.class, () -> new ExperimentPlan("p", List.of("raft"),
                List.of(1L), List.of(new ExperimentPlan.Variation(0, 0)), List.of(), List.of(), List.of(placed, plain)));
        assertEquals("Either every cluster line names regions or none does", error.getMessage());
        var plan = ExperimentPlan.parse("""
                # chronos-experiment/1 name=p
                scenario raft
                cluster nodes=5 timeout=20-40 heartbeat=8 latency=2 regions=abbaa far=2
                cluster nodes=5 timeout=20-40 heartbeat=8 latency=2 regions=abbaa far=8
                seeds 1
                conditions jitter=0 loss=0
                metrics places
                """);
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "latency", "regions", "far"),
                plan.clusterColumns());
        assertTrue(plan.measures(Metric.Group.PLACES));
        assertEquals(List.of(Metric.FAR_MESSAGES, Metric.FIRST_LEADER), java.util.Arrays.stream(Metric.values())
                .filter(metric -> metric.group() == Metric.Group.PLACES).toList());
        assertEquals("metrics places", plan.format().lines().toList().getLast());
    }

    private void farMessagesCrossALinkSlowerThanTheFastest() {
        // Three nodes in a, b, and (the third sitting with n1) a, 1 tick within a region and 3 between two. Of four
        // messages sent, n1->n2 and n2->n3 cross regions: 2. A delivery is not a send, so it adds nothing. On a mesh
        // whose links all take one latency nothing is far, and with far equal to near neither.
        var n1 = new NodeId(1);
        var n2 = new NodeId(2);
        var n3 = new NodeId(3);
        var crossing = new Message(1, n1, n2, SimTime.ZERO, new Note("a"));
        var trace = List.<TraceEvent>of(new TraceEvent.Sent(SimTime.ZERO, crossing),
                new TraceEvent.Sent(SimTime.ZERO, new Message(2, n1, n3, SimTime.ZERO, new Note("b"))),
                new TraceEvent.Sent(SimTime.ZERO, new Message(3, n2, n3, SimTime.ZERO, new Note("c"))),
                new TraceEvent.Sent(SimTime.ZERO, new Message(4, n3, n1, SimTime.ZERO, new Note("d"))),
                new TraceEvent.Delivered(new SimTime(3), crossing));
        assertEquals(2L, RunMetrics.farMessages(trace, Mesh.placed(1, "ab", 3).topology(3, 2)));
        assertEquals(0L, RunMetrics.farMessages(trace, Topology.fullMesh(3, 3)));
        assertEquals(0L, RunMetrics.farMessages(trace, Mesh.placed(1, "ab", 1).topology(3, 2)));
    }
}
