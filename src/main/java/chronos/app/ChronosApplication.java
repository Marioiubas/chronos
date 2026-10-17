package chronos.app;

import chronos.core.SimTime;
import chronos.simulation.DeterministicScheduler;

/** Headless v0.1 ordering demonstration. No network or consensus is simulated. */
public final class ChronosApplication {
    private ChronosApplication() {}

    public static void main(String[] args) {
        var scheduler = new DeterministicScheduler();
        scheduler.scheduleAt(new SimTime(10), clock ->
                System.out.println("tick=" + clock.now().ticks() + " event=first-at-ten"));
        scheduler.scheduleAt(new SimTime(2), clock ->
                System.out.println("tick=" + clock.now().ticks() + " event=earlier"));
        scheduler.scheduleAt(new SimTime(10), clock ->
                System.out.println("tick=" + clock.now().ticks() + " event=second-at-ten"));
        scheduler.runUntilIdle(100);
    }
}
