package chronos.consensus;

/**
 * Raft timing in ticks, and two opt-in rules. Each election timeout is drawn uniformly
 * from {@code [electionTimeoutMin, electionTimeoutMax]}. Leader stability is a liveness
 * property: it assumes the heartbeat interval plus message latency stays below the
 * minimum timeout; on servers in regions, the largest link latency (ADR-0035). Safety must not depend on these
 * values.
 *
 * <p>With {@code preVote}, a node whose election timer fires first asks whether a
 * majority would vote for it, and raises its term only if so (ADR-0012). With
 * {@code checkQuorum}, a leader that hears from no majority within
 * {@code electionTimeoutMin} steps down in its term (ADR-0013). With a positive
 * {@code snapshotThreshold}, a server compacts its log into a snapshot once it has applied that
 * many entries since its last one (ADR-0020); 0 never compacts. With {@code voteLease}, a server
 * that heard from a leader within {@code electionTimeoutMin} refuses a {@code RequestVote} in its
 * own term, unless a leadership transfer started the election (ADR-0021; Ongaro 2014, §4.2.3).
 * With a positive {@code sessionTimeout}, a leader stamps each entry it appends with its tick, and
 * a registered client's session expires once the log's time passes its last activity by more than
 * that many ticks (ADR-0023; Ongaro 2014, §6.3); 0 never expires a session. With a positive
 * {@code leaseBound}, the assumed bound on clock drift in parts per thousand (at least 1000), a
 * leader holds a lease of {@code electionTimeoutMin * 1000 / leaseBound} of its own ticks from
 * the start of the latest heartbeat round a majority echoed, and answers {@link ReadMode#LEASE}
 * queries under it without a round (ADR-0024; Ongaro 2014, §6.4.1); it needs the vote lease or
 * PreVote, without which servers that hear from the leader could elect another at once. With a
 * lease bound every server refuses a {@code RequestVote} while it hears from a leader, as under the
 * vote lease, and a server that recovers grants no vote or pre-vote for a minimum election timeout
 * (ADR-0024, corrected in v1.18). 0 means no lease. With {@code batchReads}, a leader keeps one
 * probe round outstanding; reads it serves meanwhile wait for the next round (ADR-0027; Ongaro
 * 2014, §6.4). With a positive {@code maxSessions}, at most that many registered client sessions
 * are open at once: a registration that would open one more first evicts the least recently used
 * (ADR-0030; Ongaro 2014, §6.3); 0 sets no bound. With a positive {@code snapshotChunk}, a leader sends
 * a snapshot in chunks of at most that many records, one at a time, each after the follower acknowledged
 * the one before; 0 sends it whole (ADR-0034; Ongaro 2014, Figure 5.3). With {@code snapshotAnchor}, a leader
 * sends a follower whose next entry its snapshot replaced an AppendEntries anchored at the snapshot instead,
 * when it already sent that follower the snapshot's last entry in its term, has had no refusal from it since,
 * and heard from it within {@code electionTimeoutMin} (ADR-0034).
 *
 * <p>With a positive {@code diskDelay} (ADR-0038; Ongaro 2014, §3.8 and Figure 3.1), a server's writes to stable
 * storage (its term and vote, log entries, truncations, and snapshots) reach the disk only when a sync completes,
 * {@code diskDelay} of its own ticks after its first write since the last one, and a crash loses every write not yet
 * synced. Unless {@code persistLater}, the server sends nothing while it has unsynced writes (Figure 3.1: "Updated on
 * stable storage before responding to RPCs"), and a leader counts itself toward a commit only for entries it has
 * synced (§10.2.1). With {@code persistLater} it answers at once, before its writes are stable, as a server that
 * skips the rule or a disk that acknowledges a sync it has not done would. With {@code tornWrites} a crash keeps a
 * prefix of the unsynced writes, of a length drawn from the server's own disk stream, instead of none. 0, the
 * default, makes every write durable at once, as before; the other two need a disk.
 */
