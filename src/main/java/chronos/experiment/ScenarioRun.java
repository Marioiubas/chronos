package chronos.experiment;

import chronos.consensus.RaftCluster;
import java.util.Objects;

/** A finished run: the cluster at its last tick and the scheduler events it processed. */
public record ScenarioRun(RaftCluster cluster, long events) {
    public ScenarioRun {
        Objects.requireNonNull(cluster, "cluster");
        if (events < 0) {
            throw new IllegalArgumentException("Event counts are non-negative");
        }
    }
}
