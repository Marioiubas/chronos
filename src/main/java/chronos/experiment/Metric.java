package chronos.experiment;

import java.util.Locale;

/**
 * The whole-number measurements of one run (ADR-0011): counts, or ticks of logical
 * time. Ticks are not seconds, and none of these is a performance benchmark. The
 * {@link Group#CLIENTS} metrics (ADR-0016), the {@link Group#READS} metrics (ADR-0018), the
 * {@link Group#TRANSFERS} metrics (ADR-0019), the {@link Group#SNAPSHOTS} metrics (ADR-0020), the
 * {@link Group#MEMBERSHIP} metrics (ADR-0021), the {@link Group#SESSIONS} and {@link Group#LOAD}
 * metrics (ADR-0022), the {@link Group#EXPIRY} metrics (ADR-0023), the {@link Group#LEASE} metrics
 * (ADR-0024), the {@link Group#ROUNDS} metrics (ADR-0027), the {@link Group#FIFO} metrics (ADR-0028), the
 * {@link Group#CLOCKS} metrics (ADR-0029), the {@link Group#RETENTION} metrics (ADR-0030), the
 * {@link Group#SIZES} metrics (ADR-0034), the {@link Group#PLACES} metrics (ADR-0035), the {@link Group#SEEN}
 * metrics (ADR-0036), and the {@link Group#DISK} metrics (ADR-0038) are columns only in plans that ask for them.
 */
