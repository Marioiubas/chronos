package chronos.app;

import chronos.consensus.RaftConfig;
import chronos.experiment.ExperimentPlan;
import chronos.experiment.ExperimentRunner;
import chronos.experiment.Scenario;
import chronos.experiment.ScenarioRun;
import chronos.network.NetworkConditions;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.function.Function;

/**
 * The scenarios experiments can name (ADR-0011): the Raft demos, each also with PreVote as
 * {@code NAME-prevote} (ADR-0012), with CheckQuorum as {@code NAME-checkquorum} (ADR-0013), and
 * with both as {@code NAME-prevote-checkquorum}; and {@code script:PATH} for a lab script, whose
 * setup keeps its cluster and options but takes each run's seed and conditions.
 */
final class ScenarioCatalog {
    static final String SCRIPT_PREFIX = "script:";

    private ScenarioCatalog() {}

    /** A scenario made from a name and a function, so each demo needs no class of its own. */
    record Named(String name, Function<NetworkConditions, ScenarioRun> body) implements Scenario {
        Named {
            Objects.requireNonNull(name, "name");
            Objects.requireNonNull(body, "body");
        }

        @Override
        public ScenarioRun run(NetworkConditions conditions) {
            return body.apply(conditions);
        }
    }

    /** The demos' four configurations: neither option, PreVote, CheckQuorum, and both. */
    static final List<RaftConfig> CONFIGS = List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true),
            RaftScenario.CONFIG.withCheckQuorum(true), RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true));

    /** The built-in demos by the names plans use, all five in each of {@link #CONFIGS}, in that order. */
    static List<Scenario> demos() {
        var demos = new ArrayList<Scenario>();
        for (RaftConfig config : CONFIGS) {
            demos.add(new Named(RaftReport.name("raft", config), conditions -> {
                var run = RaftScenario.run(config, conditions);
                return new ScenarioRun(run.cluster(), run.events());
            }));
            demos.add(new Named(RaftReport.name("replicate", config), conditions -> {
                var run = ReplicationScenario.run(config, conditions);
                return new ScenarioRun(run.cluster(), run.events());
            }));
            demos.add(partition(PartitionScenario.Placement.MINORITY_LEADER, config));
            demos.add(partition(PartitionScenario.Placement.MAJORITY_LEADER, config));
            demos.add(new Named(RaftReport.name("stale-leader", config), conditions -> {
                var run = StaleLeaderScenario.run(config, conditions);
                return new ScenarioRun(run.cluster(), run.events());
            }));
        }
        return List.copyOf(demos);
    }

    /** A lab script replayed with each run's seed and conditions instead of its own; it keeps its PreVote and CheckQuorum settings. */
    static Scenario script(String name, LabScript script) {
        return new Named(name, conditions -> {
            var replay = new LabScript(script.setup().with(conditions), script.actions(), script.end());
            LabSession session = LabSession.replay(replay);
            return new ScenarioRun(session.cluster(), session.events());
        });
    }

    /**
     * A runner for the plan: the demos, plus every {@code script:PATH} it names, read
     * relative to the plan's directory. Unknown names fail here, before anything runs.
     */
    static ExperimentRunner runnerFor(ExperimentPlan plan, Path planDirectory) {
        var scenarios = new ArrayList<Scenario>(demos());
        for (String name : plan.scenarios()) {
            if (name.startsWith(SCRIPT_PREFIX)) {
                String file = planDirectory.resolve(name.substring(SCRIPT_PREFIX.length())).toString();
                scenarios.add(script(name, LabCommands.read(file)));
            }
        }
        var runner = new ExperimentRunner(scenarios);
        runner.requireKnown(plan);
        return runner;
    }

    private static Scenario partition(PartitionScenario.Placement placement, RaftConfig config) {
        return new Named(RaftReport.name("partition-" + placement.label(), config), conditions -> {
            var run = PartitionScenario.run(placement, config, conditions);
            return new ScenarioRun(run.cluster(), run.events());
        });
    }
}
