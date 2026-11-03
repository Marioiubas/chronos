package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.List;
import java.util.OptionalLong;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** ADR-0035: a full mesh whose nodes sit in regions, near within one and far between two. */
public final class MeshTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);

    private record Note(String text) implements MessageBody {}

    /** n1 sends {@code count} notes at tick 0, the even ones to n2 and the odd ones to n3. */
    private static final class Sender implements NodeBehavior {
        private final int count;

        private Sender(int count) {
            this.count = count;
        }

        @Override
        public void onStart(NodeContext context) {
            if (context.self().equals(N1)) {
                for (int i = 0; i < count; i++) {
                    context.send(i % 2 == 0 ? N2 : N3, new Note("m" + i));
                }
            }
        }

        @Override
        public void onMessage(NodeContext context, Message message) {}
    }

    public static List<TestCase> cases() {
        var suite = new MeshTest();
        return List.of(
                new TestCase("MeshTest.withoutRegionsEveryLinkTakesTheLatency", suite::withoutRegionsEveryLinkTakesTheLatency),
                new TestCase("MeshTest.regionsGiveEachLinkItsLatency", suite::regionsGiveEachLinkItsLatency),
                new TestCase("MeshTest.laterNodesSitWithTheFirstInTurn", suite::laterNodesSitWithTheFirstInTurn),
                new TestCase("MeshTest.meshesAreValidated", suite::meshesAreValidated),
                new TestCase("MeshTest.jitterAndLossAddToEachLinksOwnLatency", suite::jitterAndLossAddToEachLinksOwnLatency)
        );
    }

    private void withoutRegionsEveryLinkTakesTheLatency() {
        // A uniform mesh is exactly the full mesh ADR-0006 builds, so every earlier run keeps its links.
        assertEquals(Topology.fullMesh(4, 3).links(), Mesh.uniform(3).topology(4, 4).links());
        assertEquals(Topology.fullMesh(4, 3).nodes(), Mesh.uniform(3).topology(4, 1).nodes());
        assertFalse(Mesh.uniform(3).isPlaced());
        assertEquals(new Mesh(3, "", 3), Mesh.uniform(3));
        assertEquals(3L, Mesh.uniform(3).latency(1, 2, 1));
    }

    private void regionsGiveEachLinkItsLatency() {
        // Servers n1..n5 in a, b, b, a, a; the four nodes after them sit with n1, n2, n3, n4: a, b, b, a.
        // Region a holds n1, n4, n5, n6, n9 and region b n2, n3, n7, n8.
        var mesh = Mesh.placed(2, "abbaa", 8);
        Topology topology = mesh.topology(9, 5);
        assertEquals(72, topology.links().size());
        assertEquals(OptionalLong.of(8), topology.latency(N1, N2));
        assertEquals(OptionalLong.of(8), topology.latency(N2, N1));
        assertEquals(OptionalLong.of(2), topology.latency(N2, N3));
        assertEquals(OptionalLong.of(2), topology.latency(N1, new NodeId(4)));
        assertEquals(OptionalLong.of(8), topology.latency(N3, new NodeId(5)));
        assertEquals(OptionalLong.of(2), topology.latency(new NodeId(6), N1));
        assertEquals(OptionalLong.of(8), topology.latency(new NodeId(6), N2));
        assertEquals(OptionalLong.of(2), topology.latency(new NodeId(7), N2));
        assertEquals(OptionalLong.of(2), topology.latency(new NodeId(7), N3));
        assertEquals(OptionalLong.of(8), topology.latency(new NodeId(7), N1));
        assertEquals(OptionalLong.of(2), topology.latency(new NodeId(9), new NodeId(4)));
        assertEquals(OptionalLong.of(8), topology.latency(new NodeId(9), N2));
        assertEquals(OptionalLong.of(2), topology.latency(new NodeId(7), new NodeId(8)));
        assertEquals(OptionalLong.of(8), topology.latency(new NodeId(6), new NodeId(7)));
        // Far ordered pairs: 2 x 5 x 4 = 40 of the 72; every link has the latency of its reverse.
        assertEquals(40L, topology.links().stream().filter(link -> link.latencyTicks() == 8).count());
        for (Link link : topology.links()) {
            assertEquals(OptionalLong.of(link.latencyTicks()), topology.latency(link.to(), link.from()));
        }
        assertEquals(List.of('a', 'b', 'b', 'a', 'a', 'a', 'b', 'b', 'a'),
                java.util.stream.IntStream.rangeClosed(1, 9).mapToObj(number -> mesh.regionOf(number, 5)).toList());
        assertTrue(mesh.isPlaced());
        // A far latency equal to the near one is the uniform mesh, link for link.
        assertEquals(Topology.fullMesh(9, 2).links(), Mesh.placed(2, "abbaa", 2).topology(9, 5).links());
    }

    private void laterNodesSitWithTheFirstInTurn() {
        // Two named nodes, a and b; with a cycle of 2 the later ones alternate a, b, a, b; with a cycle of 1 they all
        // sit with n1.
        var mesh = Mesh.placed(1, "ab", 5);
        assertEquals(List.of('a', 'b', 'a', 'b', 'a', 'b'),
                java.util.stream.IntStream.rangeClosed(1, 6).mapToObj(number -> mesh.regionOf(number, 2)).toList());
        assertEquals(List.of('a', 'b', 'a', 'a', 'a'),
                java.util.stream.IntStream.rangeClosed(1, 5).mapToObj(number -> mesh.regionOf(number, 1)).toList());
        assertEquals(5L, mesh.latency(3, 4, 2));
        assertEquals(1L, mesh.latency(3, 4, 1));
        assertThrows(IllegalArgumentException.class, () -> mesh.regionOf(0, 2));
        assertThrows(IllegalArgumentException.class, () -> mesh.regionOf(3, 3));
        assertThrows(IllegalArgumentException.class, () -> mesh.regionOf(3, 0));
    }

    private void meshesAreValidated() {
        assertThrows(IllegalArgumentException.class, () -> Mesh.uniform(0));
        assertThrows(IllegalArgumentException.class, () -> Mesh.placed(2, "aB", 8));
        assertThrows(IllegalArgumentException.class, () -> Mesh.placed(2, "a1", 8));
        assertThrows(IllegalArgumentException.class, () -> Mesh.placed(2, "ab", 1));
        assertThrows(IllegalArgumentException.class, () -> Mesh.placed(2, "", 8));
        assertThrows(IllegalArgumentException.class, () -> new Mesh(2, "", 3));
        assertThrows(NullPointerException.class, () -> new Mesh(2, null, 2));
        assertThrows(IllegalArgumentException.class, () -> Mesh.placed(2, "abbaa", 8).topology(3, 3));
        // A placed mesh is checked even when its far latency equals the near one: too few nodes, or a cycle longer
        // than its letters, is refused although every link would take the same latency.
        assertThrows(IllegalArgumentException.class, () -> Mesh.placed(2, "abbaa", 2).topology(3, 3));
        assertThrows(IllegalArgumentException.class, () -> Mesh.placed(2, "abbaa", 2).topology(9, 6));
        assertThrows(IllegalStateException.class, () -> Mesh.uniform(2).regionOf(1, 1));
        assertThrows(IllegalArgumentException.class, () -> Mesh.placed(2, "ab", 8).latency(1, 1, 2));
    }

    private void jitterAndLossAddToEachLinksOwnLatency() {
        // n1 sends 40 notes at t=0, alternately to n2 and n3, under seed 7, jitter 3, and loss 200 per thousand. On the
        // placed mesh n1-n2 is near (2) and n1-n3 far (6); on the uniform one both take 2. Each link draws from its own
        // stream, loss first and then jitter (ADR-0007), whatever its latency, so the same notes are lost and each
        // delivered note arrives exactly its link's extra latency later: 0 ticks for n2, 4 for n3.
        var conditions = new NetworkConditions(7, 3, 200);
        var uniform = new SimulatedNetwork(Mesh.uniform(2).topology(3, 3), id -> new Sender(40), conditions);
        var placed = new SimulatedNetwork(Mesh.placed(2, "aab", 6).topology(3, 3), id -> new Sender(40), conditions);
        for (SimulatedNetwork network : List.of(uniform, placed)) {
            network.start();
            network.runUntilIdle(1000);
        }
        var plain = arrivals(uniform);
        var far = arrivals(placed);
        assertEquals(plain.keySet(), far.keySet());
        assertTrue(plain.size() > 20 && plain.size() < 40);
        plain.forEach((id, tick) -> {
            long extra = id % 2 == 0 ? 4 : 0; // message ids count from 1: odd ids went to n2, even ones to n3
            assertEquals(tick + extra, (long) far.get(id));
        });
        assertEquals(uniform.draws(), placed.draws());
        assertEquals(40L + plain.size(), placed.draws()); // a loss draw per note, a jitter draw per delivered one
    }

    /** The tick each delivered message arrived, by message id. */
    private static TreeMap<Long, Long> arrivals(SimulatedNetwork network) {
        var arrivals = new TreeMap<Long, Long>();
        for (TraceEvent event : network.trace()) {
            if (event instanceof TraceEvent.Delivered(SimTime time, Message message)) {
                arrivals.put(message.id(), time.ticks());
            }
        }
        return arrivals;
    }
}
