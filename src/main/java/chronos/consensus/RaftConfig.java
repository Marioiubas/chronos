package chronos.consensus;

/**
 * Raft timing in ticks, and two opt-in rules. Each election timeout is drawn uniformly
 * from {@code [electionTimeoutMin, electionTimeoutMax]}. Leader stability is a liveness
 * property: it assumes the heartbeat interval plus message latency stays below the
 * minimum timeout. Safety must not depend on these values.
 *
 * <p>With {@code preVote}, a node whose election timer fires first asks whether a
 * majority would vote for it, and raises its term only if so (ADR-0012). With
 * {@code checkQuorum}, a leader that hears from no majority within
 * {@code electionTimeoutMin} steps down in its term (ADR-0013). With a positive
 * {@code snapshotThreshold}, a server compacts its log into a snapshot once it has applied that
 * many entries since its last one (ADR-0020); 0 never compacts. With {@code voteLease}, a server
 * that heard from a leader within {@code electionTimeoutMin} refuses a {@code RequestVote} in its
 * own term, unless a leadership transfer started the election (ADR-0021; Ongaro 2014, §4.2.3).
 */
public record RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval,
        boolean preVote, boolean checkQuorum, int snapshotThreshold, boolean voteLease) {
    public RaftConfig {
        if (heartbeatInterval < 1 || heartbeatInterval >= electionTimeoutMin
                || electionTimeoutMin > electionTimeoutMax) {
            throw new IllegalArgumentException(
                    "Require 1 <= heartbeatInterval < electionTimeoutMin <= electionTimeoutMax");
        }
        if (snapshotThreshold < 0) {
            throw new IllegalArgumentException("The snapshot threshold is 0 (never) or a number of entries");
        }
    }

    /** Timing, options, and snapshots, without the vote lease. */
    public RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval,
            boolean preVote, boolean checkQuorum, int snapshotThreshold) {
        this(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum, snapshotThreshold, false);
    }

    /** Timing and options, without snapshots. */
    public RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval,
            boolean preVote, boolean checkQuorum) {
        this(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum, 0);
    }

    /** Timing with neither PreVote nor CheckQuorum, and without snapshots. */
    public RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval) {
        this(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, false, false);
    }

    /** The same configuration with PreVote switched on or off. */
    public RaftConfig withPreVote(boolean enabled) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, enabled, checkQuorum,
                snapshotThreshold, voteLease);
    }

    /** The same configuration with CheckQuorum switched on or off. */
    public RaftConfig withCheckQuorum(boolean enabled) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, enabled,
                snapshotThreshold, voteLease);
    }

    /** The same configuration with another snapshot threshold; 0 never compacts. */
    public RaftConfig withSnapshotThreshold(int entries) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum, entries,
                voteLease);
    }

    /** The same configuration with the vote lease switched on or off. */
    public RaftConfig withVoteLease(boolean enabled) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum,
                snapshotThreshold, enabled);
    }
}
