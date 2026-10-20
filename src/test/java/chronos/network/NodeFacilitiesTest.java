package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.simulation.SplitMix64;
import java.util.ArrayList;
import java.util.List;
import java.util.function.BiConsumer;
import java.util.function.Consumer;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** v0.3 node facilities (ADR-0008): timers, per-node draws, observations, crash-stop. */
public final class NodeFacilitiesTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);

    private record Note(String text) implements MessageBody {}

    private record Mood(String value) implements Observation {}

    /** Start action, timer reaction, and message reaction, each optional. */
    private static final class Scripted implements NodeBehavior {
        private final Consumer<NodeContext> start;
        private final BiConsumer<NodeContext, String> timer;
        private final List<String> log = new ArrayList<>();

        private Scripted(Consumer<NodeContext> start, BiConsumer<NodeContext, String> timer) {
            this.start = start;
            this.timer = timer;
        }

        @Override
        public void onStart(NodeContext context) {
            start.accept(context);
        }

        @Override
        public void onMessage(NodeContext context, Message message) {
            log.add("message@" + context.now().ticks());
        }

        @Override
        public void onTimer(NodeContext context, String name) {
            log.add(name + "@" + context.now().ticks());
            timer.accept(context, name);
        }
    }

    public static List<TestCase> cases() {
        var suite = new NodeFacilitiesTest();
        return List.of(
                new TestCase("NodeFacilitiesTest.timersFireAfterDelayAndRestartSupersedes", suite::timersFireAfterDelayAndRestartSupersedes),
                new TestCase("NodeFacilitiesTest.cancelledTimersNeverFireAndPeriodicTimersRepeat", suite::cancelledTimersNeverFireAndPeriodicTimersRepeat),
                new TestCase("NodeFacilitiesTest.facilityArgumentsAreValidatedAndCallbackScoped", suite::facilityArgumentsAreValidatedAndCallbackScoped),
                new TestCase("NodeFacilitiesTest.drawsComeFromEachNodesOwnKeyedStream", suite::drawsComeFromEachNodesOwnKeyedStream),
                new TestCase("NodeFacilitiesTest.observationsAreRecordedInCallOrder", suite::observationsAreRecordedInCallOrder),
                new TestCase("NodeFacilitiesTest.crashStopsTimersAndDropsLaterDeliveries", suite::crashStopsTimersAndDropsLaterDeliveries),
                new TestCase("NodeFacilitiesTest.crashSchedulingIsValidatedScenarioControl", suite::crashSchedulingIsValidatedScenarioControl)
        );
    }

    private static Topology pair() {
        return Topology.of(List.of(N1, N2), Link.bidirectional(N1, N2, 3));
    }

    private static Scripted starting(Consumer<NodeContext> start) {
        return new Scripted(start, (context, name) -> {});
    }

    private void timersFireAfterDelayAndRestartSupersedes() {
        var node = starting(context -> {
            context.startTimer("a", 5);
            context.startTimer("b", 3);
            context.startTimer("a", 7);
        });
        var network = new SimulatedNetwork(pair(), id -> id.equals(N1) ? node : starting(context -> {}));
        network.start();
        network.runUntilIdle(100);
        assertEquals(List.of("b@3", "a@7"), node.log);
        assertEquals(List.of(new TraceEvent.TimerFired(new SimTime(3), N1, "b"),
                new TraceEvent.TimerFired(new SimTime(7), N1, "a")), timerEvents(network));
    }

    private void cancelledTimersNeverFireAndPeriodicTimersRepeat() {
        var node = new Scripted(context -> {
            context.startTimer("once", 2);
            context.cancelTimer("once");
            context.cancelTimer("never-started");
            context.startTimer("tick", 3);
        }, (context, name) -> context.startTimer("tick", 3));
        var network = new SimulatedNetwork(pair(), id -> id.equals(N1) ? node : starting(context -> {}));
        network.start();
        network.runUntil(new SimTime(10), 100);
        assertEquals(List.of("tick@3", "tick@6", "tick@9"), node.log);
        assertEquals(new SimTime(10), network.now());
    }

    private void facilityArgumentsAreValidatedAndCallbackScoped() {
        assertRejected(IllegalArgumentException.class, context -> context.startTimer("t", 0));
        assertRejected(IllegalArgumentException.class, context -> context.startTimer(" ", 1));
        assertRejected(NullPointerException.class, context -> context.startTimer(null, 1));
        assertRejected(NullPointerException.class, context -> context.cancelTimer(null));
        assertRejected(IllegalArgumentException.class, context -> context.draw(0));
        assertRejected(NullPointerException.class, context -> context.observe(null));
        var stash = new ArrayList<NodeContext>();
        var network = new SimulatedNetwork(pair(), id -> starting(stash::add));
        network.start();
        network.runUntilIdle(10);
        NodeContext stale = stash.get(0);
        assertThrows(IllegalStateException.class, () -> stale.startTimer("late", 1));
        assertThrows(IllegalStateException.class, () -> stale.cancelTimer("late"));
        assertThrows(IllegalStateException.class, () -> stale.draw(10));
        assertThrows(IllegalStateException.class, () -> stale.observe(new Mood("late")));
    }

    private static void assertRejected(Class<? extends Throwable> expected, Consumer<NodeContext> action) {
        var network = new SimulatedNetwork(pair(), id -> starting(id.equals(N1) ? action : context -> {}));
        network.start();
        assertThrows(expected, () -> network.runUntilIdle(10));
        assertTrue(network.failed());
    }

    private void drawsComeFromEachNodesOwnKeyedStream() {
        var conditions = new NetworkConditions(9, 0, 0);
        var first = drawsPerNode(conditions, 5);
        var expectedN1 = SplitMix64.stream(9, SimulatedNetwork.NODE_DOMAIN, 1);
        var expectedN2 = SplitMix64.stream(9, SimulatedNetwork.NODE_DOMAIN, 2);
        for (int i = 0; i < 5; i++) {
            assertEquals(expectedN1.nextLong(1000), (long) first.get(0).get(i));
            assertEquals(expectedN2.nextLong(1000), (long) first.get(1).get(i));
        }
        // More draws by n2 do not change n1's sequence.
        assertEquals(first.get(0), drawsPerNode(conditions, 5, 50).get(0));
    }

    private static List<List<Long>> drawsPerNode(NetworkConditions conditions, int count) {
        return drawsPerNode(conditions, count, count);
    }

    private static List<List<Long>> drawsPerNode(NetworkConditions conditions, int n1Count, int n2Count) {
        var n1 = new ArrayList<Long>();
        var n2 = new ArrayList<Long>();
        var network = new SimulatedNetwork(pair(), id -> starting(context -> {
            boolean first = context.self().equals(N1);
            for (int i = 0; i < (first ? n1Count : n2Count); i++) {
                (first ? n1 : n2).add(context.draw(1000));
            }
        }), conditions);
        network.start();
        network.runUntilIdle(10);
        assertEquals(n1Count + n2Count, network.draws());
        return List.of(n1, n2);
    }

    private void observationsAreRecordedInCallOrder() {
        var network = new SimulatedNetwork(pair(), id -> starting(context -> {
            if (context.self().equals(N1)) {
                context.observe(new Mood("before"));
                context.send(N2, new Note("x"));
                context.observe(new Mood("after"));
            }
        }));
        network.start();
        network.runUntilIdle(10);
        var trace = network.trace();
        assertEquals(new TraceEvent.Observed(SimTime.ZERO, N1, new Mood("before")), trace.get(0));
        assertTrue(trace.get(1) instanceof TraceEvent.Sent);
        assertEquals(new TraceEvent.Observed(SimTime.ZERO, N1, new Mood("after")), trace.get(2));
    }

    private void crashStopsTimersAndDropsLaterDeliveries() {
        var n2 = starting(context -> {
            context.send(N1, new Note("sent-before-crash"));
            context.startTimer("t", 5);
        });
        var n1 = starting(context -> context.send(N2, new Note("arrives-after-crash")));
        var network = new SimulatedNetwork(pair(), id -> id.equals(N1) ? n1 : n2);
        network.scheduleCrash(new SimTime(2), N2);
        network.scheduleCrash(new SimTime(2), N2);
        network.start();
        network.runUntilIdle(100);
        assertTrue(network.isCrashed(N2));
        assertEquals(List.of(), n2.log);
        assertEquals(List.of("message@3"), n1.log);
        long crashes = network.trace().stream().filter(TraceEvent.Crashed.class::isInstance).count();
        assertEquals(1, crashes);
        var dropped = network.trace().stream().filter(TraceEvent.Dropped.class::isInstance)
                .map(TraceEvent.Dropped.class::cast).toList();
        assertEquals(1, dropped.size());
        assertEquals(DropReason.NODE_DOWN, dropped.get(0).reason());
        assertEquals(new SimTime(3), dropped.get(0).time());
        assertEquals(List.of(), timerEvents(network));
    }

    private void crashSchedulingIsValidatedScenarioControl() {
        var before = new ArrayList<String>();
        var network = new SimulatedNetwork(pair(), id -> starting(context -> before.add(context.self().toString())));
        network.scheduleCrash(SimTime.ZERO, N1);
        network.start();
        network.runUntilIdle(10);
        assertEquals(List.of("n2"), before);
        assertThrows(IllegalArgumentException.class, () -> network.scheduleCrash(new SimTime(5), new NodeId(9)));
        network.runUntil(new SimTime(4), 10);
        assertThrows(IllegalArgumentException.class, () -> network.scheduleCrash(new SimTime(3), N2));

        var holder = new ArrayList<SimulatedNetwork>();
        var selfCrashing = new SimulatedNetwork(pair(),
                id -> starting(context -> holder.get(0).scheduleCrash(new SimTime(1), context.self())));
        holder.add(selfCrashing);
        selfCrashing.start();
        assertThrows(IllegalStateException.class, () -> selfCrashing.runUntilIdle(10));
        assertTrue(selfCrashing.failed());
    }

    private static List<TraceEvent> timerEvents(SimulatedNetwork network) {
        return network.trace().stream().filter(TraceEvent.TimerFired.class::isInstance).toList();
    }
}
