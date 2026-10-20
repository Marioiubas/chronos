package chronos.app;

import chronos.core.SimTime;
import chronos.simulation.DeterministicScheduler;

/** Headless entry point: the v0.2 five-node flood trace (default) or the v0.1 ordering demo. */
public final class ChronosApplication {
    private ChronosApplication() {}

    public static void main(String[] args) {
        if (args.length > 1) {
            usage();
            return;
        }
        switch (args.length == 0 ? "flood" : args[0]) {
            case "flood" -> FloodScenario.render().forEach(System.out::println);
            case "ordering" -> orderingDemo();
            default -> usage();
        }
    }

    private static void orderingDemo() {
        var scheduler = new DeterministicScheduler();
        scheduler.scheduleAt(new SimTime(10), clock ->
                System.out.println("tick=" + clock.now().ticks() + " event=first-at-ten"));
        scheduler.scheduleAt(new SimTime(2), clock ->
                System.out.println("tick=" + clock.now().ticks() + " event=earlier"));
        scheduler.scheduleAt(new SimTime(10), clock ->
                System.out.println("tick=" + clock.now().ticks() + " event=second-at-ten"));
        scheduler.runUntilIdle(100);
    }

    private static void usage() {
        System.err.println("Usage: java -jar chronos.jar [flood|ordering]");
        System.exit(2);
    }
}
