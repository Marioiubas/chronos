package chronos.network;

import chronos.core.NodeId;
import java.util.ArrayList;
import java.util.List;
import java.util.OptionalLong;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class TopologyTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N5 = new NodeId(5);

    public static List<TestCase> cases() {
        var suite = new TopologyTest();
        return List.of(
                new TestCase("TopologyTest.exposesSortedNodesNeighborsAndLatencies", suite::exposesSortedNodesNeighborsAndLatencies),
                new TestCase("TopologyTest.fullMeshLinksEveryOrderedPair", suite::fullMeshLinksEveryOrderedPair),
                new TestCase("TopologyTest.rejectsInvalidMembershipAndLinks", suite::rejectsInvalidMembershipAndLinks),
                new TestCase("TopologyTest.copiesInputsAndExposesUnmodifiableLists", suite::copiesInputsAndExposesUnmodifiableLists)
        );
    }

    private void exposesSortedNodesNeighborsAndLatencies() {
        var topology = Topology.of(List.of(N3, N1, N2),
                List.of(new Link(N1, N3, 5), new Link(N1, N2, 2), new Link(N3, N1, 1)));
        assertEquals(List.of(N1, N2, N3), topology.nodes());
        assertEquals(List.of(N2, N3), topology.neighbors(N1));
        assertEquals(List.of(), topology.neighbors(N2));
        assertEquals(OptionalLong.of(5), topology.latency(N1, N3));
        assertEquals(OptionalLong.empty(), topology.latency(N2, N1));
        assertEquals(List.of(new Link(N1, N2, 2), new Link(N1, N3, 5), new Link(N3, N1, 1)), topology.links());
        assertTrue(topology.contains(N2));
        assertFalse(topology.contains(N4));
    }

    private void fullMeshLinksEveryOrderedPair() {
        var mesh = Topology.fullMesh(5, 2);
        assertEquals(List.of(N1, N2, N3, N4, N5), mesh.nodes());
        assertEquals(20, mesh.links().size());
        assertEquals(List.of(N1, N2, N4, N5), mesh.neighbors(N3));
        assertEquals(OptionalLong.of(2), mesh.latency(N5, N1));
        assertEquals(List.of(), Topology.fullMesh(1, 2).links());
    }

    private void rejectsInvalidMembershipAndLinks() {
        assertThrows(IllegalArgumentException.class, () -> Topology.of(List.of(), List.of()));
        assertThrows(IllegalArgumentException.class, () -> Topology.of(List.of(N1, N1), List.of()));
        assertThrows(IllegalArgumentException.class,
                () -> Topology.of(List.of(N1, N2), List.of(new Link(N1, N3, 1))));
        assertThrows(IllegalArgumentException.class,
                () -> Topology.of(List.of(N1, N2), List.of(new Link(N1, N2, 1), new Link(N1, N2, 2))));
        assertThrows(IllegalArgumentException.class, () -> Topology.fullMesh(0, 1));
        var topology = Topology.of(List.of(N1, N2), List.of());
        assertThrows(IllegalArgumentException.class, () -> topology.neighbors(N3));
        assertThrows(IllegalArgumentException.class, () -> topology.latency(N1, N3));
        assertThrows(IllegalArgumentException.class, () -> topology.latency(N3, N1));
    }

    private void copiesInputsAndExposesUnmodifiableLists() {
        var nodes = new ArrayList<>(List.of(N1, N2));
        var links = new ArrayList<>(List.of(new Link(N1, N2, 1)));
        var topology = Topology.of(nodes, links);
        nodes.add(N3);
        links.clear();
        assertEquals(List.of(N1, N2), topology.nodes());
        assertEquals(OptionalLong.of(1), topology.latency(N1, N2));
        assertThrows(UnsupportedOperationException.class, () -> topology.nodes().add(N3));
        assertThrows(UnsupportedOperationException.class, () -> topology.links().clear());
        assertThrows(UnsupportedOperationException.class, () -> topology.neighbors(N1).add(N3));
    }
}
