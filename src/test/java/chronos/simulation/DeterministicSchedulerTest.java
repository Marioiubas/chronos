package chronos.simulation;

import chronos.core.SimTime;
import java.util.ArrayList;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class DeterministicSchedulerTest {
    public static List<TestCase> cases() {
        var suite = new DeterministicSchedulerTest();
        return List.of(
                new TestCase("DeterministicSchedulerTest.ordersByTimeThenInsertionSequence", suite::ordersByTimeThenInsertionSequence),
                new TestCase("DeterministicSchedulerTest.emptyStepDoesNotAdvanceTime", suite::emptyStepDoesNotAdvanceTime),
                new TestCase("DeterministicSchedulerTest.stepExecutesExactlyOneEventAndExposesItsTime", suite::stepExecutesExactlyOneEventAndExposesItsTime),
                new TestCase("DeterministicSchedulerTest.rejectsPastEventsWithoutChangingQueue", suite::rejectsPastEventsWithoutChangingQueue),
                new TestCase("DeterministicSchedulerTest.nestedSameTickEventFollowsEventsAlreadyQueuedAtThatTick", suite::nestedSameTickEventFollowsEventsAlreadyQueuedAtThatTick),
                new TestCase("DeterministicSchedulerTest.budgetStopsZeroTimeLoopsAndAllowsContinuation", suite::budgetStopsZeroTimeLoopsAndAllowsContinuation),
                new TestCase("DeterministicSchedulerTest.budgetExecutesExactlyMaxEventsBeforeStopping", suite::budgetExecutesExactlyMaxEventsBeforeStopping),
                new TestCase("DeterministicSchedulerTest.actionFailurePropagatesAndFreezesFurtherMutation", suite::actionFailurePropagatesAndFreezesFurtherMutation),
                new TestCase("DeterministicSchedulerTest.undeclaredCheckedFailureAlsoFreezes", suite::undeclaredCheckedFailureAlsoFreezes),
                new TestCase("DeterministicSchedulerTest.recursiveStepIsRejected", suite::recursiveStepIsRejected),
                new TestCase("DeterministicSchedulerTest.recursiveDrainIsRejected", suite::recursiveDrainIsRejected),
                new TestCase("DeterministicSchedulerTest.validatesArgumentsBeforeQueueMutation", suite::validatesArgumentsBeforeQueueMutation),
                new TestCase("DeterministicSchedulerTest.deterministicScenarioProducesIdenticalTraces", suite::deterministicScenarioProducesIdenticalTraces),
                new TestCase("DeterministicSchedulerTest.runUntilStopsAtHorizonAndAdvancesClock", suite::runUntilStopsAtHorizonAndAdvancesClock),
                new TestCase("DeterministicSchedulerTest.runUntilRejectsPastHorizonAndKeepsBudgetRule", suite::runUntilRejectsPastHorizonAndKeepsBudgetRule)
        );
    }

    private void runUntilStopsAtHorizonAndAdvancesClock() {
        var scheduler = new DeterministicScheduler();
        var trace = new ArrayList<Long>();
        for (long tick : new long[] {3, 5, 5, 8}) {
            scheduler.scheduleAt(new SimTime(tick), clock -> trace.add(clock.now().ticks()));
        }
        assertEquals(3, scheduler.runUntil(new SimTime(5), 10));
        assertEquals(List.of(3L, 5L, 5L), trace);
        assertEquals(new SimTime(5), scheduler.now());
        assertEquals(1, scheduler.pendingEvents());
        assertEquals(0, scheduler.runUntil(new SimTime(7), 10));
        assertEquals(new SimTime(7), scheduler.now());
        assertThrows(IllegalArgumentException.class,
                () -> scheduler.scheduleAt(new SimTime(6), clock -> {}));
        assertEquals(1, scheduler.runUntil(new SimTime(8), 10));
        assertEquals(List.of(3L, 5L, 5L, 8L), trace);
    }

    private void runUntilRejectsPastHorizonAndKeepsBudgetRule() {
        var scheduler = new DeterministicScheduler();
        for (long tick : new long[] {1, 2, 3}) {
            scheduler.scheduleAt(new SimTime(tick), clock -> {});
        }
        assertThrows(IllegalStateException.class, () -> scheduler.runUntil(new SimTime(3), 2));
        assertEquals(new SimTime(2), scheduler.now());
        assertEquals(1, scheduler.pendingEvents());
        assertThrows(IllegalArgumentException.class, () -> scheduler.runUntil(new SimTime(1), 5));
        assertThrows(IllegalArgumentException.class, () -> scheduler.runUntil(new SimTime(9), 0));
        assertThrows(NullPointerException.class, () -> scheduler.runUntil(null, 5));
        assertEquals(1, scheduler.runUntil(new SimTime(3), 1));
    }

    private void ordersByTimeThenInsertionSequence() {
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

    private void emptyStepDoesNotAdvanceTime() {
        var scheduler = new DeterministicScheduler();
        assertFalse(scheduler.step());
        assertEquals(SimTime.ZERO, scheduler.now());
        assertEquals(0, scheduler.runUntilIdle(1));
    }

    private void stepExecutesExactlyOneEventAndExposesItsTime() {
        var scheduler = new DeterministicScheduler();
        var times = new ArrayList<SimTime>();
        scheduler.scheduleAt(new SimTime(4), clock -> times.add(clock.now()));
        scheduler.scheduleAt(new SimTime(6), clock -> times.add(clock.now()));
        assertTrue(scheduler.step());
        assertEquals(List.of(new SimTime(4)), times);
        assertEquals(1, scheduler.pendingEvents());
    }

    private void rejectsPastEventsWithoutChangingQueue() {
        var scheduler = new DeterministicScheduler();
        scheduler.scheduleAt(new SimTime(8), clock -> {});
        scheduler.step();
        assertThrows(IllegalArgumentException.class,
                () -> scheduler.scheduleAt(new SimTime(7), clock -> {}));
        assertEquals(new SimTime(8), scheduler.now());
        assertEquals(0, scheduler.pendingEvents());
    }

    private void nestedSameTickEventFollowsEventsAlreadyQueuedAtThatTick() {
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

    private void budgetStopsZeroTimeLoopsAndAllowsContinuation() {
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

    private void budgetExecutesExactlyMaxEventsBeforeStopping() {
        var scheduler = new DeterministicScheduler();
        var times = new ArrayList<SimTime>();
        for (long tick : new long[] {1, 2, 3}) {
            scheduler.scheduleAt(new SimTime(tick), clock -> times.add(clock.now()));
        }
        assertThrows(IllegalStateException.class, () -> scheduler.runUntilIdle(2));
        assertEquals(List.of(new SimTime(1), new SimTime(2)), times);
        assertEquals(new SimTime(2), scheduler.now());
        assertEquals(1, scheduler.pendingEvents());
        assertFalse(scheduler.failed());
        assertEquals(1, scheduler.runUntilIdle(1));
        assertEquals(List.of(new SimTime(1), new SimTime(2), new SimTime(3)), times);
    }

    private void actionFailurePropagatesAndFreezesFurtherMutation() {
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

    private void undeclaredCheckedFailureAlsoFreezes() {
        var scheduler = new DeterministicScheduler();
        var failure = new Exception("checked scenario failure");
        scheduler.scheduleAt(new SimTime(3), clock -> throwUndeclared(failure));
        scheduler.scheduleAt(new SimTime(5), clock -> {});
        assertSame(failure, assertThrows(Exception.class, scheduler::step));
        assertTrue(scheduler.failed());
        assertEquals(new SimTime(3), scheduler.now());
        assertEquals(1, scheduler.pendingEvents());
        assertThrows(IllegalStateException.class, scheduler::step);
    }

    /**
     * The JVM does not enforce checked-exception declarations; generic rethrows,
     * reflection, and other JVM languages can throw them through any interface.
     */
    @SuppressWarnings("unchecked")
    private static <T extends Throwable> void throwUndeclared(Throwable failure) throws T {
        throw (T) failure;
    }

    private void recursiveStepIsRejected() {
        var scheduler = new DeterministicScheduler();
        scheduler.scheduleAt(SimTime.ZERO, clock -> scheduler.step());
        assertThrows(IllegalStateException.class, scheduler::step);
        assertTrue(scheduler.failed());
    }

    private void recursiveDrainIsRejected() {
        var scheduler = new DeterministicScheduler();
        scheduler.scheduleAt(SimTime.ZERO, clock -> scheduler.runUntilIdle(1));
        assertThrows(IllegalStateException.class, scheduler::step);
        assertTrue(scheduler.failed());
    }

    private void validatesArgumentsBeforeQueueMutation() {
        var scheduler = new DeterministicScheduler();
        assertThrows(NullPointerException.class, () -> scheduler.scheduleAt(null, clock -> {}));
        assertThrows(NullPointerException.class, () -> scheduler.scheduleAt(SimTime.ZERO, null));
        assertThrows(IllegalArgumentException.class, () -> scheduler.runUntilIdle(0));
        assertThrows(IllegalArgumentException.class, () -> scheduler.runUntilIdle(-1));
        assertEquals(0, scheduler.pendingEvents());
        assertEquals(SimTime.ZERO, scheduler.now());
    }

    private void deterministicScenarioProducesIdenticalTraces() {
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
