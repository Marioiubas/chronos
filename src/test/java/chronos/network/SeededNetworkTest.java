package chronos.network;

import chronos.core.NodeId;
import chronos.simulation.SplitMix64;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class SeededNetworkTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);

    private record Note(String text) implements MessageBody {}

    private record Planned(NodeId destination, String text) {}

    public static List<TestCase> cases() {
        var suite = new SeededNetworkTest();
        return List.of(
                new TestCase("SeededNetworkTest.fixedConditionsMakeNoDrawsAndIgnoreTheSeed", suite::fixedConditionsMakeNoDrawsAndIgnoreTheSeed),
                new TestCase("SeededNetworkTest.jitterStaysWithinBoundsAndVaries", suite::jitterStaysWithinBoundsAndVaries),
                new TestCase("SeededNetworkTest.lossExtremesLoseEverythingOrNothing", suite::lossExtremesLoseEverythingOrNothing),
                new TestCase("SeededNetworkTest.lossRateIsPlausibleAndDrawOrderIsLossThenJitter", suite::lossRateIsPlausibleAndDrawOrderIsLossThenJitter),
                new TestCase("SeededNetworkTest.outcomesMatchAnIndependentReplayOfTheDrawRules", suite::outcomesMatchAnIndependentReplayOfTheDrawRules),
                new TestCase("SeededNetworkTest.sameSeedSameTraceDifferentSeedDifferentTrace", suite::sameSeedSameTraceDifferentSeedDifferentTrace),
                new TestCase("SeededNetworkTest.linkStreamIgnoresTrafficOnOtherLinks", suite::linkStreamIgnoresTrafficOnOtherLinks),
                new TestCase("SeededNetworkTest.jitterCanReorderMessagesOnOneLink", suite::jitterCanReorderMessagesOnOneLink),
                new TestCase("SeededNetworkTest.sameTickDeliveriesStillFollowSendOrder", suite::sameTickDeliveriesStillFollowSendOrder)
        );
    }

    private void fixedConditionsMakeNoDrawsAndIgnoreTheSeed() {
        var topology = Topology.fullMesh(3, 2);
        var plans = Map.of(N1, notes(N2, "a", 5), N2, notes(N3, "b", 5), N3, notes(N1, "c", 5));
        var fixed = run(topology, NetworkConditions.FIXED, plans);
        var seededButFixed = run(topology, new NetworkConditions(77, 0, 0), plans);
        assertEquals(0, fixed.draws());
        assertEquals(0, seededButFixed.draws());
        assertEquals(fixed.trace(), seededButFixed.trace());
    }

    private void jitterStaysWithinBoundsAndVaries() {
        var topology = Topology.of(List.of(N1, N2), List.of(new Link(N1, N2, 2)));
        var network = run(topology, new NetworkConditions(9, 4, 0), Map.of(N1, notes(N2, "m", 50)));
        var delays = new TreeSet<Long>();
        for (long delay : deliveryDelays(network).values()) {
            assertTrue(delay >= 2 && delay <= 6);
            delays.add(delay);
        }
        assertEquals(50, deliveryDelays(network).size());
        assertTrue(delays.size() > 1);
        assertEquals(50, network.draws());
    }

    private void lossExtremesLoseEverythingOrNothing() {
        var topology = Topology.of(List.of(N1, N2), List.of(new Link(N1, N2, 1)));
        var allLost = run(topology, new NetworkConditions(5, 0, 1000), Map.of(N1, notes(N2, "m", 30)));
        assertEquals(0, deliveryDelays(allLost).size());
        assertEquals(30, dropReasons(allLost).size());
        assertTrue(dropReasons(allLost).stream().allMatch(DropReason.LOST::equals));
        assertEquals(30, allLost.draws());
        assertFalse(allLost.failed());
        var noneLost = run(topology, new NetworkConditions(5, 1, 0), Map.of(N1, notes(N2, "m", 30)));
        assertEquals(30, deliveryDelays(noneLost).size());
        assertEquals(List.of(), dropReasons(noneLost));
    }

    private void lossRateIsPlausibleAndDrawOrderIsLossThenJitter() {
        var topology = Topology.of(List.of(N1, N2), List.of(new Link(N1, N2, 1)));
        var network = run(topology, new NetworkConditions(11, 2, 250), Map.of(N1, notes(N2, "m", 2000)));
        long lost = dropReasons(network).size();
        long delivered = deliveryDelays(network).size();
        assertEquals(2000, lost + delivered);
        assertTrue(lost > 400 && lost < 600);
        // One loss draw per send, plus one jitter draw per delivered message.
        assertEquals(2000 + delivered, network.draws());
    }

    private void outcomesMatchAnIndependentReplayOfTheDrawRules() {
        // Oracle: replay ADR-0007 by hand on the link's own keyed stream, in send order:
        // loss draw nextLong(1000) < loss, then (if delivered) jitter draw nextLong(jitter + 1).
        long seed = 31;
        long jitter = 3;
        // Use the first loss draw itself as the threshold: draw == threshold must be delivered.
        int loss = (int) SplitMix64.stream(seed, SimulatedNetwork.LINK_DOMAIN, N1.number(), N2.number()).nextLong(1000);
        assertTrue(loss > 0);
        var topology = Topology.of(List.of(N1, N2), List.of(new Link(N1, N2, 2)));
        var network = run(topology, new NetworkConditions(seed, jitter, loss), Map.of(N1, notes(N2, "m", 200)));
        var stream = SplitMix64.stream(seed, SimulatedNetwork.LINK_DOMAIN, N1.number(), N2.number());
        var expected = new TreeMap<String, String>();
        for (int i = 1; i <= 200; i++) {
            boolean lost = stream.nextLong(1000) < loss;
            expected.put(new Note("m" + i).toString(),
                    lost ? DropReason.LOST.label() : "delay=" + (2 + stream.nextLong(jitter + 1)));
        }
        assertEquals(expected, outcomesTo(network, N2));
        assertFalse(outcomesTo(network, N2).get(new Note("m1").toString()).equals(DropReason.LOST.label()));
        assertEquals(stream.draws(), network.draws());
    }

    private void sameSeedSameTraceDifferentSeedDifferentTrace() {
        var topology = Topology.fullMesh(3, 1);
        var plans = Map.of(N1, notes(N2, "a", 20), N3, notes(N2, "b", 20));
        var first = run(topology, new NetworkConditions(1, 3, 200), plans).trace();
        assertEquals(first, run(topology, new NetworkConditions(1, 3, 200), plans).trace());
        assertFalse(first.equals(run(topology, new NetworkConditions(2, 3, 200), plans).trace()));
    }

    private void linkStreamIgnoresTrafficOnOtherLinks() {
        var topology = Topology.of(List.of(N1, N2, N3), List.of(new Link(N1, N2, 1), new Link(N1, N3, 1)));
        var conditions = new NetworkConditions(3, 5, 100);
        var alone = run(topology, conditions, Map.of(N1, notes(N2, "x", 20)));
        var extra = new ArrayList<Planned>(notes(N3, "other", 20));
        extra.addAll(notes(N2, "x", 20));
        var withOtherTraffic = run(topology, conditions, Map.of(N1, extra));
        assertEquals(outcomesTo(alone, N2), outcomesTo(withOtherTraffic, N2));
    }

    private void jitterCanReorderMessagesOnOneLink() {
        var topology = Topology.of(List.of(N1, N2), List.of(new Link(N1, N2, 1)));
        boolean reordered = false;
        for (long seed = 1; seed <= 200 && !reordered; seed++) {
            var network = run(topology, new NetworkConditions(seed, 5, 0), Map.of(N1, notes(N2, "m", 2)));
            var deliveredIds = new ArrayList<Long>();
            for (TraceEvent event : network.trace()) {
                if (event instanceof TraceEvent.Delivered delivered) {
                    deliveredIds.add(delivered.message().id());
                }
            }
            reordered = deliveredIds.equals(List.of(2L, 1L));
        }
        assertTrue(reordered);
    }

    private void sameTickDeliveriesStillFollowSendOrder() {
        var topology = Topology.fullMesh(3, 1);
        var plans = Map.of(N1, notes(N2, "a", 40), N2, notes(N3, "b", 40), N3, notes(N1, "c", 40));
        var network = run(topology, new NetworkConditions(21, 3, 100), plans);
        long previousTime = -1;
        long previousId = 0;
        for (TraceEvent event : network.trace()) {
            if (event instanceof TraceEvent.Delivered delivered) {
                long time = delivered.time().ticks();
                if (time == previousTime) {
                    assertTrue(delivered.message().id() > previousId);
                }
                previousTime = time;
                previousId = delivered.message().id();
            }
        }
    }

    private static List<Planned> notes(NodeId destination, String prefix, int count) {
        var planned = new ArrayList<Planned>();
        for (int i = 1; i <= count; i++) {
            planned.add(new Planned(destination, prefix + i));
        }
        return planned;
    }

    /** Each listed node sends its planned notes at tick 0, in order; every node ignores deliveries. */
    private static SimulatedNetwork run(Topology topology, NetworkConditions conditions,
            Map<NodeId, List<Planned>> plans) {
        var network = new SimulatedNetwork(topology, id -> new NodeBehavior() {
            @Override
            public void onStart(NodeContext context) {
                for (Planned planned : plans.getOrDefault(id, List.of())) {
                    context.send(planned.destination(), new Note(planned.text()));
                }
            }

            @Override
            public void onMessage(NodeContext context, Message message) {}
        }, conditions);
        network.start();
        network.runUntilIdle(100_000);
        return network;
    }

    /** Message id to delivery delay (delivery time minus send time). */
    private static TreeMap<Long, Long> deliveryDelays(SimulatedNetwork network) {
        var delays = new TreeMap<Long, Long>();
        for (TraceEvent event : network.trace()) {
            if (event instanceof TraceEvent.Delivered delivered) {
                delays.put(delivered.message().id(), delivered.time().ticks() - delivered.message().sentAt().ticks());
            }
        }
        return delays;
    }

    private static List<DropReason> dropReasons(SimulatedNetwork network) {
        var reasons = new ArrayList<DropReason>();
        for (TraceEvent event : network.trace()) {
            if (event instanceof TraceEvent.Dropped dropped) {
                reasons.add(dropped.reason());
            }
        }
        return reasons;
    }

    /** Body text to outcome ("lost" or the delivery delay) for messages sent to one node. */
    private static TreeMap<String, String> outcomesTo(SimulatedNetwork network, NodeId destination) {
        var outcomes = new TreeMap<String, String>();
        for (TraceEvent event : network.trace()) {
            if (!(event instanceof TraceEvent.MessageEvent messageEvent)) {
                continue;
            }
            Message message = messageEvent.message();
            if (!message.destination().equals(destination)) {
                continue;
            }
            String text = message.body().toString();
            switch (messageEvent) {
                case TraceEvent.Sent _ -> {}
                case TraceEvent.Delivered delivered ->
                        outcomes.put(text, "delay=" + (delivered.time().ticks() - message.sentAt().ticks()));
                case TraceEvent.Dropped dropped -> outcomes.put(text, dropped.reason().label());
            }
        }
        return outcomes;
    }
}