public record RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval,
        boolean preVote, boolean checkQuorum, int snapshotThreshold, boolean voteLease, long sessionTimeout,
        int leaseBound, boolean batchReads, int maxSessions, int snapshotChunk, boolean snapshotAnchor, int diskDelay,
        boolean persistLater, boolean tornWrites) {
    public RaftConfig {
        if (heartbeatInterval < 1 || heartbeatInterval >= electionTimeoutMin
                || electionTimeoutMin > electionTimeoutMax) {
            throw new IllegalArgumentException(
                    "Require 1 <= heartbeatInterval < electionTimeoutMin <= electionTimeoutMax");
        }
        if (snapshotThreshold < 0) {
            throw new IllegalArgumentException("The snapshot threshold is 0 (never) or a number of entries");
        }
        if (sessionTimeout < 0) {
            throw new IllegalArgumentException("The session timeout is 0 (never) or a number of ticks");
        }
        if (leaseBound != 0 && leaseBound < 1000) {
            throw new IllegalArgumentException("The lease bound is 0 (no lease) or at least 1000 per thousand, not "
                    + leaseBound);
        }
        if (leaseBound != 0 && !voteLease && !preVote) {
            throw new IllegalArgumentException("A lease needs the vote lease or PreVote (ADR-0024)");
        }
        if (maxSessions < 0) {
            throw new IllegalArgumentException("The bound on open sessions is 0 (none) or a number of sessions, not "
                    + maxSessions);
        }
        if (snapshotChunk < 0) {
            throw new IllegalArgumentException("A snapshot chunk is 0 (whole snapshots) or a number of records, not "
                    + snapshotChunk);
        }
        if (diskDelay < 0) {
            throw new IllegalArgumentException("A disk delay is 0 (every write durable at once) or a number of ticks,"
                    + " not " + diskDelay);
        }
        if (diskDelay == 0 && (persistLater || tornWrites)) {
            throw new IllegalArgumentException("Answering before a write is synced, and torn writes, need a disk delay"
                    + " (ADR-0038)");
        }
    }

    /** Everything but the disk, as before it (ADR-0038). */
    public RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval,
            boolean preVote, boolean checkQuorum, int snapshotThreshold, boolean voteLease, long sessionTimeout,
            int leaseBound, boolean batchReads, int maxSessions, int snapshotChunk, boolean snapshotAnchor) {
        this(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum, snapshotThreshold, voteLease,
                sessionTimeout, leaseBound, batchReads, maxSessions, snapshotChunk, snapshotAnchor, 0, false, false);
    }

    /** Everything but the anchor, as before it (ADR-0034). */
    public RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval,
            boolean preVote, boolean checkQuorum, int snapshotThreshold, boolean voteLease, long sessionTimeout,
            int leaseBound, boolean batchReads, int maxSessions, int snapshotChunk) {
        this(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum, snapshotThreshold, voteLease,
                sessionTimeout, leaseBound, batchReads, maxSessions, snapshotChunk, false);
    }

    /** Timing, options, snapshots, the vote lease, session expiry, leases, read batching, and a bound on sessions. */
    public RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval,
            boolean preVote, boolean checkQuorum, int snapshotThreshold, boolean voteLease, long sessionTimeout,
            int leaseBound, boolean batchReads, int maxSessions) {
        this(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum, snapshotThreshold, voteLease,
                sessionTimeout, leaseBound, batchReads, maxSessions, 0);
    }

    /** Timing, options, snapshots, the vote lease, session expiry, leases, and read batching, without a bound on sessions. */
    public RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval,
            boolean preVote, boolean checkQuorum, int snapshotThreshold, boolean voteLease, long sessionTimeout,
            int leaseBound, boolean batchReads) {
        this(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum, snapshotThreshold, voteLease,
                sessionTimeout, leaseBound, batchReads, 0);
    }

    /** Timing, options, snapshots, the vote lease, session expiry, and leases, without read batching. */
    public RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval,
            boolean preVote, boolean checkQuorum, int snapshotThreshold, boolean voteLease, long sessionTimeout,
            int leaseBound) {
        this(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum, snapshotThreshold, voteLease,
                sessionTimeout, leaseBound, false);
    }

    /** Timing, options, snapshots, the vote lease, and session expiry, without leases. */
    public RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval,
            boolean preVote, boolean checkQuorum, int snapshotThreshold, boolean voteLease, long sessionTimeout) {
        this(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum, snapshotThreshold, voteLease,
                sessionTimeout, 0);
    }

    /** Timing, options, snapshots, and the vote lease, without session expiry. */
    public RaftConfig(long electionTimeoutMin, long electionTimeoutMax, long heartbeatInterval,
            boolean preVote, boolean checkQuorum, int snapshotThreshold, boolean voteLease) {
        this(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum, snapshotThreshold, voteLease,
                0);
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
                snapshotThreshold, voteLease, sessionTimeout, leaseBound, batchReads, maxSessions,
                snapshotChunk, snapshotAnchor, diskDelay, persistLater, tornWrites);
    }

    /** The same configuration with CheckQuorum switched on or off. */
    public RaftConfig withCheckQuorum(boolean enabled) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, enabled,
                snapshotThreshold, voteLease, sessionTimeout, leaseBound, batchReads, maxSessions,
                snapshotChunk, snapshotAnchor, diskDelay, persistLater, tornWrites);
    }

    /** The same configuration with another snapshot threshold; 0 never compacts. */
    public RaftConfig withSnapshotThreshold(int entries) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum, entries,
                voteLease, sessionTimeout, leaseBound, batchReads, maxSessions, snapshotChunk, snapshotAnchor, diskDelay,
                persistLater, tornWrites);
    }

    /** The same configuration with the vote lease switched on or off. */
    public RaftConfig withVoteLease(boolean enabled) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum,
                snapshotThreshold, enabled, sessionTimeout, leaseBound, batchReads, maxSessions,
                snapshotChunk, snapshotAnchor, diskDelay, persistLater, tornWrites);
    }

    /** The same configuration with another session timeout in ticks; 0 never expires a session. */
    public RaftConfig withSessionTimeout(long ticks) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum,
                snapshotThreshold, voteLease, ticks, leaseBound, batchReads, maxSessions,
                snapshotChunk, snapshotAnchor, diskDelay, persistLater, tornWrites);
    }

    /** The same configuration with another lease bound in parts per thousand; 0 means no lease. */
    public RaftConfig withLeaseBound(int bound) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum,
                snapshotThreshold, voteLease, sessionTimeout, bound, batchReads, maxSessions,
                snapshotChunk, snapshotAnchor, diskDelay, persistLater, tornWrites);
    }

    /** The same configuration with read batching switched on or off (ADR-0027). */
    public RaftConfig withBatchReads(boolean enabled) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum,
                snapshotThreshold, voteLease, sessionTimeout, leaseBound, enabled, maxSessions,
                snapshotChunk, snapshotAnchor, diskDelay, persistLater, tornWrites);
    }

    /**
     * The same configuration with another bound on open registered sessions (ADR-0030); 0 sets no bound.
     */
    public RaftConfig withMaxSessions(int sessions) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum,
                snapshotThreshold, voteLease, sessionTimeout, leaseBound, batchReads, sessions,
                snapshotChunk, snapshotAnchor, diskDelay, persistLater, tornWrites);
    }

    /**
     * The same configuration with snapshots sent in chunks of at most {@code records} records (ADR-0034); 0 sends
     * each snapshot whole, in one message.
     */
    public RaftConfig withSnapshotChunk(int records) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum,
                snapshotThreshold, voteLease, sessionTimeout, leaseBound, batchReads, maxSessions,
                records, snapshotAnchor, diskDelay, persistLater, tornWrites);
    }

    /**
     * The same configuration with a leader that anchors an AppendEntries at its snapshot, instead of sending the
     * snapshot, for a follower it already sent the snapshot's last entry and still hears from (ADR-0034).
     */
    public RaftConfig withSnapshotAnchor(boolean enabled) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum,
                snapshotThreshold, voteLease, sessionTimeout, leaseBound, batchReads, maxSessions,
                snapshotChunk, enabled, diskDelay, persistLater, tornWrites);
    }

    /**
     * The same configuration with writes to stable storage that take {@code ticks} of the server's own clock to sync
     * (ADR-0038); 0 makes every write durable at once, and then neither answering early nor torn writes may be on.
     */
    public RaftConfig withDiskDelay(int ticks) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum,
                snapshotThreshold, voteLease, sessionTimeout, leaseBound, batchReads, maxSessions, snapshotChunk,
                snapshotAnchor, ticks, persistLater, tornWrites);
    }

    /** The same configuration with servers that answer before their writes are synced, or not (ADR-0038). */
    public RaftConfig withPersistLater(boolean enabled) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum,
                snapshotThreshold, voteLease, sessionTimeout, leaseBound, batchReads, maxSessions, snapshotChunk,
                snapshotAnchor, diskDelay, enabled, tornWrites);
    }

    /** The same configuration with a crash that keeps a drawn prefix of the unsynced writes, or none (ADR-0038). */
    public RaftConfig withTornWrites(boolean enabled) {
        return new RaftConfig(electionTimeoutMin, electionTimeoutMax, heartbeatInterval, preVote, checkQuorum,
                snapshotThreshold, voteLease, sessionTimeout, leaseBound, batchReads, maxSessions, snapshotChunk,
                snapshotAnchor, diskDelay, persistLater, enabled);
    }

    /** The lease's length in the leader's own ticks (Figure 6.3: election timeout / clock drift bound); 0 without one. */
    public long leaseTicks() {
        return leaseBound == 0 ? 0 : electionTimeoutMin * 1000 / leaseBound;
    }
}
