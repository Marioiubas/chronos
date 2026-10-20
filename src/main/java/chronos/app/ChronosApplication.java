package chronos.app;

import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.simulation.DeterministicScheduler;
import java.util.List;

/**
 * Headless entry point. {@code flood} prints the five-node flood trace, {@code raft} the
 * five-node Raft election with a leader crash, {@code replicate} Raft replication with a
 * follower crash and recovery, and {@code partition minority-leader|majority-leader} a
 * 2/3 partition with commands on both sides (EXP-0002). These take {@code [seed=N]
 * [jitter=TICKS] [loss=PER_MILLE]} (all 0 by default). {@code ordering} prints the v0.1 demo.
 */
public final class ChronosApplication {
    private static final String USAGE = "Usage: java -jar chronos.jar "
            + "[flood|raft|replicate|partition minority-leader|majority-leader] "
            + "[seed=N] [jitter=TICKS] [loss=PER_MILLE] | ordering";

    private ChronosApplication() {}

    public static void main(String[] args) {
        String demo = args.length == 0 ? "flood" : args[0];
        List<String> options = args.length == 0 ? List.of() : List.of(args).subList(1, args.length);
        Runnable selected;
        try {
            selected = select(demo, options);
        } catch (IllegalArgumentException invalid) {
            System.err.println(invalid.getMessage());
            System.err.println(USAGE);
            System.exit(2);
            return;
        }
        selected.run();
    }

    /** Validates the command line before anything runs, so usage errors never mask run failures. */
    static Runnable select(String demo, List<String> options) {
        return switch (demo) {
            case "flood" -> {
                NetworkConditions conditions = conditions(options);
                yield () -> FloodScenario.render(conditions).forEach(System.out::println);
            }
            case "raft" -> {
                NetworkConditions conditions = conditions(options);
                yield () -> RaftScenario.render(conditions).forEach(System.out::println);
            }
            case "replicate" -> {
                NetworkConditions conditions = conditions(options);
                yield () -> ReplicationScenario.render(conditions).forEach(System.out::println);
            }
            case "partition" -> {
                if (options.isEmpty()) {
                    throw new IllegalArgumentException("The partition demo needs minority-leader or majority-leader");
                }
                PartitionScenario.Placement placement = PartitionScenario.Placement.parse(options.get(0));
                NetworkConditions conditions = conditions(options.subList(1, options.size()));
                yield () -> PartitionScenario.render(placement, conditions).forEach(System.out::println);
            }
            case "ordering" -> {
                if (!options.isEmpty()) {
                    throw new IllegalArgumentException("The ordering demo takes no options");
                }
                yield ChronosApplication::orderingDemo;
            }
            default -> throw new IllegalArgumentException("Unknown demo " + demo);
        };
    }

    /** Parses {@code key=value} options; unknown keys and malformed numbers are rejected. */
    static NetworkConditions conditions(List<String> options) {
        long seed = 0;
        long jitter = 0;
        int loss = 0;
        for (String option : options) {
            String[] parts = option.split("=", 2);
            if (parts.length != 2) {
                throw new IllegalArgumentException("Expected key=value but got " + option);
            }
            switch (parts[0]) {
                case "seed" -> seed = Long.parseLong(parts[1]);
                case "jitter" -> jitter = Long.parseLong(parts[1]);
                case "loss" -> loss = Integer.parseInt(parts[1]);
                default -> throw new IllegalArgumentException("Unknown option " + parts[0]);
            }
        }
        return new NetworkConditions(seed, jitter, loss);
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
}
