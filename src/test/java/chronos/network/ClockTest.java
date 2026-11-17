package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.ArrayList;
import java.util.List;
import java.util.function.Consumer;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/**
 * v1.13 clocks per node (ADR-0024): readings, rates, timers in the node's own ticks, clock faults; and since v1.18
 * seeded drift, one rate drawn per named clock before the start (ADR-0029).
 */
public final class ClockTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);

    /** Restarts a periodic timer of {@code period} ticks, logging each firing as {@code name@reading}. */
    private static final class Periodic implements NodeBehavior {
        private final long period;
        private final Consumer<NodeContext> start;
        private final List<String> log = new ArrayList<>();

        private Periodic(long period, Consumer<NodeContext> start) {
            this.period = period;
            this.start = start;
        }

        private Periodic(long period) {
            this(period, context -> context.startTimer("tick", period));
        }

        @Override
        public void onStart(NodeContext context) {
            start.accept(context);
        }

        @Override
        public void onMessage(NodeContext context, Message message) {}

        @Override
        public void onTimer(NodeContext context, String name) {
            log.add(name + "@" + context.now().ticks());
            if (period > 0) {
                context.startTimer(name, period);
            }
        }
    }

    public static List<TestCase> cases() {
        var suite = new ClockTest();
        return List.of(
                new TestCase("ClockTest.exactClocksReadTrueTime", suite::exactClocksReadTrueTime),
                new TestCase("ClockTest.aSlowClockReadsLessAndItsTimersFireLater", suite::aSlowClockReadsLessAndItsTimersFireLater),
                new TestCase("ClockTest.aFastClockFiresAtTheFirstTickItsReadingIsDue", suite::aFastClockFiresAtTheFirstTickItsReadingIsDue),
                new TestCase("ClockTest.aDueReadingAlreadyReachedIsDueNow", suite::aDueReadingAlreadyReachedIsDueNow),
                new TestCase("ClockTest.aPendingTimerKeepsItsDueReadingAcrossChanges", suite::aPendingTimerKeepsItsDueReadingAcrossChanges),
                new TestCase("ClockTest.clockFaultsAreTracedValidatedAndOutliveCrashes", suite::clockFaultsAreTracedValidatedAndOutliveCrashes),
                new TestCase("ClockTest.seededDriftDrawsOneRatePerNamedClock", suite::seededDriftDrawsOneRatePerNamedClock),
                new TestCase("ClockTest.withoutDriftNothingIsDrawnAndOnlyNamedClocksDrift", suite::withoutDriftNothingIsDrawnAndOnlyNamedClocksDrift),
                new TestCase("ClockTest.driftIsValidatedAndDrawnOnceBeforeTheStart", suite::driftIsValidatedAndDrawnOnceBeforeTheStart)
        );
    }

    private static Topology pair() {
        return Topology.of(List.of(N1, N2), Link.bidirectional(N1, N2, 3));
    }

    private static SimulatedNetwork network(NodeBehavior first, NodeBehavior second) {
        var network = new SimulatedNetwork(pair(), id -> id.equals(N1) ? first : second);
        network.start();
        return network;
    }

    /** The true ticks at which {@code node}'s timers fired. */
    private static List<Long> fired(SimulatedNetwork network, NodeId node) {
        var ticks = new ArrayList<Long>();
        for (TraceEvent event : network.trace()) {
            if (event instanceof TraceEvent.TimerFired(SimTime time, NodeId at, String timer) && at.equals(node)) {
                ticks.add(time.ticks());
            }
        }
        return ticks;
    }

    private void exactClocksReadTrueTime() {
        var first = new Periodic(4);
        var network = network(first, new Periodic(0, context -> {}));
        network.runUntil(new SimTime(13), 100);
        assertEquals(List.of("tick@4", "tick@8", "tick@12"), first.log);
        assertEquals(List.of(4L, 8L, 12L), fired(network, N1));
        assertEquals(new SimTime(13), network.clockReading(N1));
        assertEquals(1000, network.clockRate(N1));
        assertEquals(1000, network.clockRate(N2));
    }

    private void aSlowClockReadsLessAndItsTimersFireLater() {
        // From t=10 n1's clock runs at half speed: reading 10 at t=10, then one tick every two.
        var first = new Periodic(4);
        var second = new Periodic(4);
        var network = new SimulatedNetwork(pair(), id -> id.equals(N1) ? first : second);
        network.scheduleClockRate(new SimTime(10), N1, 500);
        network.start();
        network.runUntil(new SimTime(31), 100);
        assertEquals(List.of("tick@4", "tick@8", "tick@12", "tick@16", "tick@20"), first.log);
        assertEquals(List.of(4L, 8L, 14L, 22L, 30L), fired(network, N1));
        assertEquals(new SimTime(20), network.clockReading(N1));
        assertEquals(500, network.clockRate(N1));
        // n2's clock is untouched.
        assertEquals(List.of(4L, 8L, 12L, 16L, 20L, 24L, 28L), fired(network, N2));
        assertEquals(new SimTime(31), network.clockReading(N2));
    }

    private void aFastClockFiresAtTheFirstTickItsReadingIsDue() {
        // At 1.5 times true time from t=10, the reading after t is 10 + floor(1.5 (t - 10)): the timer due
        // at 12 fires at t=12, when the reading is already 13; the next, due at 17, fires at t=15.
        var first = new Periodic(4);
        var network = new SimulatedNetwork(pair(), id -> id.equals(N1) ? first : new Periodic(0, context -> {}));
        network.scheduleClockRate(new SimTime(10), N1, 1500);
        network.start();
        network.runUntil(new SimTime(16), 100);
        assertEquals(List.of("tick@4", "tick@8", "tick@13", "tick@17"), first.log);
        assertEquals(List.of(4L, 8L, 12L, 15L), fired(network, N1));
        assertEquals(new SimTime(19), network.clockReading(N1));
    }

    private void aDueReadingAlreadyReachedIsDueNow() {
        // From t=10 the clock runs at half speed: it reads 10 + (t - 10) / 2, rounded down.
        var clock = new NodeClock();
        clock.setRate(10, 500);
        assertEquals(11L, clock.reading(12));
        assertEquals(18L, clock.tickAt(14, 12));
        // A reading already reached is due now, never at an earlier tick: 11 was reached at t=12, 5 before t=10.
        assertEquals(13L, clock.tickAt(11, 13));
        assertEquals(12L, clock.tickAt(5, 12));
        assertThrows(IllegalArgumentException.class, () -> clock.reading(9));
        assertThrows(IllegalArgumentException.class, () -> clock.tickAt(14, 9));
    }

    private void aPendingTimerKeepsItsDueReadingAcrossChanges() {
        // One timer of 20 started at t=0: half speed from t=10 (reading 10), exact again from t=20
        // (reading 15), so it fires at t=25. The firings scheduled before each change never arrive.
        var first = new Periodic(0, context -> context.startTimer("once", 20));
        var network = new SimulatedNetwork(pair(), id -> id.equals(N1) ? first : new Periodic(0, context -> {}));
        network.scheduleClockRate(new SimTime(10), N1, 500);
        network.scheduleClockRate(new SimTime(20), N1, 1000);
        network.start();
        network.runUntilIdle(100);
        assertEquals(List.of("once@20"), first.log);
        assertEquals(List.of(25L), fired(network, N1));
        // A cancelled timer is not brought back by a change.
        var cancelled = new Periodic(0, context -> {
            context.startTimer("gone", 20);
            context.cancelTimer("gone");
        });
        var quiet = new SimulatedNetwork(pair(), id -> id.equals(N1) ? cancelled : new Periodic(0, context -> {}));
        quiet.scheduleClockRate(new SimTime(5), N1, 2000);
        quiet.start();
        quiet.runUntilIdle(100);
        assertEquals(List.of(), cancelled.log);
    }

    private void clockFaultsAreTracedValidatedAndOutliveCrashes() {
        var first = new Periodic(4);
        var network = new SimulatedNetwork(pair(), id -> id.equals(N1) ? first : new Periodic(0, context -> {}));
        network.scheduleClockRate(new SimTime(10), N1, 500);
        network.scheduleClockRate(new SimTime(11), N1, 500);
        network.scheduleCrash(new SimTime(12), N1);
        network.scheduleRecover(new SimTime(20), N1);
        network.start();
        network.runUntil(new SimTime(21), 100);
        var faults = network.trace().stream().filter(TraceEvent.FaultEvent.class::isInstance).map(TraceFormat::line)
                .toList();
        // Setting the rate the clock already runs at is no fault.
        assertEquals(List.of("t=10 CLOCK n1 rate=500", "t=12 CRASH n1", "t=20 RECOVER n1"), faults);
        assertEquals(500, network.clockRate(N1));
        assertEquals(new SimTime(15), network.clockReading(N1));
        assertThrows(IllegalArgumentException.class, () -> network.scheduleClockRate(new SimTime(30), N1, 0));
        assertThrows(IllegalArgumentException.class, () -> network.scheduleClockRate(new SimTime(30), N1, 4001));
        assertThrows(IllegalArgumentException.class,
                () -> network.scheduleClockRate(new SimTime(30), new NodeId(9), 500));
        // A refused change leaves nothing behind: the run goes past its tick at the rate it had (the network checks a
        // rate before it schedules the change, not only when it records the control, ADR-0039).
        network.runUntil(new SimTime(31), 100);
        assertFalse(network.failed());
        assertEquals(500, network.clockRate(N1));
        assertThrows(IllegalArgumentException.class, () -> network.clockRate(new NodeId(9)));
        assertThrows(IllegalArgumentException.class, () -> new TraceEvent.ClockChanged(SimTime.ZERO, N1, 0));
        // A node cannot change a clock: it is scenario control.
        var holder = new ArrayList<SimulatedNetwork>();
        var meddling = new SimulatedNetwork(pair(),
                id -> new Periodic(0, context -> holder.get(0).scheduleClockRate(new SimTime(5), context.self(), 500)));
        holder.add(meddling);
        meddling.start();
        assertThrows(IllegalStateException.class, () -> meddling.runUntilIdle(10));
        assertTrue(meddling.failed());
    }

    private static NodeBehavior idle() {
        return new Periodic(0, context -> {});
    }

    private void seededDriftDrawsOneRatePerNamedClock() {
        // ADR-0029: at seed 0 and drift 300 each named clock draws once from 700..1300 on its own stream
        // (seed 0, domain 3, node): SplitMix64.stream(0, 3, 1).nextLong(601) = 58, so n1 runs at 700 + 58 = 758;
        // node 2 draws 13, so n2 runs at 713. The rates are traced at t=0, before anything else, in ascending
        // order whatever order the nodes are named in.
        // A timer of 20 fires at the first tick whose floored reading reaches 20: n1 at t=27
        // (floor(27 * 0.758) = 20, floor(26 * 0.758) = 19), then at reading 40 at t=53 (floor(53 * 0.758) = 40,
        // floor(52 * 0.758) = 39); n2 at t=29 (floor(29 * 0.713) = 20, floor(28 * 0.713) = 19) and t=57
        // (floor(57 * 0.713) = 40, floor(56 * 0.713) = 39).
        var first = new Periodic(20);
        var second = new Periodic(20);
        var network = new SimulatedNetwork(pair(), id -> id.equals(N1) ? first : second,
                new NetworkConditions(0, 0, 0, 300));
        network.driftClocks(List.of(N2, N1));
        network.start();
        network.runUntil(new SimTime(60), 100);
        assertEquals(List.of("t=0 CLOCK n1 rate=758", "t=0 CLOCK n2 rate=713"),
                network.trace().subList(0, 2).stream().map(TraceFormat::line).toList());
        assertEquals(List.of(27L, 53L), fired(network, N1));
        assertEquals(List.of(29L, 57L), fired(network, N2));
        assertEquals(List.of("tick@20", "tick@40"), first.log);
        assertEquals(List.of("tick@20", "tick@40"), second.log);
        // floor(60 * 0.758) = 45.
        assertEquals(new SimTime(45), network.clockReading(N1));
        assertEquals(713, network.clockRate(N2));
        // One draw per clock, counted with the others; the header names the drift.
        assertEquals(2L, network.draws());
        assertTrue(TraceFormat.header("x", pair(), network.conditions()).endsWith(" loss=0 drift=300"));
    }

    private void withoutDriftNothingIsDrawnAndOnlyNamedClocksDrift() {
        // Without drift nothing is drawn or traced, and the header is as before ADR-0029.
        var exact = new SimulatedNetwork(pair(), id -> idle(), new NetworkConditions(7, 0, 0));
        exact.driftClocks(List.of(N1, N2));
        assertEquals(List.of(), exact.trace());
        assertEquals(0L, exact.draws());
        assertEquals(1000, exact.clockRate(N1));
        assertTrue(TraceFormat.header("x", pair(), exact.conditions()).endsWith(" loss=0"));
        // Even without drift the call counts as the one allowed.
        assertThrows(IllegalStateException.class, () -> exact.driftClocks(List.of(N1)));
        // Only the named clocks drift: n2 stays exact and draws nothing.
        var one = new SimulatedNetwork(pair(), id -> idle(), new NetworkConditions(0, 0, 0, 300));
        one.driftClocks(List.of(N1));
        assertEquals(758, one.clockRate(N1));
        assertEquals(1000, one.clockRate(N2));
        assertEquals(1L, one.draws());
        // A rate drawn at exactly 1000 is no change and is not traced, but its draw counts: at seed 3 and drift 1
        // n1 draws 1000 and n2 999.
        var near = new SimulatedNetwork(pair(), id -> idle(), new NetworkConditions(3, 0, 0, 1));
        near.driftClocks(List.of(N1, N2));
        assertEquals(List.of("t=0 CLOCK n2 rate=999"), near.trace().stream().map(TraceFormat::line).toList());
        assertEquals(2L, near.draws());
        assertEquals(1000, near.clockRate(N1));
        assertEquals(999, near.clockRate(N2));
    }

    private void driftIsValidatedAndDrawnOnceBeforeTheStart() {
        assertThrows(IllegalArgumentException.class, () -> new NetworkConditions(0, 0, 0, -1));
        assertThrows(IllegalArgumentException.class, () -> new NetworkConditions(0, 0, 0, 1000));
        assertEquals(999, new NetworkConditions(0, 0, 0, 999).maxDriftPerMille());
        assertEquals(0, NetworkConditions.FIXED.maxDriftPerMille());
        assertEquals(new NetworkConditions(5, 1, 2, 0), new NetworkConditions(5, 1, 2));
        // Drift is not a link's: links still make no draws.
        assertTrue(new NetworkConditions(0, 0, 0, 300).isFixed());
        // Rates are drawn once, before the start.
        var twice = new SimulatedNetwork(pair(), id -> idle(), new NetworkConditions(0, 0, 0, 300));
        twice.driftClocks(List.of(N1));
        assertThrows(IllegalStateException.class, () -> twice.driftClocks(List.of(N2)));
        assertEquals(1000, twice.clockRate(N2));
        var late = new SimulatedNetwork(pair(), id -> idle(), new NetworkConditions(0, 0, 0, 300));
        late.start();
        assertThrows(IllegalStateException.class, () -> late.driftClocks(List.of(N1)));
        assertEquals(1000, late.clockRate(N1));
        // A call refused for an unknown node draws nothing and leaves the one call allowed.
        var unknown = new SimulatedNetwork(pair(), id -> idle(), new NetworkConditions(0, 0, 0, 300));
        assertThrows(IllegalArgumentException.class, () -> unknown.driftClocks(List.of(N1, new NodeId(9))));
        assertEquals(0L, unknown.draws());
        assertEquals(1000, unknown.clockRate(N1));
        unknown.driftClocks(List.of(N1));
        assertEquals(758, unknown.clockRate(N1));
    }
}
