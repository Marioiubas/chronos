package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.testing.TestSupport.TestCase;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import static chronos.testing.TestSupport.*;

/** ADR-0034: a link's bandwidth delays a message by the records it carries, with no draws and no queue. */
public final class BandwidthTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);

    /** A body that carries {@code records} records of replicated state. */
    private record Load(String name, long records) implements MessageBody {
        @Override
        public long payload() {
            return records;
        }
    }

    /** n1 sends each load to n2 at t=0, in order. */
    private static final class Sender implements NodeBehavior {
        private final List<Load> loads;

        private Sender(List<Load> loads) {
            this.loads = loads;
        }

        @Override
        public void onStart(NodeContext context) {
            loads.forEach(load -> context.send(N2, load));
        }

        @Override
        public void onMessage(NodeContext context, Message message) {}

        @Override
        public void onTimer(NodeContext context, String timer) {}
    }

    private static final class Silent implements NodeBehavior {
        @Override
        public void onStart(NodeContext context) {}

        @Override
        public void onMessage(NodeContext context, Message message) {}

        @Override
        public void onTimer(NodeContext context, String timer) {}
    }

    public static List<TestCase> cases() {
        var suite = new BandwidthTest();
        return List.of(
                new TestCase("BandwidthTest.aMessageArrivesLaterByEveryFullBandwidthOfRecords",
                        suite::aMessageArrivesLaterByEveryFullBandwidthOfRecords),
                new TestCase("BandwidthTest.withoutABandwidthOnlyLatencyCounts", suite::withoutABandwidthOnlyLatencyCounts),
                new TestCase("BandwidthTest.bandwidthMakesNoDrawsAndKeepsEachLinksDraws",
                        suite::bandwidthMakesNoDrawsAndKeepsEachLinksDraws),
                new TestCase("BandwidthTest.conditionsValidateAndPrintTheBandwidth", suite::conditionsValidateAndPrintTheBandwidth)
        );
    }

    private static SimulatedNetwork run(NetworkConditions conditions, List<Load> loads) {
        var network = new SimulatedNetwork(Topology.fullMesh(2, 2),
                id -> id.equals(N1) ? new Sender(loads) : new Silent(), conditions);
        network.start();
        network.runUntilIdle(1000);
        return network;
    }

    /** Each delivered load's name and tick, in delivery order. */
    private static Map<String, Long> deliveries(SimulatedNetwork network) {
        var ticks = new TreeMap<String, Long>();
        for (TraceEvent event : network.trace()) {
            if (event instanceof TraceEvent.Delivered(SimTime time, Message message) && message.body() instanceof Load load) {
                ticks.put(load.name(), time.ticks());
            }
        }
        return ticks;
    }

    private void aMessageArrivesLaterByEveryFullBandwidthOfRecords() {
        // Latency 2, bandwidth 2: floor(records / 2) ticks more, so 5 records arrive at 2 + 2 = 4, 0 and 1 at 2, 2 at
        // 3, and 16 at 2 + 8 = 10. Links do not queue: the 5-record message does not hold back the ones sent after it;
        // b0 and c1 arrive in the same tick, in send order. No draws: the conditions have no jitter or loss.
        var network = run(new NetworkConditions(0, 0, 0, 0, 2), List.of(new Load("a5", 5), new Load("b0", 0),
                new Load("c1", 1), new Load("d2", 2), new Load("e16", 16)));
        assertEquals(Map.of("a5", 4L, "b0", 2L, "c1", 2L, "d2", 3L, "e16", 10L), deliveries(network));
        var order = new ArrayList<String>();
        for (TraceEvent event : network.trace()) {
            if (event instanceof TraceEvent.Delivered(SimTime time, Message message) && message.body() instanceof Load load) {
                order.add(load.name());
            }
        }
        assertEquals(List.of("b0", "c1", "d2", "a5", "e16"), order);
        assertEquals(0L, network.draws());
    }

    private void withoutABandwidthOnlyLatencyCounts() {
        var loads = List.of(new Load("a5", 5), new Load("e16", 16));
        var unlimited = run(NetworkConditions.FIXED, loads);
        assertEquals(Map.of("a5", 2L, "e16", 2L), deliveries(unlimited));
        // The default payload is 0, so a body that does not override it is never delayed.
        assertEquals(0L, new MessageBody() { }.payload());
    }

    private void bandwidthMakesNoDrawsAndKeepsEachLinksDraws() {
        // With jitter and loss, a bandwidth changes delivery ticks only: the same draws, in the same order, decide
        // the same losses and jitters.
        var loads = new ArrayList<Load>();
        for (int i = 0; i < 40; i++) {
            loads.add(new Load("m" + (100 + i), i % 7));
        }
        var plain = run(new NetworkConditions(5, 3, 200), loads);
        var limited = run(new NetworkConditions(5, 3, 200, 0, 3), loads);
        assertEquals(plain.draws(), limited.draws());
        var plainTicks = deliveries(plain);
        var limitedTicks = deliveries(limited);
        assertEquals(plainTicks.keySet(), limitedTicks.keySet());
        assertTrue(plainTicks.size() > 20 && plainTicks.size() < 40);
        for (Load load : loads) {
            if (plainTicks.containsKey(load.name())) {
                assertEquals(plainTicks.get(load.name()) + load.records() / 3, (long) limitedTicks.get(load.name()));
            }
        }
    }

    private void conditionsValidateAndPrintTheBandwidth() {
        assertThrows(IllegalArgumentException.class, () -> new NetworkConditions(0, 0, 0, 0, -1));
        assertEquals(0, NetworkConditions.FIXED.bandwidth());
        assertEquals(4, NetworkConditions.FIXED.withBandwidth(4).bandwidth());
        assertEquals(0L, NetworkConditions.FIXED.transmissionTicks(99));
        assertEquals(2L, NetworkConditions.FIXED.withBandwidth(4).transmissionTicks(9));
        assertThrows(IllegalArgumentException.class, () -> NetworkConditions.FIXED.withBandwidth(4).transmissionTicks(-1));
        var topology = Topology.fullMesh(2, 2);
        assertEquals("# chronos-trace/4 scenario=x nodes=2 links=2 rng=" + chronos.simulation.SplitMix64.IDENTITY
                + " seed=3 jitter=0 loss=0 bandwidth=2", TraceFormat.header("x", topology, new NetworkConditions(3, 0, 0, 0, 2)));
        assertFalse(TraceFormat.header("x", topology, new NetworkConditions(3, 0, 0, 0, 0)).contains("bandwidth"));
    }
}
