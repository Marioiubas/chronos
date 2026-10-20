package chronos.consensus;

/**
 * Raft timing in ticks. Each election timeout is drawn uniformly from
 * {@code [electionTimeoutMin, electionTimeoutMax]}. Leader stability is a liveness
 * property: it assumes the heartbeat interval plus message latency stays below the
 * minimum timeout. Safety must not depend on these values.
 */
public record RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval) {
    public RaftConfig {
        if (heartbeatInterval < 1 || heartbeatInterval >= electionTimeoutMin
                || electionTimeoutMin > electionTimeoutMax) {
            throw new IllegalArgumentException(
                    "Require 1 <= heartbeatInterval < electionTimeoutMin <= electionTimeoutMax");
        }
    }
}
