package chronos.app;

import chronos.core.NodeId;
import chronos.network.TraceEvent;
import java.util.List;
import java.util.TreeMap;
import java.util.TreeSet;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class FloodScenarioTest {
    public static List<TestCase> cases() {
        var suite = new FloodScenarioTest();
        return List.of(
                new TestCase("FloodScenarioTest.rumorReachesEveryNodeAndEachForwardsOnce", suite::rumorReachesEveryNodeAndEachForwardsOnce),
                new TestCase("FloodScenarioTest.nodesNeverForwardBackToTheirFirstSender", suite::nodesNeverForwardBackToTheirFirstSender),
                new TestCase("FloodScenarioTest.repeatedRunsProduceIdenticalTraces", suite::repeatedRunsProduceIdenticalTraces)
        );
    }

    private void rumorReachesEveryNodeAndEachForwardsOnce() {
        var network = FloodScenario.run();
        assertFalse(network.failed());
        var reached = new TreeSet<NodeId>();
        var sendTicks = new TreeMap<NodeId, TreeSet<Long>>();
        for (TraceEvent event : network.trace()) {
            switch (event) {
                case TraceEvent.Delivered delivered -> reached.add(delivered.message().destination());
                case TraceEvent.Sent sent -> sendTicks
                        .computeIfAbsent(sent.message().source(), node -> new TreeSet<>())
                        .add(sent.time().ticks());
                case TraceEvent.Dropped dropped -> throw new AssertionError("Unexpected drop " + dropped);
            }
        }
        assertEquals(FloodScenario.topology().nodes(), List.copyOf(reached));
        assertEquals(FloodScenario.topology().nodes(), List.copyOf(sendTicks.keySet()));
        // A node forwards in exactly one callback: all its sends share one tick.
        sendTicks.values().forEach(ticks -> assertEquals(1, ticks.size()));
    }

    private void nodesNeverForwardBackToTheirFirstSender() {
        var heardFrom = new TreeMap<NodeId, NodeId>();
        for (TraceEvent event : FloodScenario.run().trace()) {
            var message = event.message();
            switch (event) {
                case TraceEvent.Delivered _ -> heardFrom.putIfAbsent(message.destination(), message.source());
                case TraceEvent.Sent _ -> {
                    if (!message.source().equals(FloodScenario.ORIGIN)) {
                        assertFalse(message.destination().equals(heardFrom.get(message.source())));
                    }
                }
                case TraceEvent.Dropped _ -> throw new AssertionError("Unexpected drop " + event);
            }
        }
    }

    private void repeatedRunsProduceIdenticalTraces() {
        assertEquals(FloodScenario.run().trace(), FloodScenario.run().trace());
        assertEquals(FloodScenario.render(), FloodScenario.render());
    }
}
