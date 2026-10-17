package chronos.simulation;

import chronos.core.SimTime;
import java.util.ArrayList;
import java.util.List;
import org.junit.jupiter.api.Test;
import static org.junit.jupiter.api.Assertions.*;

class DeterministicSchedulerTest {
    @Test
    void ordersByTimeThenInsertionSequence() {
        var scheduler = new DeterministicScheduler();
        var trace = new ArrayList<String>();
        scheduler.scheduleAt(new SimTime(10), clock -> trace.add("10:first"));
        scheduler.scheduleAt(new SimTime(2), clock -> trace.add("2:earlier"));
        scheduler.scheduleAt(new SimTime(10), clock -> trace.add("10:second"));
        assertEquals(3, scheduler.runUntilIdle(3));
        assertEquals(List.of("2:earlier", "10:first", "10:second"), trace);
        assertEquals(new SimTime(10), scheduler.now());
        assertEquals(0, scheduler.pendingEvents());
    }

    @Test
    void emptyStepDoesNotAdvanceTime() {
        var scheduler = new DeterministicScheduler();
        assertFalse(scheduler.step());
        assertEquals(SimTime.ZERO, scheduler.now());
        assertEquals(0, scheduler.runUntilIdle(1));
    }

    @Test
    void stepExecutesExactlyOneEventAndExposesItsTime() {
        var scheduler = new DeterministicScheduler();
        var times = new ArrayList<SimTime>();
        scheduler.scheduleAt(new SimTime(4), clock -> times.add(clock.now()));
        scheduler.scheduleAt(new SimTime(6), clock -> times.add(clock.now()));
        assertTrue(scheduler.step());
        assertEquals(List.of(new SimTime(4)), times);
        assertEquals(1, scheduler.pendingEvents());
    }

    @Test
    void rejectsPastEventsWithoutChangingQueue() {
        var scheduler = new DeterministicScheduler();
        scheduler.scheduleAt(new SimTime(8), clock -> {});
        scheduler.step();
        assertThrows(IllegalArgumentException.class,
                () -> scheduler.scheduleAt(new SimTime(7), clock -> {}));
        assertEquals(new SimTime(8), scheduler.now());
        assertEquals(0, scheduler.pendingEvents());
    }

    @Test
    void nestedSameTickEventFollowsEventsAlreadyQueuedAtThatTick() {
        var scheduler = new DeterministicScheduler();
        var trace = new ArrayList<String>();
        scheduler.scheduleAt(SimTime.ZERO, clock -> {
            trace.add("parent");
            scheduler.scheduleAt(clock.now(), nested -> trace.add("child"));
        });
        scheduler.scheduleAt(SimTime.ZERO, clock -> trace.add("sibling"));
        scheduler.runUntilIdle(3);
        assertEquals(List.of("parent", "sibling", "child"), trace);
    }

    @Test
    void budgetStopsZeroTimeLoopsAndAllowsContinuation() {
        var scheduler = new DeterministicScheduler();
        SimulationAction repeat = new SimulationAction() {
            @Override
            public void execute(chronos.core.SimulationClock clock) {
                scheduler.scheduleAt(clock.now(), this);
            }
        };
        scheduler.scheduleAt(SimTime.ZERO, repeat);
        assertThrows(IllegalStateException.class, () -> scheduler.runUntilIdle(5));
        assertEquals(1, scheduler.pendingEvents());
        assertFalse(scheduler.failed());
        assertTrue(scheduler.step());
        assertEquals(SimTime.ZERO, scheduler.now());
    }

    @Test
    void actionFailurePropagatesAndFreezesFurtherMutation() {
        var scheduler = new DeterministicScheduler();
        var failure = new IllegalArgumentException("scenario failure");
        scheduler.scheduleAt(new SimTime(3), clock -> { throw failure; });
        scheduler.scheduleAt(new SimTime(5), clock -> {});
        assertSame(failure, assertThrows(IllegalArgumentException.class, scheduler::step));
        assertTrue(scheduler.failed());
        assertEquals(new SimTime(3), scheduler.now());
        assertEquals(1, scheduler.pendingEvents());
        assertThrows(IllegalStateException.class, scheduler::step);
        assertThrows(IllegalStateException.class, () -> scheduler.runUntilIdle(1));
        assertThrows(IllegalStateException.class,
                () -> scheduler.scheduleAt(new SimTime(6), clock -> {}));
    }

    @Test
    void recursiveStepIsRejected() {
        var scheduler = new DeterministicScheduler();
        scheduler.scheduleAt(SimTime.ZERO, clock -> scheduler.step());
        assertThrows(IllegalStateException.class, scheduler::step);
        assertTrue(scheduler.failed());
    }

    @Test
    void recursiveDrainIsRejected() {
        var scheduler = new DeterministicScheduler();
        scheduler.scheduleAt(SimTime.ZERO, clock -> scheduler.runUntilIdle(1));
        assertThrows(IllegalStateException.class, scheduler::step);
        assertTrue(scheduler.failed());
    }

    @Test
    void validatesArgumentsBeforeQueueMutation() {
        var scheduler = new DeterministicScheduler();
        assertThrows(NullPointerException.class, () -> scheduler.scheduleAt(null, clock -> {}));
        assertThrows(NullPointerException.class, () -> scheduler.scheduleAt(SimTime.ZERO, null));
        assertThrows(IllegalArgumentException.class, () -> scheduler.runUntilIdle(0));
        assertThrows(IllegalArgumentException.class, () -> scheduler.runUntilIdle(-1));
        assertEquals(0, scheduler.pendingEvents());
        assertEquals(SimTime.ZERO, scheduler.now());
    }

    @Test
    void deterministicScenarioProducesIdenticalTraces() {
        assertEquals(scenarioTrace(), scenarioTrace());
    }

    private List<String> scenarioTrace() {
        var scheduler = new DeterministicScheduler();
        var trace = new ArrayList<String>();
        for (long tick : new long[] {9, 1, 9, 2}) {
            scheduler.scheduleAt(new SimTime(tick), clock -> {
                trace.add(clock.now().ticks() + ":start");
                scheduler.scheduleAt(clock.now(), nested ->
                        trace.add(nested.now().ticks() + ":follow-up"));
            });
        }
        scheduler.runUntilIdle(8);
        return List.copyOf(trace);
    }
}
