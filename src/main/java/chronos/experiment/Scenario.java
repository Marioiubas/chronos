package chronos.experiment;

import chronos.network.NetworkConditions;

/**
 * Something an experiment can run once per seed, set of conditions, and cluster (ADR-0011,
 * ADR-0015). The application implements it for its demos and for lab scripts; the runner
 * only needs a name, the scenario's own cluster, the smallest cluster it makes sense on,
 * and a finished run. Each call must start from scratch: runs are independent.
 */
public interface Scenario {
    /** The name plans use, for example {@code partition-minority-leader}. */
    String name();

    /** The cluster this scenario runs on when a plan has no {@code cluster} lines. */
    ClusterShape shape();

    /** The fewest nodes this scenario's schedule makes sense on, for example 5 for a two-node minority. */
    int minimumNodes();

    /**
     * Runs to the scenario's end on {@code shape}'s nodes and timing, under {@code conditions}
     * (which carry the seed). Fails if the shape has fewer than {@link #minimumNodes()} nodes.
     */
    ScenarioRun run(NetworkConditions conditions, ClusterShape shape);
}
