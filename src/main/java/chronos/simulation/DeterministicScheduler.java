package chronos.simulation;

import chronos.core.SimTime;
import chronos.core.SimulationClock;
import java.util.Comparator;
import java.util.Objects;
import java.util.PriorityQueue;

/**
 * Single-threaded discrete-event scheduler ordered by (time, insertion sequence).
 * The queue owns logical time. Callbacks may schedule more events, including at
 * the current tick, but may not recursively advance the scheduler.
 *
 * <p>If an action throws anything, including a checked exception it did not
 * declare, the event stays consumed, the original failure propagates unchanged,
 * and the scheduler permanently rejects scheduling and advancement.
 *
 * <p>Determinism requires deterministic callers/actions and insertion order.
 * This class is not thread-safe. Actions are not serializable replay records.
 */
public final class DeterministicScheduler implements SimulationClock {
    private static final Comparator<ScheduledEvent> ORDER =
            Comparator.comparing(ScheduledEvent::time)
                    .thenComparingLong(ScheduledEvent::sequence);

    private final PriorityQueue<ScheduledEvent> events = new PriorityQueue<>(ORDER);
    private SimTime now = SimTime.ZERO;
    private long nextSequence;
    private boolean advancing;
    private boolean failed;

    @Override
    public SimTime now() {
        return now;
    }

    public int pendingEvents() {
        return events.size();
    }

    /** True after an action failure; a failed scheduler cannot be resumed. */
    public boolean failed() {
        return failed;
    }

    /** Schedule at an absolute tick; the current tick is allowed, the past is not. */
    public void scheduleAt(SimTime time, SimulationAction action) {
        requireHealthy();
        Objects.requireNonNull(time, "time");
        Objects.requireNonNull(action, "action");
        if (time.compareTo(now) < 0) {
            throw new IllegalArgumentException("Cannot schedule in the past");
        }
        long sequence = nextSequence;
        nextSequence = Math.incrementExact(nextSequence);
        events.add(new ScheduledEvent(time, sequence, action));
    }

    /** Execute one event; an empty queue leaves time unchanged and returns false. */
    public boolean step() {
        requireCanAdvance();
        advancing = true;
        try {
            return executeNext();
        } finally {
            advancing = false;
        }
    }

    /**
     * Drain the queue, stopping before event maxEvents + 1 if the budget is spent.
     * Budget exhaustion preserves pending events and permits a later continuation.
     */
    public long runUntilIdle(long maxEvents) {
        return drain(null, maxEvents);
    }

    /**
     * Run every event at or before {@code horizon} under the same budget rule as
     * {@link #runUntilIdle}, keep later events queued, then advance the clock to the
     * horizon. For runs that never go idle, such as a cluster exchanging heartbeats.
     */
    public long runUntil(SimTime horizon, long maxEvents) {
        Objects.requireNonNull(horizon, "horizon");
        if (horizon.compareTo(now) < 0) {
            throw new IllegalArgumentException("Horizon is in the past");
        }
        long processed = drain(horizon, maxEvents);
        now = horizon;
        return processed;
    }

    /** Executes events in order, up to {@code limit} if it is non-null, within the budget. */
    private long drain(SimTime limit, long maxEvents) {
        if (maxEvents <= 0) {
            throw new IllegalArgumentException("Event budget must be positive");
        }
        requireCanAdvance();
        advancing = true;
        try {
            long processed = 0;
            while (!events.isEmpty() && (limit == null || events.peek().time().compareTo(limit) <= 0)) {
                if (processed == maxEvents) {
                    throw new IllegalStateException("Event budget exhausted; events remain");
                }
                executeNext();
                processed++;
            }
            return processed;
        } finally {
            advancing = false;
        }
    }

    private boolean executeNext() {
        ScheduledEvent event = events.poll();
        if (event == null) {
            return false;
        }
        now = event.time();
        try {
            event.action().execute(this);
        } catch (Throwable failure) {
            // Partial callback mutations cannot be rolled back safely. Catching
            // Throwable also covers checked exceptions the compiler never saw;
            // precise rethrow lets this method still declare no checked exceptions.
            failed = true;
            throw failure;
        }
        return true;
    }

    private void requireHealthy() {
        if (failed) {
            throw new IllegalStateException("Scheduler failed; create a fresh simulation");
        }
    }

    private void requireCanAdvance() {
        requireHealthy();
        if (advancing) {
            throw new IllegalStateException("Recursive scheduler advancement is forbidden");
        }
    }

    private record ScheduledEvent(SimTime time, long sequence, SimulationAction action) {}
}