public enum Metric {
    /** Scheduler events processed. */
    EVENTS,
    /** Messages handed to the network. */
    SENT,
    /** Messages delivered to a node. */
    DELIVERED,
    /** Messages dropped (no link, lost, node down, or partitioned). */
    DROPPED,
    /** Tick of the first observed leader; missing when no leader was ever observed. */
    FIRST_LEADER_TICK,
    /** Terms in which a leader was observed. */
    LEADER_TERMS,
    /** Highest term any node reached. */
    FINAL_TERM,
    /** Client inputs handed to nodes, including to nodes that were down. */
    COMMANDS,
    /** Commands refused by a non-leader or, since ADR-0019, by a transferring leader. */
    REJECTED,
    /**
     * Client commands a leader appended to its log (no-op and configuration entries excluded, and since
     * ADR-0023 registrations and keep-alives).
     */
    ACCEPTED,
    /** Distinct client entries applied by at least one node. */
    APPLIED,
    /** Accepted entries never applied anywhere, for example accepted by a cut-off leader. */
    ACCEPTED_NOT_APPLIED,
    /**
     * 1 when every node ends with the same, fully applied log; otherwise 0. Since ADR-0021,
     * every member of the latest committed membership.
     */
    CONVERGED,
    /** Invariant violations reported by both monitors; 0 in a correct run. */
    VIOLATIONS,
    /** Commands the clients on the network meant to send (ADR-0016). */
    CLIENT_COMMANDS(Group.CLIENTS),
    /** Client requests sent, retries included; keep-alives are not commands (ADR-0023). */
    CLIENT_REQUESTS(Group.CLIENTS),
    /** Client commands acknowledged as applied. */
    CLIENT_COMPLETED(Group.CLIENTS),
    /** Client commands executed at least once (ignored duplicates do not count). */
    CLIENT_EXECUTED(Group.CLIENTS),
    /** Executions of client commands beyond the first, summed over commands. */
    CLIENT_DUPLICATES(Group.CLIENTS),
    /** Client reads answered (ADR-0018). */
    CLIENT_READS(Group.READS),
    /** Answered reads that missed a write acknowledged before they began. */
    STALE_READS(Group.READS),
    /** Ticks from a read's first query to its answer, summed over answered reads. */
    READ_TICKS(Group.READS),
    /** Leadership transfers started (ADR-0019). */
    TRANSFERS(Group.TRANSFERS),
    /** Transfers whose target led the next term to have a leader, before any abort. */
    TRANSFERS_COMPLETED(Group.TRANSFERS),
    /** Transfers their leader aborted after the transfer timeout. */
    TRANSFERS_ABORTED(Group.TRANSFERS),
    /** Ticks from a transfer's start to its target leading, summed over completed transfers. */
    TRANSFER_TICKS(Group.TRANSFERS),
    /** Snapshots servers took of their own state (ADR-0020). */
    SNAPSHOTS_TAKEN(Group.SNAPSHOTS),
    /** InstallSnapshot messages handed to the network. */
    SNAPSHOTS_SENT(Group.SNAPSHOTS),
    /** Snapshots servers installed from a leader. */
    SNAPSHOTS_INSTALLED(Group.SNAPSHOTS),
    /** Log entries carried by the AppendEntries messages handed to the network. */
    ENTRIES_SENT(Group.SNAPSHOTS),
    /** The most entries any server keeps in its log at the end, after its snapshot. */
    MAX_LOG(Group.SNAPSHOTS),
    /** Membership changes leaders started (ADR-0021). */
    MEMBERSHIP_CHANGES(Group.MEMBERSHIP),
    /** Changes whose configuration entry committed while their leader still led. */
    MEMBERSHIP_COMMITTED(Group.MEMBERSHIP),
    /** Changes aborted: a new server that did not catch up in time, or a leader that stopped leading. */
    MEMBERSHIP_ABORTED(Group.MEMBERSHIP),
    /** Ticks from a change's start to its commit, summed over committed changes. */
    MEMBERSHIP_TICKS(Group.MEMBERSHIP),
    /**
     * The tick at which the last client operation completed (ADR-0022); missing when there was none,
     * or when any was abandoned or never completed.
     */
    CLIENT_FINISH(Group.SESSIONS),
    /** Writes whose first execution comes after the first execution of a write their client issued later. */
    REORDERED_WRITES(Group.SESSIONS),
    /** The most sequence numbers one client's session keeps on any server at the end. */
    SESSION_SIZE(Group.SESSIONS),
    /** The most messages one server sent and received (ADR-0022). */
    BUSIEST_MESSAGES(Group.LOAD),
    /**
     * Registered sessions opened: registration entries applied anywhere that were not copies (ADR-0023, ADR-0030). A
     * registration that opened a session again, after its first was gone, counts twice.
     */
    REGISTRATIONS(Group.EXPIRY),
    /** Registered sessions any server expired, by the log's time or, since ADR-0030, evicted. */
    SESSIONS_EXPIRED(Group.EXPIRY),
    /** Answers saying a request's session had expired. */
    EXPIRED_REPLIES(Group.EXPIRY),
    /** The most registered sessions open on any member at the end. */
    SESSIONS_LIVE(Group.EXPIRY),
    /** Lease reads a leader answered under its lease, without a round (ADR-0024). */
    LEASE_READS(Group.LEASE),
    /** Lease reads a leader answered as ReadIndex reads, holding no lease. */
    LEASE_FALLBACKS(Group.LEASE),
    /**
     * Probe rounds leaders sent: distinct leader, term, and round among the AppendEntries handed to the network
     * with a round (ADR-0027). With a lease bound every broadcast is a round of its own and the messages carry its
     * number, so this then counts broadcasts, not read rounds.
     */
    PROBE_ROUNDS(Group.ROUNDS),
    /** Write copies leaders held back until the write they name reached their log (ADR-0028). */
    HELD_WRITES(Group.FIFO),
    /**
     * Lease answers a leader sent after the trace had recorded another server leading a later term (ADR-0029): the
     * lease's promise broken where a read relied on it, whether or not the read was stale. The observer is the
     * trace, which sees every server at once, not the answering leader, which could not know.
     */
    LEASE_OVERLAPS(Group.CLOCKS),
    /**
     * The largest ratio, per thousand and rounded up, between the fastest and the slowest server clock in force at
     * the end of any tick (ADR-0029); 1000 when every clock is exact. A lease bound covers the run's clocks when it
     * is at least this and no server clock ran below 500 / λ per thousand, λ being the shortest link latency
     * (250 in the demos): below that, rounding can end a follower's promise one of its own ticks early, more than
     * the two latencies a newer leader still needs.
     */
    CLOCK_SPREAD(Group.CLOCKS),
    /**
     * 1 plus the number of servers whose clocks ran faster than the first leader's when it was first observed
     * leading (ADR-0029): 1 when none ran faster; missing when no leader was observed.
     */
    FIRST_LEADER_RANK(Group.CLOCKS),
    /**
     * Registration entries applied as copies of a registration whose session was still open (ADR-0030): distinct
     * indexes, anywhere. Each would have opened a second session before ADR-0030.
     */
    DUPLICATE_REGISTRATIONS(Group.RETENTION),
    /** Registered sessions any server evicted as the least recently used, under a bound (ADR-0030). */
    SESSIONS_EVICTED(Group.RETENTION),
    /**
     * The most registered sessions any server had open at once during the run, spares and servers a membership
     * change removed included (ADR-0030).
     */
    SESSIONS_PEAK(Group.RETENTION),
    /** Times a client heard that its session had expired and acted on it, by either cause (ADR-0023, ADR-0030). */
    SESSIONS_LOST(Group.RETENTION),
    /** Keep-alive requests sent again with a number their client had sent before (ADR-0030). */
    KEEPALIVE_RETRIES(Group.RETENTION),
    /**
     * Records the messages handed to the network carried (ADR-0034): log entries, and the records of snapshots and of
     * their chunks. Measured whether or not a bandwidth limits them.
     */
    RECORDS_SENT(Group.SIZES),
    /** The records of the InstallSnapshot messages among them: whole snapshots and chunks. */
    SNAPSHOT_RECORDS(Group.SIZES),
    /**
     * Ticks from each recovery of a server until it had applied the highest index any server had applied when it
     * recovered, summed over recoveries; missing when a recovered server did not get there before it crashed again
     * or the run ended.
     */
    CATCH_UP_TICKS(Group.SIZES),
    /**
     * Messages handed to a link slower than the network's fastest (ADR-0035): on a mesh with regions, the messages
     * between two regions; 0 when every link has the same latency. Counted when sent, as {@link #SENT} counts them.
     */
    FAR_MESSAGES(Group.PLACES),
    /** The number of the first server observed leading, as {@link #FIRST_LEADER_TICK} dates it; missing without one. */
    FIRST_LEADER(Group.PLACES),
    /**
     * Answered reads served below a write of their own client whose success the client had heard before it sent the
     * query that was answered (ADR-0036), in every read mode and whether or not the client tracks what it has seen.
     */
    MISSED_OWN_WRITES(Group.SEEN),
    /**
     * Answered reads served below the index of an answer their client had heard before it sent the query that was
     * answered: the client saw the state go back (ADR-0036).
     */
    BACKWARD_READS(Group.SEEN),
    /**
     * Queries servers did not answer at once because they had applied less than the index the query's client had
     * seen (ADR-0036): serializable ones held until applied, local and lease ones served by ReadIndex instead.
     */
    HELD_READS(Group.SEEN),
    /** Syncs servers completed: firings of their {@code sync} timer (ADR-0038). */
    SYNCS(Group.DISK),
    /** Writes servers lost in crashes, summed over recoveries: those not synced and, with torn writes, not kept. */
    WRITES_LOST(Group.DISK),
    /**
     * Votes granted to a second candidate in a term: for each server and term, the distinct candidates it sent a granted
     * {@code VoteReply} to, beyond the first, summed (ADR-0038). Raft's vote is one per term; only a lost vote breaks it.
     */
    DOUBLE_VOTES(Group.DISK),
    /**
     * Terms in which a leadership started twice (ADR-0038): two servers observed leading the term, or one leading it
     * again after its leadership of it ended (a crash included). Election Safety broken, as the monitor's two checks
     * of it say.
     */
    SPLIT_TERMS(Group.DISK),
    /**
     * Log indexes at which some server applied an entry other than the first one applied there (ADR-0038): a committed
     * entry lost and replaced, State Machine Safety broken.
     */
    LOST_COMMITS(Group.DISK),
    /** Servers that halted on a state Raft rules out, answering before they persisted (ADR-0038). */
    HALTS(Group.DISK);

    /**
     * Which metrics a plan gets: always {@link #RUN}; each other group with the plan line
     * {@code metrics LABEL}, for example {@code metrics clients}.
     */
    public enum Group {
        RUN, CLIENTS, READS, TRANSFERS, SNAPSHOTS, MEMBERSHIP, SESSIONS, LOAD, EXPIRY, LEASE, ROUNDS, FIFO, CLOCKS,
        RETENTION, SIZES, PLACES, SEEN, DISK;

        /** The name a {@code metrics} line uses, for example {@code clients}. */
        public String label() {
            return name().toLowerCase(Locale.ROOT);
        }
    }

    private final Group group;

    Metric() {
        this(Group.RUN);
    }

    Metric(Group group) {
        this.group = group;
    }

    public Group group() {
        return group;
    }

    /** The CSV column and plan name, for example {@code first_leader_tick}. */
    public String column() {
        return name().toLowerCase(Locale.ROOT);
    }

    /** The metric with this column name. */
    public static Metric parse(String column) {
        for (Metric metric : values()) {
            if (metric.column().equals(column)) {
                return metric;
            }
        }
        throw new IllegalArgumentException("Unknown metric " + column);
    }
}
