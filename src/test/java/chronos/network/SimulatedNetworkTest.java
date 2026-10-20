package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeSet;
import java.util.function.BiConsumer;
import java.util.function.Consumer;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class SimulatedNetworkTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N5 = new NodeId(5);

    private record Note(String text) implements MessageBody {}

    /** Test behavior: optional start action, optional reaction, and a log of what it received. */
    private static final class Probe implements NodeBehavior {
        private final Consumer<NodeContext> start;
        private final BiConsumer<NodeContext, Message> reaction;
        private final List<String> received = new ArrayList<>();

        private Probe(Consumer<NodeContext> start, BiConsumer<NodeContext, Message> reaction) {
            this.start = start;
            this.reaction = reaction;
        }

        static Probe passive() {
            return new Probe(context -> {}, (context, message) -> {});
        }

        static Probe starting(Consumer<NodeContext> start) {
            return new Probe(start, (context, message) -> {});
        }

        static Probe reacting(BiConsumer<NodeContext, Message> reaction) {
            return new Probe(context -> {}, reaction);
        }

        @Override
        public void onStart(NodeContext context) {
            start.accept(context);
        }

        @Override
        public void onMessage(NodeContext context, Message message) {
            received.add("t=" + context.now().ticks() + " #" + message.id() + " "
                    + message.source() + "->" + context.self() + " " + message.body());
            reaction.accept(context, message);
        }
    }

    public static List<TestCase> cases() {
        var suite = new SimulatedNetworkTest();
        return List.of(
                new TestCase("SimulatedNetworkTest.validatesConstructionAndLifecycle", suite::validatesConstructionAndLifecycle),
                new TestCase("SimulatedNetworkTest.startsRunAtTickZeroInAscendingNodeOrder", suite::startsRunAtTickZeroInAscendingNodeOrder),
                new TestCase("SimulatedNetworkTest.deliversOnceAtSendTimePlusLatency", suite::deliversOnceAtSendTimePlusLatency),
                new TestCase("SimulatedNetworkTest.sameLinkSendsInOneTickArriveInSendOrder", suite::sameLinkSendsInOneTickArriveInSendOrder),
                new TestCase("SimulatedNetworkTest.sameTickArrivalsFromDifferentSendersFollowSendOrder", suite::sameTickArrivalsFromDifferentSendersFollowSendOrder),
                new TestCase("SimulatedNetworkTest.missingLinkRecordsSentThenDropped", suite::missingLinkRecordsSentThenDropped),
                new TestCase("SimulatedNetworkTest.invalidSendsFailExplicitlyAndFreezeTheRun", suite::invalidSendsFailExplicitlyAndFreezeTheRun),
                new TestCase("SimulatedNetworkTest.everySendHasOneOutcomeIdsAndTimesAreOrdered", suite::everySendHasOneOutcomeIdsAndTimesAreOrdered),
                new TestCase("SimulatedNetworkTest.contextIsScopedToItsNodeAndCallback", suite::contextIsScopedToItsNodeAndCallback),
                new TestCase("SimulatedNetworkTest.nodeFailureFreezesTheNetwork", suite::nodeFailureFreezesTheNetwork),
                new TestCase("SimulatedNetworkTest.endlessPingPongStopsAtTheEventBudget", suite::endlessPingPongStopsAtTheEventBudget),
                new TestCase("SimulatedNetworkTest.traceSnapshotsAreImmutable", suite::traceSnapshotsAreImmutable)
        );
    }

    /** One behavior per node: the given probes, and a fresh passive probe for the rest. */
    private static SimulatedNetwork network(Topology topology, Map<NodeId, Probe> probes) {
        return new SimulatedNetwork(topology, id -> probes.containsKey(id) ? probes.get(id) : Probe.passive());
    }

    private void validatesConstructionAndLifecycle() {
        var topology = Topology.fullMesh(2, 1);
        var shared = Probe.passive();
        assertThrows(IllegalArgumentException.class, () -> new SimulatedNetwork(topology, id -> shared));
        assertThrows(NullPointerException.class, () -> new SimulatedNetwork(topology, id -> null));
        var network = new SimulatedNetwork(topology, id -> Probe.passive());
        assertThrows(IllegalStateException.class, () -> network.runUntilIdle(1));
        network.start();
        assertThrows(IllegalStateException.class, network::start);
        assertEquals(2, network.runUntilIdle(5));
        assertEquals(SimTime.ZERO, network.now());
    }

    private void startsRunAtTickZeroInAscendingNodeOrder() {
        var started = new ArrayList<String>();
        var topology = Topology.of(List.of(N3, N1, N2), List.of());
        var network = new SimulatedNetwork(topology, id -> Probe.starting(
                context -> started.add(context.self() + "@" + context.now().ticks())));
        network.start();
        network.runUntilIdle(10);
        assertEquals(List.of("n1@0", "n2@0", "n3@0"), started);
    }

    private void deliversOnceAtSendTimePlusLatency() {
        var topology = Topology.of(List.of(N1, N2), List.of(new Link(N1, N2, 3)));
        var receiver = Probe.passive();
        var network = network(topology, Map.of(
                N1, Probe.starting(context -> context.send(N2, new Note("hello"))),
                N2, receiver));
        network.start();
        assertEquals(3, network.runUntilIdle(10));
        assertEquals(List.of("t=3 #1 n1->n2 Note[text=hello]"), receiver.received);
        var message = new Message(1, N1, N2, SimTime.ZERO, new Note("hello"));
        assertEquals(List.of(new TraceEvent.Sent(SimTime.ZERO, message),
                new TraceEvent.Delivered(new SimTime(3), message)), network.trace());
        assertEquals(new SimTime(3), network.now());
    }

    private void sameLinkSendsInOneTickArriveInSendOrder() {
        var topology = Topology.of(List.of(N1, N2), List.of(new Link(N1, N2, 2)));
        var receiver = Probe.passive();
        var network = network(topology, Map.of(
                N1, Probe.starting(context -> {
                    context.send(N2, new Note("a"));
                    context.send(N2, new Note("b"));
                    context.send(N2, new Note("c"));
                }),
                N2, receiver));
        network.start();
        network.runUntilIdle(10);
        assertEquals(List.of("t=2 #1 n1->n2 Note[text=a]", "t=2 #2 n1->n2 Note[text=b]",
                "t=2 #3 n1->n2 Note[text=c]"), receiver.received);
    }

    private void sameTickArrivalsFromDifferentSendersFollowSendOrder() {
        // n1 and n4 send at tick 0 (start order), n3 relays at tick 1; all three reach n2 at tick 3.
        var topology = Topology.of(List.of(N1, N2, N3, N4), List.of(
                new Link(N1, N2, 3), new Link(N1, N3, 1), new Link(N4, N2, 3), new Link(N3, N2, 2)));
        var receiver = Probe.passive();
        var network = network(topology, Map.of(
                N1, Probe.starting(context -> {
                    context.send(N2, new Note("n1-direct"));
                    context.send(N3, new Note("poke"));
                }),
                N2, receiver,
                N3, Probe.reacting((context, message) -> context.send(N2, new Note("n3-relayed"))),
                N4, Probe.starting(context -> context.send(N2, new Note("n4-direct")))));
        network.start();
        network.runUntilIdle(20);
        assertEquals(List.of("t=3 #1 n1->n2 Note[text=n1-direct]", "t=3 #3 n4->n2 Note[text=n4-direct]",
                "t=3 #4 n3->n2 Note[text=n3-relayed]"), receiver.received);
    }

    private void missingLinkRecordsSentThenDropped() {
        var topology = Topology.of(List.of(N1, N2), List.of());
        var receiver = Probe.passive();
        var network = network(topology, Map.of(
                N1, Probe.starting(context -> context.send(N2, new Note("lost"))),
                N2, receiver));
        network.start();
        assertEquals(2, network.runUntilIdle(10));
        var message = new Message(1, N1, N2, SimTime.ZERO, new Note("lost"));
        assertEquals(List.of(new TraceEvent.Sent(SimTime.ZERO, message),
                new TraceEvent.Dropped(SimTime.ZERO, message, DropReason.NO_LINK)), network.trace());
        assertEquals(List.of(), receiver.received);
        assertFalse(network.failed());
    }

    private void invalidSendsFailExplicitlyAndFreezeTheRun() {
        var topology = Topology.of(List.of(N1, N2), List.of(new Link(N1, N2, 1)));
        assertRejectedSend(topology, IllegalArgumentException.class, context -> context.send(N5, new Note("x")));
        assertRejectedSend(topology, IllegalArgumentException.class, context -> context.send(N1, new Note("x")));
        assertRejectedSend(topology, NullPointerException.class, context -> context.send(N2, null));
        assertRejectedSend(topology, NullPointerException.class, context -> context.send(null, new Note("x")));
    }

    private static void assertRejectedSend(Topology topology, Class<? extends Throwable> expected,
            Consumer<NodeContext> badSend) {
        var network = network(topology, Map.of(N1, Probe.starting(badSend)));
        network.start();
        assertThrows(expected, () -> network.runUntilIdle(10));
        assertTrue(network.failed());
        assertEquals(List.of(), network.trace());
        assertThrows(IllegalStateException.class, () -> network.runUntilIdle(10));
    }

    private void everySendHasOneOutcomeIdsAndTimesAreOrdered() {
        var links = new ArrayList<Link>();
        links.addAll(Link.bidirectional(N1, N2, 1));
        links.addAll(Link.bidirectional(N2, N3, 2));
        links.addAll(Link.bidirectional(N3, N4, 3));
        links.addAll(Link.bidirectional(N4, N5, 1));
        links.add(new Link(N5, N1, 2));
        var topology = Topology.of(List.of(N1, N2, N3, N4, N5), links);
        // Every node greets every other node, linked or not: 20 sends over 9 directed links.
        var network = new SimulatedNetwork(topology, id -> Probe.starting(context -> {
            for (NodeId other : topology.nodes()) {
                if (!other.equals(context.self())) {
                    context.send(other, new Note(context.self() + "-hello"));
                }
            }
        }));
        network.start();
        network.runUntilIdle(100);
        var sentIds = new ArrayList<Long>();
        var outcomeIds = new ArrayList<Long>();
        long delivered = 0;
        SimTime previous = SimTime.ZERO;
        for (TraceEvent event : network.trace()) {
            assertTrue(event.time().compareTo(previous) >= 0);
            previous = event.time();
            if (!(event instanceof TraceEvent.MessageEvent messageEvent)) {
                continue;
            }
            Message message = messageEvent.message();
            switch (messageEvent) {
                case TraceEvent.Sent sent -> {
                    sentIds.add(message.id());
                    assertEquals(message.sentAt(), sent.time());
                }
                case TraceEvent.Delivered arrival -> {
                    outcomeIds.add(message.id());
                    delivered++;
                    long latency = topology.latency(message.source(), message.destination()).orElseThrow();
                    assertEquals(message.sentAt().plus(latency), arrival.time());
                }
                case TraceEvent.Dropped drop -> {
                    outcomeIds.add(message.id());
                    assertEquals(DropReason.NO_LINK, drop.reason());
                    assertTrue(topology.latency(message.source(), message.destination()).isEmpty());
                    assertEquals(message.sentAt(), drop.time());
                }
            }
        }
        var expectedIds = new ArrayList<Long>();
        for (long id = 1; id <= 20; id++) {
            expectedIds.add(id);
        }
        assertEquals(expectedIds, sentIds);
        assertEquals(20, outcomeIds.size());
        assertEquals(20, new TreeSet<>(outcomeIds).size());
        assertEquals(9, delivered);
    }

    private void contextIsScopedToItsNodeAndCallback() {
        var topology = Topology.fullMesh(3, 1);
        var stash = new ArrayList<NodeContext>();
        var network = network(topology, Map.of(N1, Probe.starting(stash::add)));
        network.start();
        network.runUntilIdle(10);
        NodeContext stale = stash.get(0);
        assertEquals(N1, stale.self());
        assertEquals(List.of(N2, N3), stale.neighbors());
        assertThrows(IllegalStateException.class, () -> stale.send(N2, new Note("late")));

        var borrowed = new ArrayList<NodeContext>();
        var impersonation = network(topology, Map.of(
                N1, Probe.starting(context -> {
                    borrowed.add(context);
                    context.send(N2, new Note("poke"));
                }),
                N2, Probe.reacting((context, message) -> borrowed.get(0).send(N3, new Note("as-n1")))));
        impersonation.start();
        assertThrows(IllegalStateException.class, () -> impersonation.runUntilIdle(10));
        assertTrue(impersonation.failed());
    }

    private void nodeFailureFreezesTheNetwork() {
        var topology = Topology.of(List.of(N1, N2), List.of(new Link(N1, N2, 1)));
        var failure = new IllegalStateException("node failure");
        var network = network(topology, Map.of(
                N1, Probe.starting(context -> context.send(N2, new Note("x"))),
                N2, Probe.reacting((context, message) -> { throw failure; })));
        network.start();
        assertSame(failure, assertThrows(IllegalStateException.class, () -> network.runUntilIdle(10)));
        assertTrue(network.failed());
        assertEquals(new SimTime(1), network.now());
        assertEquals(2, network.trace().size());
        assertThrows(IllegalStateException.class, () -> network.runUntilIdle(10));
    }

    private void endlessPingPongStopsAtTheEventBudget() {
        var topology = Topology.of(List.of(N1, N2), Link.bidirectional(N1, N2, 1));
        BiConsumer<NodeContext, Message> echo = (context, message) -> context.send(message.source(), message.body());
        var network = network(topology, Map.of(
                N1, new Probe(context -> context.send(N2, new Note("ping")), echo),
                N2, Probe.reacting(echo)));
        network.start();
        assertThrows(IllegalStateException.class, () -> network.runUntilIdle(50));
        assertFalse(network.failed());
        // 2 starts at tick 0, then one delivery per tick for 48 ticks.
        assertEquals(new SimTime(48), network.now());
    }

    private void traceSnapshotsAreImmutable() {
        var topology = Topology.of(List.of(N1, N2), List.of(new Link(N1, N2, 1)));
        var network = network(topology, Map.of(N1, Probe.starting(context -> context.send(N2, new Note("x")))));
        network.start();
        var before = network.trace();
        network.runUntilIdle(10);
        var after = network.trace();
        assertEquals(0, before.size());
        assertEquals(2, after.size());
        assertThrows(UnsupportedOperationException.class, () -> after.add(after.get(0)));
    }
}
