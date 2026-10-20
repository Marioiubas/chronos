package chronos.app;

import chronos.core.NodeId;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.List;
import java.util.TreeMap;
import java.util.TreeSet;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class FloodScenarioTest {
    private static final NetworkConditions SEEDED = new NetworkConditions(42, 3, 150);

    public static List<TestCase> cases() {
        var suite = new FloodScenarioTest();
        return List.of(
                new TestCase("FloodScenarioTest.rumorReachesEveryNodeAndEachForwardsOnce", suite::rumorReachesEveryNodeAndEachForwardsOnce),
                new TestCase("FloodScenarioTest.nodesNeverForwardBackToTheirFirstSender", suite::nodesNeverForwardBackToTheirFirstSender),
                new TestCase("FloodScenarioTest.repeatedRunsProduceIdenticalTraces", suite::repeatedRunsProduceIdenticalTraces),
                new TestCase("FloodScenarioTest.seededFloodRespectsJitterBoundsAndRepeats", suite::seededFloodRespectsJitterBoundsAndRepeats),
                new TestCase("FloodScenarioTest.commandLineOptionsBecomeConditions", suite::commandLineOptionsBecomeConditions)
        );
    }

    private void rumorReachesEveryNodeAndEachForwardsOnce() {
        var network = FloodScenario.run(NetworkConditions.FIXED);
        assertFalse(network.failed());
        assertEquals(0, network.draws());
        var reached = new TreeSet<NodeId>();
        var sendTicks = new TreeMap<NodeId, TreeSet<Long>>();
        for (TraceEvent event : network.trace()) {
            switch (event) {
                case TraceEvent.Delivered delivered -> reached.add(delivered.message().destination());
                case TraceEvent.Sent sent -> sendTicks
                        .computeIfAbsent(sent.message().source(), node -> new TreeSet<>())
                        .add(sent.time().ticks());
                case TraceEvent.Dropped dropped -> throw new AssertionError("Unexpected drop " + dropped);
                case TraceEvent.TimerFired _, TraceEvent.Observed _, TraceEvent.Input _, TraceEvent.FaultEvent _ ->
                        throw new AssertionError("The flood uses no timers, notes, inputs, or faults: " + event);
            }
        }
        assertEquals(FloodScenario.topology().nodes(), List.copyOf(reached));
        assertEquals(FloodScenario.topology().nodes(), List.copyOf(sendTicks.keySet()));
        // A node forwards in exactly one callback: all its sends share one tick.
        sendTicks.values().forEach(ticks -> assertEquals(1, ticks.size()));
    }

    private void nodesNeverForwardBackToTheirFirstSender() {
        for (NetworkConditions conditions : List.of(NetworkConditions.FIXED, SEEDED)) {
            var heardFrom = new TreeMap<NodeId, NodeId>();
            for (TraceEvent event : FloodScenario.run(conditions).trace()) {
                if (!(event instanceof TraceEvent.MessageEvent messageEvent)) {
                    continue;
                }
                var message = messageEvent.message();
                switch (messageEvent) {
                    case TraceEvent.Delivered _ -> heardFrom.putIfAbsent(message.destination(), message.source());
                    case TraceEvent.Sent _ -> {
                        if (!message.source().equals(FloodScenario.ORIGIN)) {
                            assertFalse(message.destination().equals(heardFrom.get(message.source())));
                        }
                    }
                    case TraceEvent.Dropped _ -> {}
                }
            }
        }
    }

    private void repeatedRunsProduceIdenticalTraces() {
        assertEquals(FloodScenario.run(NetworkConditions.FIXED).trace(),
                FloodScenario.run(NetworkConditions.FIXED).trace());
        assertEquals(FloodScenario.render(NetworkConditions.FIXED), FloodScenario.render(NetworkConditions.FIXED));
    }

    private void seededFloodRespectsJitterBoundsAndRepeats() {
        var network = FloodScenario.run(SEEDED);
        assertFalse(network.failed());
        assertTrue(network.draws() > 0);
        var topology = FloodScenario.topology();
        for (TraceEvent event : network.trace()) {
            if (event instanceof TraceEvent.Delivered delivered) {
                var message = delivered.message();
                long latency = topology.latency(message.source(), message.destination()).orElseThrow();
                long delay = delivered.time().ticks() - message.sentAt().ticks();
                assertTrue(delay >= latency && delay <= latency + SEEDED.maxJitterTicks());
            }
        }
        assertEquals(network.trace(), FloodScenario.run(SEEDED).trace());
        assertEquals(FloodScenario.render(SEEDED), FloodScenario.render(SEEDED));
    }

    private void commandLineOptionsBecomeConditions() {
        assertEquals(SEEDED, ChronosApplication.conditions(List.of("seed=42", "jitter=3", "loss=150")));
        assertEquals(NetworkConditions.FIXED, ChronosApplication.conditions(List.of()));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.conditions(List.of("seed")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.conditions(List.of("speed=1")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.conditions(List.of("loss=x")));
        assertThrows(IllegalArgumentException.class, () -> ChronosApplication.conditions(List.of("loss=2000")));
    }
}
