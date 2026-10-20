package chronos.experiment;

import chronos.consensus.ClientCommand;
import chronos.core.SimTime;
import chronos.experiment.ExperimentPlan.Variation;
import chronos.network.NetworkConditions;
import java.util.ArrayList;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class ExperimentRunnerTest {
    /** Runs the default cluster to t=100, optionally sending x=1 to the leader at t=50. */
    private record Quiet(String name, boolean command, int[] calls) implements Scenario {
        @Override
        public ScenarioRun run(NetworkConditions conditions) {
            calls[0]++;
            var cluster = RunMetricsTest.cluster(conditions);
            long events = cluster.network().runUntil(new SimTime(50), 100_000);
            if (command) {
                cluster.currentLeader().ifPresent(leader ->
                        cluster.network().scheduleInput(new SimTime(50), leader, new ClientCommand("x=1")));
            }
            events += cluster.network().runUntil(new SimTime(100), 100_000);
            return new ScenarioRun(cluster, events);
        }
    }

    public static List<TestCase> cases() {
        var suite = new ExperimentRunnerTest();
        return List.of(
                new TestCase("ExperimentRunnerTest.oneRowPerRunInPlanOrder", suite::oneRowPerRunInPlanOrder),
                new TestCase("ExperimentRunnerTest.runsAreIndependentAndRepeatable", suite::runsAreIndependentAndRepeatable),
                new TestCase("ExperimentRunnerTest.unknownScenariosFailBeforeAnythingRuns", suite::unknownScenariosFailBeforeAnythingRuns),
                new TestCase("ExperimentRunnerTest.summaryHasOneRowPerScenarioAndConditions", suite::summaryHasOneRowPerScenarioAndConditions),
                new TestCase("ExperimentRunnerTest.missingValuesAreEmptyCellsNotZeros", suite::missingValuesAreEmptyCellsNotZeros)
        );
    }

    private static ExperimentRunner runner(int[] calls) {
        return new ExperimentRunner(List.of(new Quiet("quiet", false, calls), new Quiet("command", true, calls)));
    }

    private static ExperimentPlan plan(List<String> scenarios, List<Long> seeds) {
        return new ExperimentPlan("p", scenarios, seeds, List.of(new Variation(0, 0), new Variation(2, 50)), List.of());
    }

    private void oneRowPerRunInPlanOrder() {
        int[] calls = {0};
        var table = runner(calls).run(plan(List.of("command", "quiet"), List.of(1L, 2L)));
        assertEquals(8, calls[0]);
        var columns = new ArrayList<>(ExperimentRunner.RUN_COLUMNS);
        for (Metric metric : Metric.values()) {
            columns.add(metric.column());
        }
        assertEquals(columns, table.columns());
        assertEquals(List.of("command", "command", "command", "command", "quiet", "quiet", "quiet", "quiet"),
                table.column("scenario"));
        assertEquals(List.of("1", "2", "1", "2", "1", "2", "1", "2"), table.column("seed"));
        assertEquals(List.of("0", "0", "50", "50", "0", "0", "50", "50"), table.column("loss"));
        assertEquals(List.of("1", "1", "1", "1", "0", "0", "0", "0"), table.column("commands"));
        assertEquals(List.of("0", "0", "0", "0", "0", "0", "0", "0"), table.column("violations"));
        assertEquals(List.of("command", "quiet"), runner(calls).scenarioNames());
    }

    private void runsAreIndependentAndRepeatable() {
        int[] calls = {0};
        var full = runner(calls).run(plan(List.of("command", "quiet"), List.of(1L, 2L, 3L)));
        assertEquals(full, runner(calls).run(plan(List.of("command", "quiet"), List.of(1L, 2L, 3L))));
        // The row of (quiet, seed 3, jitter 2, loss 50) is the same when it is the plan's only seed.
        var alone = runner(calls).run(plan(List.of("quiet"), List.of(3L)));
        assertEquals(full.rows().get(full.rows().size() - 1), alone.rows().get(1));
    }

    private void unknownScenariosFailBeforeAnythingRuns() {
        int[] calls = {0};
        var runner = runner(calls);
        assertThrows(IllegalArgumentException.class, () -> runner.run(plan(List.of("quiet", "missing"), List.of(1L))));
        assertEquals(0, calls[0]);
        assertThrows(IllegalArgumentException.class,
                () -> new ExperimentRunner(List.of(new Quiet("a", false, calls), new Quiet("a", true, calls))));
    }

    private void summaryHasOneRowPerScenarioAndConditions() {
        int[] calls = {0};
        var summary = ExperimentRunner.summarize(runner(calls).run(plan(List.of("command", "quiet"), List.of(1L, 2L, 3L))));
        assertEquals(4, summary.rows().size());
        assertEquals(List.of("3", "3", "3", "3"), summary.column("runs"));
        assertEquals(List.of("command", "command", "quiet", "quiet"), summary.column("scenario"));
        assertEquals(List.of("1.00", "1.00", "0.00", "0.00"), summary.column("commands_mean"));
        assertEquals(List.of("0", "50", "0", "50"), summary.column("loss"));
    }

    private void missingValuesAreEmptyCellsNotZeros() {
        // Stopped at t=10, before any election timeout: no leader was ever observed.
        Scenario early = new Scenario() {
            @Override
            public String name() {
                return "early";
            }

            @Override
            public ScenarioRun run(NetworkConditions conditions) {
                var cluster = RunMetricsTest.cluster(conditions);
                return new ScenarioRun(cluster, cluster.network().runUntil(new SimTime(10), 100_000));
            }
        };
        var table = new ExperimentRunner(List.of(early)).run(plan(List.of("early"), List.of(1L)));
        assertEquals(List.of("", ""), table.column("first_leader_tick"));
        var summary = ExperimentRunner.summarize(table);
        assertEquals(List.of("0", "0"), summary.column("first_leader_tick_n"));
        assertEquals(List.of("", ""), summary.column("first_leader_tick_mean"));
    }
}
