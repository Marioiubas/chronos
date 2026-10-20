package chronos.experiment;

import chronos.network.NetworkConditions;

/**
 * Something an experiment can run once per seed and set of conditions (ADR-0011). The
 * application implements it for its demos and for lab scripts; the runner only needs a
 * name and a finished run. Each call must start from scratch: runs are independent.
 */
public interface Scenario {
    /** The name plans use, for example {@code partition-minority-leader}. */
    String name();

    /** Runs to the scenario's end under {@code conditions} (which carry the seed). */
    ScenarioRun run(NetworkConditions conditions);
}
