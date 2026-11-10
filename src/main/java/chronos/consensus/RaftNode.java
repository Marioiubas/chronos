package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.NodeBehavior;
import chronos.network.NodeContext;
import chronos.network.Observation;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Collections;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.SortedMap;
import java.util.SortedSet;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * One Raft server, following the Raft paper's Figure 2: leader
 * election and heartbeats (v0.3, ADR-0008), log replication, commitment, and a
 * state machine, plus crash recovery (v0.4, ADR-0009). With {@link RaftConfig#preVote()},
 * an election starts with a pre-vote phase (v1.1, ADR-0012). With
 * {@link RaftConfig#checkQuorum()}, a leader that hears from no majority within the
 * minimum election timeout steps down in its term (v1.2, ADR-0013).
 *
 * <p>The role is a field, not a subclass, because one server changes role without
 * changing identity. Durable state (term, vote, log) survives a crash; everything
 * else is volatile and is reset by {@link #onRecover}. Invalid states fail
 * explicitly instead of being patched over. Observations: a {@link RaftState} on
 * every change, {@link EntryAppended} when a leader appends, {@link EntryApplied}
 * for each applied entry, and {@link CommandRejected} when a non-leader refuses.
 *
 * <p>Clients on the network (v1.5, ADR-0016) send {@link ClientRequest}s. A leader appends
 * each with its {@link RequestId}; a non-leader answers with a {@link ClientReply} and its
 * leader hint. The state machine keeps a session per client, the sequence numbers it has
 * executed, and ignores a request it has already executed. Only the leader that appended an
 * entry answers its client, when it applies it.
 *
 * <p>Clients may also read (v1.7, ADR-0018): a leader answers a {@link ClientQuery} from its
 * state machine's key-value view, at once in {@link ReadMode#LOCAL}; in
 * {@link ReadMode#READ_INDEX} only after a commit in its own term and after a majority has
 * echoed a probe round sent after the query arrived (Ongaro 2014, §6.4). A leader that steps
 * down refuses the queries still waiting.
 *
 * <p>With {@link RaftConfig#batchReads()} (v1.16, ADR-0027; Ongaro 2014, §6.4) a leader keeps one probe
 * round outstanding: the reads it serves meanwhile, its own queries and followers' read-index requests
 * alike, wait for the next round, which starts when the outstanding one is confirmed. A read's index is
 * fixed when it is served.
 *
 * <p>A leader handed a {@link TransferLeadership} (v1.8, ADR-0019; Ongaro 2014, §3.10) stops
 * accepting client operations, refusing them with the target as hint; catches the target up;
 * and sends it one {@link RaftMessage.TimeoutNow}, which makes the target start an election at
 * once, without a pre-vote. If the transfer has not ended after the minimum election timeout,
 * the leader aborts it and accepts client operations again. Observations:
 * {@link TransferStarted}, {@link TransferAborted}, and {@link TransferRejected}.
 *
 * <p>A leader handed an {@link AutoTransfer} (v1.22, ADR-0033; Ongaro 2014, §3.10) chooses the target
 * itself, once, when it accepts the request: among the other members of its membership that it heard
 * from (an AppendReply of its term, or since ADR-0034 a SnapshotReply) within the minimum election timeout,
 * counting its election as the
 * last time it heard from a member not heard from since, the one with the highest match index; ties go
 * to the first after it in server order, wrapping around. The transfer then runs as a named one. It is
 * refused, observed as {@link AutoTransferRejected}, when a named transfer would be busy, or when no
 * member qualifies.
 *
 * <p>With a positive {@link RaftConfig#snapshotThreshold()} (v1.9, ADR-0020; Ongaro 2014, §5.1), a
 * server compacts its applied entries into a durable {@link Snapshot} of its key-value state and
 * sessions, and keeps only the entries after it; indexes stay absolute. A leader sends a peer
 * that needs compacted entries an {@link RaftMessage.InstallSnapshot}; a recovered server starts
 * from its snapshot. Observations: {@link SnapshotTaken}, {@link SnapshotInstalled}, and
 * {@link SnapshotRestored}.
 *
 * <p>Snapshots in chunks (v1.23, ADR-0034; Ongaro 2014, Figure 5.3). With a positive
 * {@link RaftConfig#snapshotChunk()}, a leader sends a peer the snapshot it holds when the transfer starts in
 * chunks of that many records, one chunk at a time: the next once the peer's {@link RaftMessage.SnapshotReply}
 * says it holds the records before it, and the same one again with every heartbeat until then. A follower keeps
 * the records of one snapshot it has not finished, in memory, appends a chunk only right after them (a first
 * chunk of another snapshot replaces them), and installs the snapshot with the last chunk; every chunk is leader
 * contact. A chunk's answer of the leader's term is hearing from the follower, and a learner's records held,
 * past the most it held since its match index last grew, are catch-up progress. With
 * {@link RaftConfig#snapshotAnchor()}, a leader that already sent a follower its snapshot's last entry in this
 * term, had no refusal from it since, and heard from it within the minimum election timeout sends it an
 * AppendEntries anchored at the snapshot rather than the snapshot (Ongaro 2014, §5.1: the snapshot's index and
 * term "anchor" the log); the follower's consistency check decides.
 *
 * <p>Membership changes, one server at a time (v1.10, ADR-0021; Ongaro 2014, chapter 4): a server's
 * membership is the latest one in its log, else its snapshot's, else its bootstrap membership
 * (empty for a spare), committed or not. Every majority counts members only, and the server itself
 * only if it is one; messages are processed whichever server sends them. A leader handed an
 * {@link AddServer} first catches the new server up as a non-voting learner, in rounds; a
 * {@link RemoveServer} needs no catching up. Once the change is ready and an entry of the leader's
 * term has committed, the leader appends a configuration entry with the new membership, which takes
 * effect at once; the change ends when that entry commits, and a leader outside its committed
 * membership steps down. With {@link RaftConfig#voteLease()}, a server that hears from a leader
 * refuses votes, unless a transfer started the election; with a lease bound it does so whatever the
 * vote rule, and a server that recovers counts its restart as contact (ADR-0024, corrected in
 * v1.18). Observations: {@link MembershipAdopted}, {@link MembershipChangeStarted},
 * {@link MembershipChangeCommitted}, {@link MembershipChangeAborted}, and
 * {@link MembershipChangeRejected}.
 *
 * <p>Joint consensus and catching up ahead (v1.21, ADR-0032; Ongaro 2014, §4.2.1 and §4.3): a leader
 * handed a {@link JointChange} catches every new server up, appends C_old,new, whose decisions need a
 * majority of each half, and once that has committed with an entry of its term, C_new; any leader whose
 * latest configuration is a committed C_old,new appends C_new. While a leader's latest configuration is
 * joint, or its own configuration entry is uncommitted, it refuses every change and every transfer. A
 * leader handed a {@link CatchUp} replicates to the server as a learner until a change makes it a member
 * or the leader stops leading; a change for that server keeps its progress. Observations:
 * {@link CatchUpStarted} and {@link CatchUpRejected}.
 *
 * <p>Client features (v1.11, ADR-0022; Ongaro 2014, §6.3-6.4): a session also keeps the floor its
 * client acknowledged, and forgets the numbers below it. A follower that knows its leader serves a
 * {@link ReadMode#FOLLOWER} query: it asks the leader for a read index with a
 * {@link RaftMessage.ReadIndex}, one request at a time for every query that arrived before it was
 * sent, and answers each from its own state machine once it has applied that index. The leader
 * holds such a request like one of its own {@code READ_INDEX} queries and answers it with a
 * {@link RaftMessage.ReadIndexReply}.
 *
 * <p>Serializable reads (v1.24, ADR-0035; Ongaro 2014, p. 72): any server answers a
 * {@link ReadMode#SERIALIZABLE} query at once from its own state machine, whatever its role, with its hint; it asks
 * nobody, so the answer may be stale.
 *
 * <p>What a client has seen (v1.25, ADR-0036; Ongaro 2014, §6.4.1, p. 75): a query may name the highest index its
 * client has seen. A server that has applied less does not answer it at once: it holds a {@code SERIALIZABLE} query
 * until it has applied that far, and a leader serves a {@code LOCAL} or {@code LEASE} query by ReadIndex instead;
 * either way it observes {@link QueryHeld}. A read served by ReadIndex, at the leader or a follower, gets an index
 * at least as high without a check of its own. A request that names what its client has seen is answered, on
 * success, with the index its entry ran at.
 *
 * <p>FIFO client order (v1.17, ADR-0028; Ongaro 2014, §11.1.2): a leader appends a request that names
 * the write before it only once it has that write, in its log or its state machine; until then it
 * holds the request back and observes {@link RequestHeld}. Appending a request appends the writes held
 * behind it. A leader that steps down or starts a transfer refuses the writes it holds.
 *
 * <p>Session expiry (v1.12, ADR-0023; Ongaro 2014, §6.3 and Figure 6.1): a leader appends a
 * {@link RegisterClient} as a {@link #REGISTER} entry; when it applies, every server opens a session
 * named by its index, and the leader that appended it answers with a {@link RegisterReply}. A request
 * in a session the server has no record of does not run, and its leader answers that the session
 * expired. With a positive {@link RaftConfig#sessionTimeout()}, a leader stamps each entry it appends
 * with its tick; before applying an entry, a server expires every registered session last active
 * more than the timeout before that entry's time, and observes {@link SessionExpired}. A
 * {@link #KEEPALIVE} request only keeps its session active.
 *
 * <p>Sessions, continued (v1.19, ADR-0030; Ongaro 2014, §6.3): a registration whose client and number
 * match an open session's is a duplicate: it opens nothing, is activity in that session, and its leader
 * answers with that session. With a positive {@link RaftConfig#maxSessions()}, a registration that would
 * open one session too many first evicts the open session whose latest entry has the lowest index,
 * observed as an evicted {@link SessionExpired}.
 *
 * <p>A disk (v1.27, ADR-0038; Ongaro 2014, §3.8 and Figure 3.1): with a positive {@link RaftConfig#diskDelay()}, every
 * change to the durable state is also a write to the server's {@link Disk}, durable only once a sync, started by the
 * first write since the last one and due that many of its own ticks later, covers it. A crash loses the writes not yet
 * synced (with {@link RaftConfig#tornWrites()} it keeps a prefix of them, drawn from the server's disk stream), and a
 * recovered server starts from what its disk holds, observed as {@link DiskRestored}. Unless
 * {@link RaftConfig#persistLater()}, a server sends nothing while it has unsynced writes: what it sends waits, in order,
 * for the sync; a leader counts itself toward a commit only for entries it has synced (§10.2.1), and a candidate
 * counts its own vote only once synced (Ongaro 2014, chapter 8, p. 113: a server "requests its own vote with an
 * asynchronous RequestVote request message"). With it, a server answers at once; one that then meets a state Raft
 * rules out at one of two checks (a second leader in its term, a committed entry to truncate) halts for the rest of
 * the run, observed as {@link Halted}; every other failure still fails the run.
 */
public final class RaftNode implements NodeBehavior {
    public static final String ELECTION_TIMER = "election";
    public static final String HEARTBEAT_TIMER = "heartbeat";
    /** A leader's CheckQuorum period; started only with {@link RaftConfig#checkQuorum()}. */
    public static final String QUORUM_TIMER = "quorum";
    /** How long a leader waits for its transfer to end before aborting it (ADR-0019). */
    public static final String TRANSFER_TIMER = "transfer";
    /** How long a leader waits for a new server to make progress before aborting its addition (ADR-0021). */
    public static final String CATCHUP_TIMER = "catchup";
    /** How long a follower waits for the answer to its read-index request before giving it up (ADR-0022). */
    public static final String READ_INDEX_TIMER = "readindex";
    /** When the writes a server made since its last sync become durable (ADR-0038); started only with a disk. */
    public static final String SYNC_TIMER = "sync";
    /** Command a new leader appends so entries from earlier terms can commit through it (Raft section 8). */
    public static final String NOOP = "noop";
    /** Command of a configuration entry (ADR-0021); only such an entry carries a membership. */
    public static final String CONFIG = "config";
    /** Command of a client's registration entry (ADR-0023): its index names the session it opens. */
    public static final String REGISTER = "register";
    /** Command of a registered client's keep-alive (ADR-0023): it only keeps its session active. */
    public static final String KEEPALIVE = "keepalive";
    /** Upper bound on entries per AppendEntries; the rest follow on the next exchange. */
    static final int MAX_ENTRIES_PER_MESSAGE = 16;
    /** Catch-up rounds a new server gets before its addition is aborted (Ongaro 2014, §4.2.1). */
    static final int CATCHUP_ROUNDS = 10;

    private final RaftConfig config;
    /** Every server that may send this one Raft messages, member or not; clients are not among them. */
    private final SortedSet<NodeId> servers;
    /** The membership before any configuration entry (ADR-0021): the initial members, or none for a spare. */
    private final Membership bootstrap;

    // Durable state ("persistent state on all servers" in Figure 2): survives crash and recovery.
    private long currentTerm;
    private NodeId votedFor;
    /** The entries after the snapshot (all of them without one), at absolute indexes from {@link #snapshotIndex()} + 1. */
    private final List<LogEntry> log;
    /** The latest snapshot, which replaces every entry up to its index; null until the first (ADR-0020). */
    private Snapshot snapshot;
    /**
     * The latest membership in the log, else the snapshot's, else the bootstrap (ADR-0021), and the
     * index it comes from: its configuration entry's, the snapshot's, or 0. Derived from the durable
     * state above, so it survives a crash; after a compaction it keeps the compacted entry's index.
     */
    private Membership membership;
    private long membershipIndex;
    /**
     * ADR-0038: the stable storage that holds the four fields above as a crash leaves them; null without a disk, when
     * the fields themselves are what a crash keeps.
     */
    private final Disk disk;

    // Volatile state: onRecover resets all of it.
    private Role role = Role.FOLLOWER;
    /** Votes as a candidate, or pre-votes as a pre-candidate; each phase starts it afresh. */
    private final TreeSet<NodeId> votesReceived = new TreeSet<>();
    private NodeId leader;
    /** When this node last accepted a leader's AppendEntries; null if never (this incarnation). */
    private SimTime lastLeaderContact;
    private long commitIndex;
    private long lastApplied;
    /** The commands executed since the snapshot (all of them without one); the state's history, not the state. */
    private final List<String> stateMachine = new ArrayList<>();
    /** The state machine itself (ADR-0020): each key's value, rebuilt from the snapshot and the log. */
    private final TreeMap<String, String> values = new TreeMap<>();
    /** Each client's executed sequence numbers and floor: part of the state machine, rebuilt by applying the log. */
    private final Sessions sessions = new Sessions();
    /** How many commands the snapshot had executed; 0 without one. */
    private long snapshotExecuted;
    /** ADR-0030: the most registered sessions open at once so far, across crashes; for measurement only. */
    private int peakSessions;
    private final TreeMap<NodeId, Long> nextIndex = new TreeMap<>();
    private final TreeMap<NodeId, Long> matchIndex = new TreeMap<>();
    /** Peers whose AppendReply of this leader's term arrived since its last quorum check; each leadership starts it empty. */
    private final TreeSet<NodeId> heardSinceCheck = new TreeSet<>();
    /** READ_INDEX queries waiting for this leader's first commit in its term. */
    private final List<PendingRead> awaitingCommit = new ArrayList<>();
    /** READ_INDEX queries waiting for a majority to confirm their probe round. */
    private final List<PendingRead> awaitingConfirmation = new ArrayList<>();
    /**
     * ADR-0027: with batchReads, reads served while a round is outstanding, waiting for the next round;
     * non-empty only while awaitingConfirmation is.
     */
    private final List<PendingRead> awaitingRound = new ArrayList<>();
    /** The latest probe round this incarnation started; rounds only grow. */
    private long probeRound;
    /**
     * ADR-0024: this leader's own reading when each round it may still need for its lease started. The
     * lease fields describe the latest leadership only: becoming leader clears them, and once this
     * server stops leading, {@link #leaseEnd()} ignores them.
     */
    private final TreeMap<Long, Long> roundStarts = new TreeMap<>();
    /** ADR-0024: the latest round each peer echoed in this leader's term. */
    private final TreeMap<NodeId, Long> echoedRounds = new TreeMap<>();
    /** ADR-0024: the reading before which the latest majority's echo lets this leader read under its lease; 0 before any. */
    private long leaseEnd;
    /** ADR-0024: a leader that started a transfer holds no lease for the rest of its term. */
    private boolean leaseGivenUp;
    /** The member this leader is handing its leadership to; null when not transferring. */
    private NodeId transferTarget;
    /**
     * Whether the current transfer's {@link RaftMessage.TimeoutNow} has gone out; it is sent once.
     * Read only while {@link #transferTarget} is set, and each transfer starts it afresh.
     */
    private boolean timeoutNowSent;
    /**
     * ADR-0033: when this server last became leader, and when it last received each peer's AppendReply of
     * that term. Read only while leading; becoming leader sets the one and clears the other.
     */
    private SimTime leaderSince;
    private final TreeMap<NodeId, SimTime> lastReply = new TreeMap<>();
    /**
     * ADR-0034: the highest index this leader sent each peer in an AppendEntries of its term (the entry it follows
     * and the entries it carries), set back to the peer's match index by a refusal; becoming leader clears it.
     */
    private final TreeMap<NodeId, Long> sentIndex = new TreeMap<>();
    /** ADR-0034: the snapshot this leader is sending each peer in chunks, and how many of its records the peer holds. */
    private final TreeMap<NodeId, ChunkedTransfer> chunkedTransfers = new TreeMap<>();
    /**
     * ADR-0034: the most records of a snapshot each peer has said it holds since its match index last grew (a
     * high-water mark), so that a part lost and received again is not counted twice as a learner's progress.
     */
    private final TreeMap<NodeId, Long> heldRecords = new TreeMap<>();
    /**
     * ADR-0034: the first records of a snapshot a leader is sending this server in chunks, assembled in order;
     * null when none. Volatile: a crash loses it, as a partly written snapshot file is never loaded (§5.1.3).
     */
    private Snapshot partialSnapshot;
    /** The membership change this leader is making, as started; null when none (ADR-0021). */
    private MembershipChangeStarted pendingChange;
    /**
     * The servers a change is catching up, until its first configuration entry is appended: an addition's
     * new server, or a joint change's new servers (ADR-0032); empty otherwise.
     */
    private final TreeSet<NodeId> learners = new TreeSet<>();
    /** ADR-0032: servers this leader catches up ahead of any change, with no rounds and no deadline. */
    private final TreeSet<NodeId> catchingUp = new TreeSet<>();
    /** The learners' catch-up round, from 1, when it started, and the leader's last index then. */
    private int round;
    private SimTime roundStart;
    private long roundTarget;
    /** Whether the change may append its configuration entry: a removal at once, an addition once caught up. */
    private boolean ready;
    /** The index of the change's configuration entry once appended; 0 before. */
    private long changeIndex;
    /** Follower reads waiting for the next read-index request (ADR-0022). */
    private final List<FollowerRead> readQueue = new ArrayList<>();
    /** The follower reads of the outstanding read-index request, and its name; null when none is outstanding. */
    private final List<FollowerRead> readBatch = new ArrayList<>();
    private RequestId readRequest;
    /**
     * Granted follower reads waiting until this server has applied their read index, and since ADR-0036
     * {@code SERIALIZABLE} queries held until it has applied the index their client has seen.
     */
    private final List<FollowerRead> readsToApply = new ArrayList<>();
    /** ADR-0028: client writes held back until the write they name reaches this leader's log, keyed by that write's identity. */
    private final TreeMap<RequestId, HeldWrite> heldWrites = new TreeMap<>();
    /** ADR-0038 (Figure 3.1): what this server sent while it had unsynced writes, in order, until the sync. */
    private final List<HeldMessage> outbox = new ArrayList<>();
    /** ADR-0038: true once this server, answering before its writes were synced, met a state Raft rules out. */
    private boolean halted;
    private RaftState lastObserved;

    /**
     * A read a leader holds until it may answer: who asked, its round, its read index, and who
     * confirmed it. Who asked is a client with its query, or a follower with its read-index request
     * (ADR-0022), answered with the read index instead of a value.
     */
    private static final class PendingRead {
        private final NodeId client;
        private final ClientQuery query;
        private final RequestId forwarded;
        private long round;
        private long readIndex;
        private final TreeSet<NodeId> confirmed = new TreeSet<>();

        private PendingRead(NodeId client, ClientQuery query, RequestId forwarded) {
            this.client = client;
            this.query = query;
            this.forwarded = forwarded;
        }
    }

    /** ADR-0028: a client's write that a leader holds back, as it would append it. */
    private record HeldWrite(RequestId request, String command) {}

    /** ADR-0034: a snapshot a leader sends a peer in chunks, kept until the peer has it all, and the records it holds. */
    private record ChunkedTransfer(Snapshot snapshot, long offset) {}

    /** ADR-0038: a message sent while this server had unsynced writes, held until they are synced. */
    private record HeldMessage(NodeId destination, MessageBody body) {}

    /** A query a follower serves (ADR-0022): who asked, and once granted, the read index to apply first. */
    private static final class FollowerRead {
        private final NodeId client;
        private final ClientQuery query;
        private long readIndex;

        private FollowerRead(NodeId client, ClientQuery query) {
            this.client = client;
            this.query = query;
        }
    }

    /** A member of a cluster of {@code members}, all of them in its bootstrap membership. */
    public RaftNode(RaftConfig config, Collection<NodeId> members) {
        this(config, members, List.of());
    }

    /** Like {@link #RaftNode(RaftConfig, Collection)}, with an existing durable log; its terms must never decrease. */
    public RaftNode(RaftConfig config, Collection<NodeId> members, List<LogEntry> initialLog) {
        this(config, members, Membership.of(members), initialLog);
    }

    /**
     * One of {@code servers}, starting from {@code bootstrap} (ADR-0021): the initial members for a
     * member, empty for a spare. Its configuration entries, if any, take precedence.
     */
    public RaftNode(RaftConfig config, Collection<NodeId> servers, Membership bootstrap, List<LogEntry> initialLog) {
        this.config = Objects.requireNonNull(config, "config");
        var sorted = new TreeSet<NodeId>(servers);
        if (sorted.isEmpty() || sorted.size() != servers.size()) {
            throw new IllegalArgumentException("Servers must be a non-empty set of distinct nodes");
        }
        if (!sorted.containsAll(bootstrap.members())) {
            throw new IllegalArgumentException("Bootstrap members " + bootstrap + " must be among the servers " + sorted);
        }
        this.servers = Collections.unmodifiableSortedSet(sorted);
        this.bootstrap = bootstrap;
        this.log = new ArrayList<>(initialLog);
        for (int i = 1; i < log.size(); i++) {
            if (log.get(i).term() < log.get(i - 1).term()) {
                throw new IllegalArgumentException("Log terms must never decrease");
            }
        }
        loadMembership();
        this.disk = config.diskDelay() > 0 ? new Disk(image()) : null;
    }

    /** The current term, role, vote, and known leader. */
    public RaftState state() {
        return new RaftState(currentTerm, role, votedFor, leader);
    }

    /** A copy of the durable log's entries after the snapshot: all of them without one. */
    public List<LogEntry> log() {
        return List.copyOf(log);
    }

    /**
     * ADR-0038: the entries after the snapshot that this server's disk holds, as a crash now would leave them with no
     * unsynced write kept; {@link #log()} without a disk.
     */
    public List<LogEntry> storedLog() {
        return disk == null ? log() : disk.synced().log();
    }

    /**
     * ADR-0038: the snapshot index this server's disk holds, as {@link #storedLog()}; {@link #snapshotIndex()} without a
     * disk.
     */
    public long storedSnapshotIndex() {
        return disk == null ? snapshotIndex() : disk.synced().snapshotIndex();
    }

    /** ADR-0038: how many of this server's writes are not durable yet; 0 without a disk. */
    public int unsyncedWrites() {
        return disk == null ? 0 : disk.pending();
    }

    /** ADR-0038: how many messages wait for this server's next sync; 0 without a disk, or when it answers early. */
    public int heldMessages() {
        return outbox.size();
    }

    /** ADR-0038: whether this server halted on a state Raft rules out; only ever when it answers before it persists. */
    public boolean halted() {
        return halted;
    }

    /**
     * ADR-0024: the reading of this server's own clock before which it holds its lease as a leader;
     * 0 when it leads without a lease bound, gave its lease up, or does not lead. A lease is volatile:
     * a server that steps down, crashes, or recovers holds none until it leads again.
     */
    public long leaseEnd() {
        return role == Role.LEADER && !leaseGivenUp ? leaseEnd : 0;
    }

    /** The durable snapshot, if this server has taken or installed one (ADR-0020). */
    public Optional<Snapshot> snapshot() {
        return Optional.ofNullable(snapshot);
    }

    /** The index of the last entry the snapshot replaces; 0 without one. */
    public long snapshotIndex() {
        return snapshot == null ? 0 : snapshot.index();
    }

    /** The index of the last entry, in the log or else in the snapshot; 0 when there is none. */
    public long lastIndex() {
        return snapshotIndex() + log.size();
    }

    public long commitIndex() {
        return commitIndex;
    }

    /**
     * Commands this incarnation executed since its latest snapshot (all of them without one), in log
     * order; ignored duplicates are absent.
     */
    public List<String> appliedCommands() {
        return List.copyOf(stateMachine);
    }

    /** Commands executed in all, those the snapshot covers included. */
    public long executedCount() {
        return snapshotExecuted + stateMachine.size();
    }

    /** The index of the last entry this incarnation applied, ignored duplicates included. */
    public long appliedIndex() {
        return lastApplied;
    }

    /** ADR-0034: this server's key-value state now, each key with its value; a copy. */
    public SortedMap<String, String> values() {
        return Collections.unmodifiableSortedMap(new TreeMap<>(values));
    }

    /**
     * ADR-0034: a server's state machine as a snapshot at its applied index would keep it: the key-value state, each
     * client's executed numbers and floor, the registered sessions, and how many commands it executed. Servers that
     * applied through the same index hold equal ones (the final-state check). Not a {@link Snapshot}, which needs an
     * index and a term of at least 1: a server that applied nothing has neither.
     */
    public record AppliedState(SortedMap<String, String> values, SortedMap<NodeId, SortedSet<Long>> sessions,
            SortedMap<NodeId, Long> floors, SortedMap<Long, RegisteredSession> registered, long executed) {
        public AppliedState {
            values = Collections.unmodifiableSortedMap(new TreeMap<>(values));
            var copied = new TreeMap<NodeId, SortedSet<Long>>();
            sessions.forEach((client, numbers) -> copied.put(client, Collections.unmodifiableSortedSet(
                    new TreeSet<>(numbers))));
            sessions = Collections.unmodifiableSortedMap(copied);
            floors = Collections.unmodifiableSortedMap(new TreeMap<>(floors));
            registered = Collections.unmodifiableSortedMap(new TreeMap<>(registered));
        }
    }

    /** ADR-0034: this server's state machine now, for the final-state check. */
    public AppliedState appliedState() {
        return new AppliedState(values, sessions.executed(), sessions.floors(), sessions.registered(), executedCount());
    }

    /** The value this server's state machine gives {@code key} now (ADR-0018), or null if nothing set it. */
    public String value(String key) {
        return values.get(key);
    }

    /** The most sequence numbers this server's state machine keeps for one client (ADR-0022). */
    public int largestSession() {
        return sessions.largest();
    }

    /** The latest membership this server knows, committed or not (ADR-0021). */
    public Membership membership() {
        return membership;
    }

    /** How many registered client sessions this server's state machine has open (ADR-0023). */
    public int liveSessions() {
        return sessions.live();
    }

    /**
     * The most registered client sessions this server's state machine had open at once, in any of its
     * incarnations (ADR-0030): a measurement, not state that a crash resets.
     */
    public int peakSessions() {
        return peakSessions;
    }

    /**
     * True for the commands of the entries servers make themselves, which no client sends: the
     * no-op, a configuration entry, and a registration (ADR-0023).
     */
    public static boolean serverMade(String command) {
        return command.equals(NOOP) || command.equals(CONFIG) || command.equals(REGISTER);
    }

    @Override
    public void onStart(NodeContext context) {
        context = gate(context);
        if (!servers.contains(context.self())) {
            throw new IllegalStateException(context.self() + " is not one of the servers " + servers);
        }
        resetElectionTimer(context);
        observe(context);
    }

    /**
     * Keeps term, vote, log, and snapshot; resets every volatile field, loads the snapshot's state,
     * then starts as a follower.
     */
    @Override
    public void onRecover(NodeContext context) {
        if (halted) {
            return; // ADR-0038: a halted server stays stopped for the rest of the run
        }
        NodeContext gated = gate(context);
        guarded(gated, () -> recover(gated));
    }

    private void recover(NodeContext context) {
        outbox.clear(); // ADR-0038: what waited for a sync was never sent
        if (disk != null) {
            restore(context);
        }
        role = Role.FOLLOWER;
        votesReceived.clear();
        leader = null;
        // ADR-0024 (corrected in v1.18): with a lease bound, this server may have echoed a leader's
        // round just before its crash, and that leader may still count the echo in its lease. The
        // server forgot when, so it counts its restart as contact: it grants no vote or pre-vote for a
        // minimum election timeout. Without a lease bound nothing relies on that promise.
        lastLeaderContact = config.leaseBound() > 0 ? context.now() : null;
        loadSnapshotState();
        nextIndex.clear();
        matchIndex.clear();
        heardSinceCheck.clear();
        awaitingCommit.clear();
        awaitingConfirmation.clear();
        awaitingRound.clear();
        probeRound = 0;
        transferTarget = null;
        clearChange();
        catchingUp.clear();
        readQueue.clear();
        readBatch.clear();
        readRequest = null;
        readsToApply.clear();
        heldWrites.clear();
        partialSnapshot = null; // ADR-0034: no server loads a partly received snapshot
        lastObserved = null;
        onStart(context);
        if (snapshot != null) {
            context.observe(new SnapshotRestored(snapshot.index(), snapshot.term()));
        }
    }

    @Override
    public void onInput(NodeContext context, MessageBody input) {
        if (halted) {
            return;
        }
        NodeContext gated = gate(context);
        guarded(gated, () -> input(gated, input));
    }

    private void input(NodeContext context, MessageBody input) {
        switch (input) {
            case ClientCommand(String command) -> {
                if (!acceptsClients()) {
                    context.observe(new CommandRejected(command, hint()));
                    return;
                }
                appendAsLeader(context, command);
                replicateToAll(context);
            }
            case TransferLeadership(NodeId target) -> startTransfer(context, target);
            case AutoTransfer _ -> startAutoTransfer(context);
            case MembershipChange change -> startChange(context, change);
            case CatchUp(NodeId server) -> startCatchUp(context, server);
            default -> throw new IllegalArgumentException("Not a client command, a transfer, a membership change, or a"
                    + " catch-up: " + input);
        }
    }

    @Override
    public void onTimer(NodeContext context, String timer) {
        if (halted) {
            return;
        }
        NodeContext gated = gate(context);
        guarded(gated, () -> timer(gated, timer));
    }

    private void timer(NodeContext context, String timer) {
        switch (timer) {
            case ELECTION_TIMER -> {
                if (role == Role.LEADER || !stands(context)) {
                    throw new IllegalStateException("Election timer fired on a " + role + " that "
                            + (stands(context) ? "leads" : "may not stand"));
                }
                if (config.preVote()) {
                    startPreVote(context);
                } else {
                    startElection(context);
                }
            }
            case HEARTBEAT_TIMER -> {
                if (role != Role.LEADER) {
                    throw new IllegalStateException("Heartbeat timer fired on a " + role);
                }
                replicateToAll(context);
                context.startTimer(HEARTBEAT_TIMER, config.heartbeatInterval());
            }
            case QUORUM_TIMER -> {
                if (role != Role.LEADER) {
                    throw new IllegalStateException("Quorum timer fired on a " + role);
                }
                checkQuorum(context);
            }
            case TRANSFER_TIMER -> {
                if (role != Role.LEADER || transferTarget == null) {
                    throw new IllegalStateException("Transfer timer fired on a " + role + " not transferring");
                }
                context.observe(new TransferAborted(currentTerm, transferTarget));
                transferTarget = null;
            }
            case CATCHUP_TIMER -> {
                if (role != Role.LEADER || learners.isEmpty() || ready) {
                    throw new IllegalStateException("Catch-up timer fired on a " + role + " catching no server up");
                }
                abortChange(context, MembershipChangeAborted.Reason.TIMEOUT);
            }
            case READ_INDEX_TIMER -> {
                if (readRequest == null) {
                    throw new IllegalStateException("Read-index timer fired with no request outstanding");
                }
                giveUpReadIndex(context);
            }
            case SYNC_TIMER -> {
                if (disk == null || !disk.dirty()) {
                    throw new IllegalStateException("Sync timer fired with nothing to sync");
                }
                sync(context);
            }
            default -> throw new IllegalArgumentException("Unknown timer " + timer);
        }
        observe(context);
    }

    @Override
    public void onMessage(NodeContext context, Message message) {
        if (halted) {
            return;
        }
        NodeContext gated = gate(context);
        guarded(gated, () -> receive(gated, message));
    }

    private void receive(NodeContext context, Message message) {
        if (message.body() instanceof ClientRequest request) {
            onClientRequest(context, message.source(), request);
            return;
        }
        if (message.body() instanceof ClientQuery query) {
            onClientQuery(context, message.source(), query);
            return;
        }
        if (message.body() instanceof RegisterClient register) {
            onRegisterClient(context, message.source(), register);
            return;
        }
        if (!(message.body() instanceof RaftMessage body)) {
            throw new IllegalArgumentException("Not a Raft message: " + message.body());
        }
        NodeId sender = message.source();
        if (!servers.contains(sender)) {
            throw new IllegalArgumentException("Message from " + sender + ", which is not a server");
        }
        // The vote lease (ADR-0021; Ongaro 2014, §4.2.3): while this server hears from a leader, it
        // neither adopts a candidate's term nor grants its vote, unless a transfer started the election.
        // With a lease bound it applies under PreVote alone too (ADR-0024, corrected in v1.18): a
        // pre-vote granted before this server echoed a leader's round must not become a vote after it.
        if ((config.voteLease() || config.leaseBound() > 0) && body instanceof RaftMessage.RequestVote request
                && !request.transfer() && hearsFromLeader(context)) {
            context.send(sender, new RaftMessage.VoteReply(currentTerm, false));
            return;
        }
        // Any newer term: adopt it, forget the old vote, and follow. A pre-vote request
        // proposes a term nobody holds yet, and a grant echoes it, so neither counts.
        if (body.term() > currentTerm && !isProposal(body)) {
            currentTerm = body.term();
            votedFor = null;
            write(context, new Disk.TermAndVote(currentTerm, null));
            stepDown(context, null);
        }
        switch (body) {
            case RaftMessage.RequestVote request -> onRequestVote(context, sender, request);
            case RaftMessage.VoteReply reply -> onVoteReply(context, sender, reply);
            case RaftMessage.PreVote request -> onPreVote(context, sender, request);
            case RaftMessage.PreVoteReply reply -> onPreVoteReply(context, sender, reply);
            case RaftMessage.AppendEntries append -> onAppendEntries(context, sender, append);
            case RaftMessage.AppendReply reply -> onAppendReply(context, sender, reply);
            case RaftMessage.TimeoutNow request -> onTimeoutNow(context, request);
            case RaftMessage.InstallSnapshot install -> onInstallSnapshot(context, sender, install);
            case RaftMessage.SnapshotReply reply -> onSnapshotReply(context, sender, reply);
            case RaftMessage.ReadIndex request -> onReadIndex(context, sender, request);
            case RaftMessage.ReadIndexReply reply -> onReadIndexReply(context, reply);
        }
        observe(context);
    }

    private void onRequestVote(NodeContext context, NodeId candidate, RaftMessage.RequestVote request) {
        var candidateLog = new LogPosition(request.lastLogIndex(), request.lastLogTerm());
        boolean grant = request.term() == currentTerm
                && (votedFor == null || votedFor.equals(candidate))
                && candidateLog.isAtLeastAsUpToDateAs(last());
        if (grant) {
            if (votedFor == null) {
                votedFor = candidate;
                write(context, new Disk.TermAndVote(currentTerm, candidate));
            }
            if (role == Role.PRE_CANDIDATE) {
                stepDown(context, null); // it now backs a candidate of its own term
            }
            resetElectionTimer(context);
        }
        context.send(candidate, new RaftMessage.VoteReply(currentTerm, grant));
    }

    private void onVoteReply(NodeContext context, NodeId voter, RaftMessage.VoteReply reply) {
        // Only grants for the election this candidate is running now; voters count once.
        if (role != Role.CANDIDATE || reply.term() != currentTerm || !reply.granted()) {
            return;
        }
        votesReceived.add(voter);
        if (hasMajority()) {
            becomeLeader(context);
        }
    }

    /**
     * Answers a pre-vote without changing anything here: not the term, not the vote,
     * not the election timer (ADR-0012). A grant needs a higher proposed term, a log at
     * least as up-to-date as ours, and no leader heard from within the minimum timeout.
     */
    private void onPreVote(NodeContext context, NodeId candidate, RaftMessage.PreVote request) {
        var candidateLog = new LogPosition(request.lastLogIndex(), request.lastLogTerm());
        boolean grant = request.term() > currentTerm
                && candidateLog.isAtLeastAsUpToDateAs(last())
                && !hearsFromLeader(context);
        context.send(candidate, new RaftMessage.PreVoteReply(grant ? request.term() : currentTerm, grant));
    }

    private void onPreVoteReply(NodeContext context, NodeId voter, RaftMessage.PreVoteReply reply) {
        // Only grants for this pre-candidate's current proposal (currentTerm + 1) count, once per
        // voter. A refusal cannot pass this check: it carries the voter's own term, which is either
        // not above ours or was adopted above (a newer term), which made this node a follower.
        if (role != Role.PRE_CANDIDATE || reply.term() != currentTerm + 1) {
            return;
        }
        votesReceived.add(voter);
        if (hasMajority()) {
            startElection(context);
        }
    }

    /**
     * ADR-0019: the leader of this term has handed this node its whole log; start an election
     * now, as if the election timer had fired, with the transfer flag (ADR-0021). Not a pre-vote:
     * the others still hear from that leader, so they would refuse one. A request from an earlier
     * term is stale, and a node that may not stand ignores it. In its own term this node can only
     * be a follower or a pre-candidate, so anything else fails.
     */
    private void onTimeoutNow(NodeContext context, RaftMessage.TimeoutNow request) {
        if (request.term() < currentTerm || !stands(context)) {
            return;
        }
        if (role == Role.LEADER || role == Role.CANDIDATE) {
            throw new IllegalStateException("A " + role + " of term " + currentTerm + " was told to time out");
        }
        startElection(context, true);
    }

    /** True for a leader, or for a node that accepted a leader's AppendEntries within the minimum timeout. */
    private boolean hearsFromLeader(NodeContext context) {
        return role == Role.LEADER || (lastLeaderContact != null
                && context.now().ticks() - lastLeaderContact.ticks() < config.electionTimeoutMin());
    }

    /** A pre-vote request, or a grant echoing it: the term is proposed, not held by anyone. */
    private static boolean isProposal(RaftMessage body) {
        return body instanceof RaftMessage.PreVote
                || (body instanceof RaftMessage.PreVoteReply(_, boolean granted) && granted);
    }

    private void onAppendEntries(NodeContext context, NodeId sender, RaftMessage.AppendEntries append) {
        if (append.term() < currentTerm) {
            // No echo: this refuses the sender as leader. Its round belongs to an older term, possibly to
            // an incarnation before a crash, and must not confirm a round of the sender's later term.
            context.send(sender, new RaftMessage.AppendReply(currentTerm, false, 0));
            return;
        }
        followLeader(context, sender);
        boolean stood = stands(context);
        // Consistency check: our log must contain the entry the leader's new entries follow.
        if (!hasEntry(append.prevLogIndex(), append.prevLogTerm())) {
            context.send(sender, new RaftMessage.AppendReply(currentTerm, false, 0, append.probe()));
            return;
        }
        long index = append.prevLogIndex();
        boolean reconfigured = false;
        for (LogEntry entry : append.entries()) {
            index++;
            if (index <= snapshotIndex()) {
                continue; // committed and compacted here, so the leader's entry is the same
            }
            if (index <= lastIndex()) {
                if (termAt(index) == entry.term()) {
                    continue; // already present; never truncate a matching entry
                }
                reconfigured |= membershipIndex >= index; // falls back to an earlier membership
                truncateFrom(context, index);
            }
            log.add(entry);
            write(context, new Disk.Append(entry));
            reconfigured |= entry.membership() != null;
        }
        if (reconfigured) {
            reloadMembership(context);
        }
        long lastNewIndex = append.prevLogIndex() + append.entries().size();
        if (append.leaderCommit() > commitIndex) {
            commitIndex = Math.max(commitIndex, Math.min(append.leaderCommit(), lastNewIndex));
            apply(context);
        }
        restand(context, stood);
        context.send(sender, new RaftMessage.AppendReply(currentTerm, true, lastNewIndex, append.probe()));
    }

    /** The sender leads this node's term: a candidate or pre-candidate steps down, and the election timer restarts. */
    private void followLeader(NodeContext context, NodeId sender) {
        if (role == Role.LEADER || (leader != null && !leader.equals(sender))) {
            throw new ImpossibleState("Two leaders in term " + currentTerm + ": "
                    + (role == Role.LEADER ? context.self() : leader) + " and " + sender);
        }
        if (role == Role.CANDIDATE || role == Role.PRE_CANDIDATE) {
            stepDown(context, sender);
        }
        leader = sender;
        lastLeaderContact = context.now();
        resetElectionTimer(context);
    }

    /**
     * ADR-0020 (Figure 5.3): a leader's snapshot is accepted like an AppendEntries of its term. If it
     * goes beyond what this node has committed, the node keeps the entries after it when its log
     * holds the snapshot's last entry, else discards its whole log, and loads the snapshot's state.
     * The reply's match index is the snapshot's index either way. A chunk (ADR-0034) is leader contact
     * too; until the last chunk completes the snapshot, the node answers how many of its records it holds.
     */
    private void onInstallSnapshot(NodeContext context, NodeId sender, RaftMessage.InstallSnapshot install) {
        if (install.term() < currentTerm) {
            context.send(sender, new RaftMessage.AppendReply(currentTerm, false, 0));
            return;
        }
        followLeader(context, sender);
        boolean stood = stands(context);
        Snapshot part = install.snapshot();
        if (part.index() > commitIndex) {
            Snapshot offered = receive(install);
            if (offered == null) {
                // An incomplete chunk changes neither the membership nor the commit index, so standing is unchanged.
                context.send(sender, new RaftMessage.SnapshotReply(currentTerm, part.index(), received(part)));
                return;
            }
            storeSnapshot(context, offered);
            loadSnapshotState();
            context.observe(new SnapshotInstalled(offered.index(), offered.term()));
            reloadMembership(context);
            answerAppliedReads(context); // the snapshot may reach a granted follower read's index
        }
        restand(context, stood);
        context.send(sender, new RaftMessage.AppendReply(currentTerm, true, part.index()));
    }

    /**
     * ADR-0034 (Figure 5.3, steps 2-4): takes a whole snapshot, or a chunk, into the partial snapshot: a chunk of the
     * snapshot it holds records of (the same index and term) only right after them, and a first chunk (offset 0) of
     * another snapshot instead of them; any other chunk changes nothing (LogCabin ignores a chunk at another offset
     * in the same way). Returns the complete snapshot once the last chunk is in, else null.
     */
    private Snapshot receive(RaftMessage.InstallSnapshot install) {
        Snapshot part = install.snapshot();
        boolean same = partialSnapshot != null && partialSnapshot.index() == part.index()
                && partialSnapshot.term() == part.term();
        if (same && install.offset() == partialSnapshot.records()) {
            partialSnapshot = partialSnapshot.append(part);
        } else if (!same && install.offset() == 0) {
            partialSnapshot = part;
        } else {
            return null; // a chunk already held, one beyond a gap, or a later chunk of another snapshot
        }
        if (!install.done()) {
            return null;
        }
        Snapshot complete = partialSnapshot;
        partialSnapshot = null;
        return complete;
    }

    /** ADR-0034: how many records of {@code part}'s snapshot this node holds: its partial snapshot's, or 0. */
    private long received(Snapshot part) {
        return partialSnapshot != null && partialSnapshot.index() == part.index() && partialSnapshot.term() == part.term()
                ? partialSnapshot.records() : 0;
    }

    /**
     * ADR-0034: a follower holds the first records of the snapshot this leader sends it in chunks. A reply of this
     * term is hearing from it, like an AppendReply (CheckQuorum, ADR-0033's choice). One that moves the transfer's
     * offset sends the chunk at the new offset at once (LogCabin: the offset is the follower's
     * {@code bytes_stored}), and is progress for a change's slowest learner once that learner holds more records
     * than it ever held since its match index last grew (ADR-0021's catch-up timer, ADR-0032's slowest learner).
     */
    private void onSnapshotReply(NodeContext context, NodeId follower, RaftMessage.SnapshotReply reply) {
        if (role != Role.LEADER || reply.term() != currentTerm || !nextIndex.containsKey(follower)) {
            return; // stale, as for an AppendReply: from an earlier term or role, or a server no longer replicated to
        }
        heardSinceCheck.add(follower); // the follower accepted this leader, as a refused AppendReply shows
        lastReply.put(follower, context.now()); // ADR-0033's "heard from lately" too
        ChunkedTransfer transfer = chunkedTransfers.get(follower);
        if (transfer == null || transfer.snapshot().index() != reply.index() || transfer.offset() == reply.received()) {
            return; // an answer to a transfer that ended, about another snapshot, or no news
        }
        if (reply.received() >= transfer.snapshot().records()) {
            throw new IllegalStateException(follower + " holds " + reply.received() + " records of a snapshot of "
                    + transfer.snapshot().records() + " without having installed it");
        }
        boolean learning = learners.contains(follower);
        long slowest = learning ? slowestLearnerRecords() : 0;
        chunkedTransfers.put(follower, new ChunkedTransfer(transfer.snapshot(), reply.received()));
        heldRecords.merge(follower, reply.received(), Math::max);
        if (learning && slowestLearnerRecords() > slowest) {
            catchUp(context, true);
            if (!nextIndex.containsKey(follower)) {
                return; // its change was aborted (records alone never end a round; kept as onAppendReply has it)
            }
        }
        sendAppendEntries(context, follower);
    }

    /**
     * ADR-0034: among the learners with the lowest match index, the fewest records any has held of a snapshot this
     * leader sends it in chunks since its match index last grew (0 for one that has held none): with
     * {@link #slowestLearner()}, the slowest learner's progress. Only while the change has learners.
     */
    private long slowestLearnerRecords() {
        long slowest = slowestLearner();
        return learners.stream().filter(learner -> matchIndex.get(learner) == slowest)
                .mapToLong(learner -> heldRecords.getOrDefault(learner, 0L)).min().orElseThrow();
    }

    private void onAppendReply(NodeContext context, NodeId follower, RaftMessage.AppendReply reply) {
        if (role != Role.LEADER || reply.term() != currentTerm || !nextIndex.containsKey(follower)) {
            return; // stale: from an earlier term or role, or from a server no longer replicated to (ADR-0021)
        }
        heardSinceCheck.add(follower); // a refusal counts too: the follower accepted this leader
        lastReply.put(follower, context.now()); // ADR-0033: so does it for an automatic transfer's choice
        confirmReads(context, follower, reply.probe());
        if (config.leaseBound() > 0) {
            echoedRounds.merge(follower, reply.probe(), Math::max);
            extendLease(context);
        }
        if (reply.success()) {
            long before = matchIndex.get(follower);
            boolean learning = learners.contains(follower);
            long slowest = learning ? slowestLearner() : 0;
            long match = Math.max(before, reply.matchIndex());
            matchIndex.put(follower, match);
            ChunkedTransfer transfer = chunkedTransfers.get(follower);
            if (transfer != null && transfer.snapshot().index() <= match) {
                chunkedTransfers.remove(follower); // ADR-0034: the follower holds what the transfer was sending
            }
            if (match > before) {
                heldRecords.remove(follower); // ADR-0034: its progress is its match index again
            }
            nextIndex.put(follower, Math.max(nextIndex.get(follower), match + 1));
            long last = lastIndex();
            advanceCommitIndex(context);
            if (role != Role.LEADER) {
                return; // it committed a membership without itself and stepped down (ADR-0021)
            }
            if (learning) {
                catchUp(context, slowestLearner() > slowest);
                if (!nextIndex.containsKey(follower)) {
                    return; // its change was aborted
                }
            }
            if (lastIndex() > last) {
                replicateToAll(context); // a configuration entry was appended (ADR-0021)
            } else if (nextIndex.get(follower) <= lastIndex()) {
                sendAppendEntries(context, follower);
            } else if (follower.equals(transferTarget)) {
                handOverIfCaughtUp(context);
            }
        } else {
            // Back off one entry and retry, never below what the follower already matches.
            nextIndex.put(follower, Math.max(matchIndex.get(follower) + 1, nextIndex.get(follower) - 1));
            sentIndex.put(follower, matchIndex.get(follower)); // ADR-0034: it may lack what this leader sent it
            sendAppendEntries(context, follower);
        }
    }

    /**
     * PreVote (ADR-0012): ask whether a majority would vote for {@code currentTerm + 1},
     * keeping the term and the vote; only a majority of grants starts the election.
     */
    private void startPreVote(NodeContext context) {
        role = Role.PRE_CANDIDATE;
        leader = null;
        votesReceived.clear();
        votesReceived.add(context.self());
        resetElectionTimer(context);
        if (hasMajority()) {
            startElection(context);
            return;
        }
        LogPosition last = last();
        long proposed = Math.incrementExact(currentTerm);
        for (NodeId peer : voters(context)) {
            context.send(peer, new RaftMessage.PreVote(proposed, last.index(), last.term()));
        }
    }

    private void startElection(NodeContext context) {
        startElection(context, false);
    }

    /**
     * Raise the term, vote for this node, and ask the other members for votes; {@code transfer}
     * marks an election a {@link RaftMessage.TimeoutNow} started (ADR-0021). The node's own vote
     * counts only if it is a member (Ongaro 2014, §4.2.2), and with a disk, persisting first, only once its disk holds
     * it (ADR-0038): a node alone in its membership then leads at its sync, not at once.
     */
    private void startElection(NodeContext context, boolean transfer) {
        currentTerm = Math.incrementExact(currentTerm);
        role = Role.CANDIDATE;
        votedFor = context.self();
        write(context, new Disk.TermAndVote(currentTerm, votedFor));
        votesReceived.clear();
        votesReceived.add(context.self());
        leader = null;
        resetElectionTimer(context);
        if (hasMajority()) {
            // ADR-0038: its own vote counts once its disk holds it; otherwise it leads at the sync.
            if (disk == null || config.persistLater() || !disk.dirty()) {
                becomeLeader(context);
            }
            return;
        }
        LogPosition last = last();
        for (NodeId peer : voters(context)) {
            context.send(peer, new RaftMessage.RequestVote(currentTerm, last.index(), last.term(), transfer));
        }
    }

    private void becomeLeader(NodeContext context) {
        role = Role.LEADER;
        leader = context.self();
        leaderSince = context.now();
        lastReply.clear();
        sentIndex.clear(); // ADR-0034: a new leadership has sent nothing yet, and starts every transfer afresh
        chunkedTransfers.clear();
        heldRecords.clear();
        context.cancelTimer(ELECTION_TIMER);
        nextIndex.clear();
        matchIndex.clear();
        for (NodeId peer : voters(context)) {
            nextIndex.put(peer, lastIndex() + 1);
            matchIndex.put(peer, 0L);
        }
        clearLease();
        appendAsLeader(context, NOOP);
        replicateToAll(context);
        context.startTimer(HEARTBEAT_TIMER, config.heartbeatInterval());
        heardSinceCheck.clear();
        if (config.checkQuorum()) {
            context.startTimer(QUORUM_TIMER, config.electionTimeoutMin());
        }
    }

    /**
     * CheckQuorum (ADR-0013): with replies from a majority (counting this leader if a member,
     * ADR-0021) since the last check, check again after another minimum timeout; otherwise step
     * down in this term, keeping the vote, so later commands are rejected instead of silently lost.
     */
    private void checkQuorum(NodeContext context) {
        var heard = new TreeSet<NodeId>(heardSinceCheck);
        heard.add(context.self());
        if (membership.isMajority(heard)) {
            heardSinceCheck.clear();
            context.startTimer(QUORUM_TIMER, config.electionTimeoutMin());
        } else {
            stepDown(context, null);
        }
    }

    /**
     * Become a follower; a former leader stops heartbeats, quorum checks, any transfer, and any
     * membership change, and needs an election timer again if it may stand.
     */
    private void stepDown(NodeContext context, NodeId newLeader) {
        if (role == Role.LEADER) {
            context.cancelTimer(HEARTBEAT_TIMER);
            context.cancelTimer(QUORUM_TIMER);
            context.cancelTimer(TRANSFER_TIMER);
            transferTarget = null;
            catchingUp.clear();
            refuseHeldWrites(context, null);
            if (pendingChange != null) {
                abortChange(context, MembershipChangeAborted.Reason.LEADERSHIP_LOST);
            }
            resetElectionTimer(context);
            nextIndex.clear();
            matchIndex.clear();
            // A leader steps down on seeing a higher term, before its successor's first message: no hint yet.
            for (PendingRead read : awaitingCommit) {
                refuse(context, read);
            }
            for (PendingRead read : awaitingConfirmation) {
                refuse(context, read);
            }
            for (PendingRead read : awaitingRound) {
                refuse(context, read);
            }
            awaitingCommit.clear();
            awaitingConfirmation.clear();
            awaitingRound.clear();
        }
        role = Role.FOLLOWER;
        votesReceived.clear();
        leader = newLeader;
    }

    /**
     * ADR-0019: a leader not already transferring, nor changing the membership (ADR-0021), hands
     * its leadership to another member. It stops accepting client operations, and tells the target
     * to time out once it is caught up; the transfer timer bounds the wait. A joint configuration, or
     * an uncommitted configuration entry of its own term, is a change in progress too (ADR-0032).
     */
    private void startTransfer(NodeContext context, NodeId target) {
        if (!servers.contains(target)) {
            throw new IllegalArgumentException("Transfer to " + target + ", which is not a server");
        }
        TransferRejected.Reason refusal = role != Role.LEADER ? TransferRejected.Reason.NOT_LEADER
                : transferBusy() ? TransferRejected.Reason.BUSY
                : target.equals(context.self()) ? TransferRejected.Reason.SELF
                : !membership.contains(target) ? TransferRejected.Reason.NOT_MEMBER : null;
        if (refusal != null) {
            context.observe(new TransferRejected(target, refusal));
            return;
        }
        transferTarget = target;
        refuseHeldWrites(context, target);
        timeoutNowSent = false;
        leaseGivenUp = true; // §6.4.1: the target's election is exempt from the vote lease (ADR-0024)
        context.observe(new TransferStarted(currentTerm, target));
        context.startTimer(TRANSFER_TIMER, config.electionTimeoutMin());
        if (matchIndex.get(target) < lastIndex()) {
            sendAppendEntries(context, target); // its reply hands over once it shows the target caught up
        }
        handOverIfCaughtUp(context);
    }

    /**
     * A leader already transferring or changing the membership (ADR-0021) accepts no transfer, named or
     * automatic; a joint configuration, or an uncommitted configuration entry of its own term, is a change in
     * progress too (ADR-0032).
     */
    private boolean transferBusy() {
        return transferTarget != null || pendingChange != null || membership.isJoint() || ownConfigurationUncommitted();
    }

    /**
     * ADR-0033: a leader that may transfer chooses its target once, now ({@link #mostCaughtUpMember}), and
     * transfers to it as to a named target; with no member to choose it refuses.
     */
    private void startAutoTransfer(NodeContext context) {
        if (role != Role.LEADER || transferBusy()) {
            context.observe(new AutoTransferRejected(role != Role.LEADER ? AutoTransferRejected.Reason.NOT_LEADER
                    : AutoTransferRejected.Reason.BUSY));
            return;
        }
        Optional<NodeId> target = mostCaughtUpMember(context);
        if (target.isEmpty()) {
            context.observe(new AutoTransferRejected(AutoTransferRejected.Reason.NO_TARGET));
            return;
        }
        startTransfer(context, target.get());
    }

    /**
     * ADR-0033 (Ongaro 2014, §3.10: "one of its available followers"): among the members of this leader's
     * membership other than itself that it heard from within the minimum election timeout, the one with the
     * highest match index; ties go to the first after this leader in server order, wrapping around. Learners
     * are not members, so none is chosen. Empty when no member qualifies.
     */
    private Optional<NodeId> mostCaughtUpMember(NodeContext context) {
        NodeId self = context.self();
        var order = new ArrayList<NodeId>(membership.members().tailSet(self));
        order.addAll(membership.members().headSet(self));
        NodeId best = null;
        for (NodeId member : order) {
            if (member.equals(self) || !heardFromLately(context, member)) {
                continue;
            }
            if (best == null || matchIndex.get(member) > matchIndex.get(best)) {
                best = member;
            }
        }
        return Optional.ofNullable(best);
    }

    /**
     * ADR-0033: this leader received an AppendReply of its term (or, since ADR-0034, a SnapshotReply) from
     * {@code member} within the minimum election timeout, or has led for less than that and heard nothing from it
     * yet.
     */
    private boolean heardFromLately(NodeContext context, NodeId member) {
        SimTime heard = lastReply.getOrDefault(member, leaderSince);
        return context.now().ticks() - heard.ticks() < config.electionTimeoutMin();
    }

    /** Step 3 of §3.10: once the target stores this leader's whole log, tell it to time out, once. */
    private void handOverIfCaughtUp(NodeContext context) {
        if (!timeoutNowSent && matchIndex.get(transferTarget) == lastIndex()) {
            timeoutNowSent = true;
            context.send(transferTarget, new RaftMessage.TimeoutNow(currentTerm));
        }
    }

    /**
     * ADR-0021: a leader with no change or transfer in progress, and in its own simple membership (ADR-0032),
     * with no configuration entry of its own uncommitted, starts a change that changes the membership, unless
     * it would remove the last member. An addition first catches the new server up from the first entry (or
     * the snapshot), in rounds, and a joint change all its new servers together (ADR-0032); a server caught up
     * ahead keeps its progress. A removal, or a joint change that adds no server, is ready at once.
     */
    private void startChange(NodeContext context, MembershipChange requested) {
        var named = switch (requested) {
            case AddServer(NodeId server) -> List.of(server);
            case RemoveServer(NodeId server) -> List.of(server);
            case JointChange(Membership target) -> List.copyOf(target.members());
        };
        for (NodeId server : named) {
            if (!servers.contains(server)) {
                throw new IllegalArgumentException("Membership change for " + server + ", which is not a server");
            }
        }
        MembershipChangeRejected.Reason refusal = role != Role.LEADER ? MembershipChangeRejected.Reason.NOT_LEADER
                : pendingChange != null || transferTarget != null || !membership.contains(context.self())
                        || membership.isJoint() || ownConfigurationUncommitted() ? MembershipChangeRejected.Reason.BUSY
                : !requested.changes(membership) ? MembershipChangeRejected.Reason.NO_CHANGE
                : requested instanceof RemoveServer && membership.size() == 1 ? MembershipChangeRejected.Reason.LAST_MEMBER
                : null;
        if (refusal != null) {
            context.observe(new MembershipChangeRejected(requested, refusal));
            return;
        }
        pendingChange = new MembershipChangeStarted(currentTerm, requested);
        context.observe(pendingChange);
        var added = switch (requested) {
            case AddServer(NodeId server) -> List.of(server);
            case RemoveServer _ -> List.<NodeId>of();
            case JointChange(Membership target) ->
                    target.incoming().stream().filter(server -> !membership.contains(server)).toList();
        };
        if (added.isEmpty()) { // a removal, or a joint change that adds no server: ready at once
            ready = true;
            if (appendConfigurationIfReady(context)) {
                replicateToAll(context);
            }
            return;
        }
        for (NodeId server : added) {
            learners.add(server);
            if (!catchingUp.contains(server)) {
                nextIndex.put(server, 1L); // the leader cannot know its log, so it starts from the beginning
                matchIndex.put(server, 0L);
            }
        }
        round = 1;
        roundStart = context.now();
        roundTarget = lastIndex();
        context.startTimer(CATCHUP_TIMER, config.electionTimeoutMin());
        for (NodeId server : added) {
            sendAppendEntries(context, server);
        }
        long last = lastIndex();
        catchUp(context, false); // a server caught up ahead may hold the round's target already
        if (lastIndex() > last) {
            replicateToAll(context);
        }
    }

    /** ADR-0032 (§4.3, p. 45): this leader's own configuration entry is not committed yet, so its change is in progress. */
    private boolean ownConfigurationUncommitted() {
        return membershipIndex > commitIndex && termAt(membershipIndex) == currentTerm;
    }

    /**
     * ADR-0032: a leader catches a server that is neither a member nor replicated to up ahead of any change,
     * as a learner that counts in no majority; it stops when it stops leading.
     */
    private void startCatchUp(NodeContext context, NodeId server) {
        if (!servers.contains(server)) {
            throw new IllegalArgumentException("Catch-up of " + server + ", which is not a server");
        }
        CatchUpRejected.Reason refusal = role != Role.LEADER ? CatchUpRejected.Reason.NOT_LEADER
                : server.equals(context.self()) || membership.contains(server) || nextIndex.containsKey(server)
                        ? CatchUpRejected.Reason.NO_CHANGE
                : null;
        if (refusal != null) {
            context.observe(new CatchUpRejected(server, refusal));
            return;
        }
        catchingUp.add(server);
        nextIndex.put(server, 1L);
        matchIndex.put(server, 0L);
        context.observe(new CatchUpStarted(currentTerm, server));
        sendAppendEntries(context, server);
    }

    /** The least any learner of the change in progress holds; only while it has learners. */
    private long slowestLearner() {
        return learners.stream().mapToLong(matchIndex::get).min().orElseThrow();
    }

    /**
     * §4.2.1: the learners' progress restarts the catch-up timer: the slowest one's, when a joint change
     * has several (ADR-0032). A round ends once every learner holds the leader's last index from the
     * round's start: within the minimum election timeout, the change is ready; otherwise the next round
     * starts, unless this was the last, which aborts the change.
     */
    private void catchUp(NodeContext context, boolean progressed) {
        if (ready) {
            return; // caught up; the configuration entry waits for a commit in this term
        }
        if (progressed) {
            context.startTimer(CATCHUP_TIMER, config.electionTimeoutMin());
        }
        while (!learners.isEmpty() && !ready && slowestLearner() >= roundTarget) {
            if (context.now().ticks() - roundStart.ticks() < config.electionTimeoutMin()) {
                ready = true;
                context.cancelTimer(CATCHUP_TIMER);
                appendConfigurationIfReady(context);
            } else if (round == CATCHUP_ROUNDS) {
                abortChange(context, MembershipChangeAborted.Reason.TIMEOUT);
            } else {
                round++;
                roundStart = context.now();
                roundTarget = lastIndex();
            }
        }
    }

    /**
     * Appends the change's configuration entry once the change is ready and an entry of this
     * term has committed (Ongaro, raft-dev, 10 July 2015). The previous configuration entry is
     * then committed too: an earlier leader appended it before this term's entries, and this
     * leader's own changes end only when theirs commit. A removed server gets no more entries.
     * Returns whether it appended.
     */
    private boolean appendConfigurationIfReady(NodeContext context) {
        if (pendingChange == null || !ready || changeIndex != 0 || termAt(commitIndex) != currentTerm) {
            return false;
        }
        if (membershipIndex > commitIndex) {
            throw new IllegalStateException("Configuration entry " + membershipIndex + " is not committed at "
                    + commitIndex);
        }
        Membership next = pendingChange.change().applyTo(membership);
        if (pendingChange.change() instanceof RemoveServer(NodeId removed) && !removed.equals(context.self())) {
            forget(removed);
        }
        learners.clear(); // an added server is a member from now on
        catchingUp.removeAll(next.members());
        changeIndex = lastIndex() + 1;
        appendAsLeader(context, LogEntry.configuration(currentTerm, next));
        return true;
    }

    /**
     * Ends the change in progress without committing it; its learners are no longer replicated to, except
     * those caught up ahead (ADR-0032).
     */
    private void abortChange(NodeContext context, MembershipChangeAborted.Reason reason) {
        context.observe(new MembershipChangeAborted(pendingChange.term(), pendingChange.change(), reason));
        context.cancelTimer(CATCHUP_TIMER);
        for (NodeId learner : learners) {
            if (!catchingUp.contains(learner)) { // one caught up ahead stays a learner (ADR-0032)
                forget(learner);
            }
        }
        clearChange();
    }

    /** A server this leader no longer replicates to: its progress, and since ADR-0034 what it sent it and its transfer. */
    private void forget(NodeId server) {
        nextIndex.remove(server);
        matchIndex.remove(server);
        sentIndex.remove(server);
        chunkedTransfers.remove(server);
        heldRecords.remove(server);
    }

    private void clearChange() {
        pendingChange = null;
        learners.clear();
        ready = false;
        changeIndex = 0;
    }

    /**
     * ADR-0032 (§4.3): once C_old,new has committed, together with an entry of this leader's term, the leader
     * appends C_new, whether it started the change or inherited it; the change it is making then ends with
     * C_new. Servers only in C_old get no more entries.
     */
    private void leaveJointConfiguration(NodeContext context) {
        Membership next = membership.leaving();
        for (NodeId server : membership.outgoing()) {
            if (!next.contains(server) && !server.equals(context.self())) {
                forget(server);
            }
        }
        if (pendingChange != null) {
            changeIndex = lastIndex() + 1;
        }
        appendAsLeader(context, LogEntry.configuration(currentTerm, next));
    }

    /** True while this node takes client operations: it leads and is not transferring. */
    private boolean acceptsClients() {
        return role == Role.LEADER && transferTarget == null;
    }

    /** Where a refused client should go: the transfer's target while transferring, else the known leader. */
    private NodeId hint() {
        return transferTarget != null ? transferTarget : leader;
    }

    /**
     * A leader appends the request, unless it names a write the leader does not have yet (ADR-0028);
     * anyone else answers with its leader hint (ADR-0016).
     */
    private void onClientRequest(NodeContext context, NodeId client, ClientRequest request) {
        if (servers.contains(client)) {
            throw new IllegalArgumentException("Client request from server " + client);
        }
        if (!acceptsClients()) {
            context.send(client, new ClientReply(request.sequence(), false, hint()));
            return;
        }
        var id = new RequestId(client, request.sequence(), request.floor(), request.session(), request.after(),
                request.seen());
        Optional<RequestId> predecessor = id.predecessor();
        if (predecessor.isPresent() && !holds(predecessor.get())) {
            heldWrites.put(predecessor.get(), new HeldWrite(id, request.command())); // a newer copy replaces an older one
            context.observe(new RequestHeld(id));
            return;
        }
        appendAsLeader(context, request.command(), id);
        for (HeldWrite next = heldWrites.remove(id.identity()); next != null;
                next = heldWrites.remove(next.request().identity())) {
            appendAsLeader(context, next.command(), next.request());
        }
        replicateToAll(context);
    }

    /**
     * ADR-0028: whether this server has the request: an entry for it in its log after the snapshot, in
     * any term, committed or not; or a record in its state machine, which covers the snapshot.
     */
    private boolean holds(RequestId request) {
        for (LogEntry entry : log) {
            if (entry.request() != null && entry.request().identity().equals(request)) {
                return true;
            }
        }
        return sessions.done(request);
    }

    /** ADR-0028: refuses every write this leader holds, with {@code hint} (null for none), in key order. */
    private void refuseHeldWrites(NodeContext context, NodeId hint) {
        for (HeldWrite held : heldWrites.values()) {
            context.send(held.request().client(), new ClientReply(held.request().sequence(), false, hint));
        }
        heldWrites.clear();
    }

    /** ADR-0023 (Figure 6.1): a leader appends the registration; anyone else refuses with its hint. */
    private void onRegisterClient(NodeContext context, NodeId client, RegisterClient request) {
        if (servers.contains(client)) {
            throw new IllegalArgumentException("Registration from server " + client);
        }
        if (!acceptsClients()) {
            context.send(client, new RegisterReply(request.sequence(), 0, hint()));
            return;
        }
        appendAsLeader(context, REGISTER, new RequestId(client, request.sequence()));
        replicateToAll(context);
    }

    /**
     * Any server answers a {@code SERIALIZABLE} query at once from its own state (ADR-0035), once it has applied the
     * index the query's client has seen (ADR-0036); until then it holds it. Otherwise a non-leader refuses with its
     * hint, unless it serves a follower read (ADR-0022). A leader answers a {@code LOCAL} query at once if it has
     * applied that index, else serves it as {@code READ_INDEX} (ADR-0036); it holds a {@code READ_INDEX} or
     * {@code FOLLOWER} one until it has committed an entry of its term (step 1 of Ongaro's §6.4) and a majority has
     * confirmed a probe round started for it (steps 2-3).
     */
    private void onClientQuery(NodeContext context, NodeId client, ClientQuery query) {
        if (servers.contains(client)) {
            throw new IllegalArgumentException("Client query from server " + client);
        }
        if (query.mode() == ReadMode.SERIALIZABLE) {
            if (lastApplied >= query.seenIndex()) {
                context.send(client, QueryReply.answer(query.sequence(), values.get(query.key()), lastApplied, hint()));
            } else {
                // ADR-0036: a follower read whose index the client named; answerAppliedReads answers it.
                var read = new FollowerRead(client, query);
                read.readIndex = query.seenIndex();
                readsToApply.add(read);
                context.observe(new QueryHeld(client, query.sequence(), query.mode(), query.seenIndex(), lastApplied));
            }
            return;
        }
        if (query.mode() == ReadMode.FOLLOWER && role != Role.LEADER) {
            serveAtFollower(context, client, query);
            return;
        }
        if (!acceptsClients()) {
            context.send(client, QueryReply.refused(query.sequence(), hint()));
            return;
        }
        var read = new PendingRead(client, query, null);
        if (query.mode() == ReadMode.LOCAL && lastApplied >= query.seenIndex()) {
            answer(context, read);
            return;
        }
        if (query.mode() == ReadMode.LOCAL) {
            // ADR-0036: this leader has applied less than its client has seen, so it confirms its leadership first.
            context.observe(new QueryHeld(client, query.sequence(), query.mode(), query.seenIndex(), lastApplied));
        }
        if (termAt(commitIndex) != currentTerm) {
            awaitingCommit.add(read);
        } else {
            serve(context, List.of(read));
        }
    }

    /**
     * After a commit in this term: a {@code LEASE} query is answered at once while this leader holds
     * its lease (ADR-0024) and has applied the index its client has seen (ADR-0036); every other read has its index
     * fixed now (step 2) and waits for a round.
     */
    private void serve(NodeContext context, List<PendingRead> reads) {
        var probed = new ArrayList<PendingRead>();
        for (PendingRead read : reads) {
            if (read.forwarded == null && read.query.mode() == ReadMode.LEASE && holdsLease(context)) {
                if (lastApplied >= read.query.seenIndex()) {
                    answer(context, read, true);
                    continue;
                }
                context.observe(new QueryHeld(read.client, read.query.sequence(), read.query.mode(),
                        read.query.seenIndex(), lastApplied));
            }
            read.readIndex = commitIndex;
            probed.add(read);
        }
        if (!probed.isEmpty()) {
            probeOrQueue(context, probed);
        }
    }

    /**
     * ADR-0027: with read batching, reads served while a round is outstanding wait for the next one. The
     * outstanding round is first judged again against the current membership, which may have shrunk since
     * its last echo, to this leader alone at the extreme; the reads wait only if it is still outstanding.
     * Without batching every read starts a round of its own, as before.
     */
    private void probeOrQueue(NodeContext context, List<PendingRead> reads) {
        if (config.batchReads() && !awaitingConfirmation.isEmpty()) {
            confirmReads(context, context.self(), 0);
            if (!awaitingConfirmation.isEmpty()) {
                awaitingRound.addAll(reads);
                return;
            }
        }
        startProbe(context, reads);
    }

    /** Whether this leader may answer a lease read now: its lease, which it has not given up, still runs. */
    private boolean holdsLease(NodeContext context) {
        return context.now().ticks() < leaseEnd();
    }

    /** ADR-0024: each broadcast starts a round at this leader's own reading. */
    private void startLeaseRound(NodeContext context) {
        probeRound++;
        roundStarts.put(probeRound, context.now().ticks());
        extendLease(context);
    }

    /**
     * Figure 6.3: the lease runs for {@link RaftConfig#leaseTicks()} from the start of the latest
     * round a majority echoed, this leader counting with its newest round; starts before it are no
     * longer needed. Every round a reply can echo has a start: a ReadIndex round is followed at once
     * by a broadcast round, whose number the messages carry. An echoed round whose start is gone
     * extends nothing, so the lease never shrinks.
     */
    private void extendLease(NodeContext context) {
        var rounds = new TreeSet<Long>(echoedRounds.values());
        rounds.add(probeRound);
        for (long round : rounds.descendingSet()) {
            var echoed = new TreeSet<NodeId>();
            echoed.add(context.self());
            echoedRounds.forEach((peer, latest) -> {
                if (latest >= round) {
                    echoed.add(peer);
                }
            });
            if (membership.isMajority(echoed)) {
                Long start = roundStarts.get(round);
                if (start != null) {
                    leaseEnd = start + config.leaseTicks();
                    roundStarts.headMap(round).clear();
                }
                return;
            }
        }
    }

    /** A new leader starts without a lease: nothing echoed, nothing given up. */
    private void clearLease() {
        roundStarts.clear();
        echoedRounds.clear();
        leaseEnd = 0;
        leaseGivenUp = false;
    }

    /**
     * Step 3: start a new round for these reads, whose read index was fixed when they were served (step 2),
     * and send it to every peer.
     */
    private void startProbe(NodeContext context, List<PendingRead> reads) {
        probeRound++;
        for (PendingRead read : reads) {
            read.round = probeRound;
            awaitingConfirmation.add(read);
        }
        confirmReads(context, context.self(), 0); // answers at once when this leader alone is a majority
        if (!awaitingConfirmation.isEmpty()) {
            replicateToAll(context);
        }
    }

    /**
     * A reply in this leader's term echoing round {@code probe} confirms every waiting query of
     * that round or earlier; a query confirmed by a majority, counting this leader if a member
     * (ADR-0021), is answered; once no read waits for a round, the reads that waited for the next one
     * get it (ADR-0027).
     */
    private void confirmReads(NodeContext context, NodeId peer, long probe) {
        var answered = new ArrayList<PendingRead>();
        for (PendingRead read : awaitingConfirmation) {
            if (read.round <= probe) {
                read.confirmed.add(peer);
            }
            var confirmed = new TreeSet<NodeId>(read.confirmed);
            confirmed.add(context.self());
            if (membership.isMajority(confirmed)) {
                answered.add(read);
            }
        }
        awaitingConfirmation.removeAll(answered);
        for (PendingRead read : answered) {
            answer(context, read);
        }
        if (awaitingConfirmation.isEmpty() && !awaitingRound.isEmpty()) {
            var next = List.copyOf(awaitingRound);
            awaitingRound.clear(); // before startProbe, whose own confirmReads may answer at once
            startProbe(context, next);
        }
    }

    /**
     * Steps 4 and 5: this leader applies as it commits, so its state is already at the read index. A
     * follower's request is answered with the read index instead, for the follower to apply.
     */
    private void answer(NodeContext context, PendingRead read) {
        answer(context, read, false);
    }

    /** {@code underLease}: answered at once under this leader's lease (ADR-0024). */
    private void answer(NodeContext context, PendingRead read, boolean underLease) {
        if (lastApplied < read.readIndex) {
            throw new IllegalStateException("Applied index " + lastApplied + " is behind read index " + read.readIndex);
        }
        if (read.forwarded != null) {
            context.send(read.client, new RaftMessage.ReadIndexReply(currentTerm, read.forwarded, true, read.readIndex));
            return;
        }
        String value = values.get(read.query.key());
        context.send(read.client, underLease
                ? QueryReply.answerUnderLease(read.query.sequence(), value, lastApplied, context.self())
                : QueryReply.answer(read.query.sequence(), value, lastApplied, context.self()));
    }

    /** A read this leader can no longer serve: a client's query, or a follower's request, is refused. */
    private void refuse(NodeContext context, PendingRead read) {
        if (read.forwarded != null) {
            context.send(read.client, new RaftMessage.ReadIndexReply(currentTerm, read.forwarded, false, 0));
        } else {
            context.send(read.client, QueryReply.refused(read.query.sequence(), null));
        }
    }

    /**
     * ADR-0022 (Ongaro 2014, §6.4): a follower that knows its leader serves a follower read by asking
     * for a read index; anyone else refuses with its hint.
     */
    private void serveAtFollower(NodeContext context, NodeId client, ClientQuery query) {
        if (role != Role.FOLLOWER || leader == null) {
            context.send(client, QueryReply.refused(query.sequence(), hint()));
            return;
        }
        readQueue.add(new FollowerRead(client, query));
        requestReadIndex(context);
    }

    /**
     * Unless a request is outstanding, asks the leader for a read index for every waiting follower
     * read, naming the request after the first. An index chosen before a read arrived could miss
     * writes acknowledged before it, so reads that arrive meanwhile wait for the next request. A
     * server that no longer follows a known leader refuses the waiting reads instead.
     */
    private void requestReadIndex(NodeContext context) {
        if (readRequest != null || readQueue.isEmpty()) {
            return;
        }
        if (role != Role.FOLLOWER || leader == null) {
            refuseFollowerReads(context, readQueue);
            return;
        }
        readBatch.addAll(readQueue);
        readQueue.clear();
        FollowerRead first = readBatch.getFirst();
        readRequest = new RequestId(first.client, first.query.sequence());
        context.send(leader, new RaftMessage.ReadIndex(currentTerm, readRequest));
        context.startTimer(READ_INDEX_TIMER, config.electionTimeoutMin());
    }

    /**
     * The leader's side: a follower's request from this leader's term is held like one of its own
     * {@code READ_INDEX} queries; from an earlier term, or while not accepting client operations, it
     * is refused.
     */
    private void onReadIndex(NodeContext context, NodeId follower, RaftMessage.ReadIndex request) {
        if (request.term() < currentTerm || !acceptsClients()) {
            context.send(follower, new RaftMessage.ReadIndexReply(currentTerm, request.read(), false, 0));
            return;
        }
        var read = new PendingRead(follower, null, request.read());
        if (termAt(commitIndex) != currentTerm) {
            awaitingCommit.add(read);
        } else {
            serve(context, List.of(read));
        }
    }

    /**
     * The follower's side: a grant stays valid whatever happened since (ADR-0022, item 10), so its
     * reads wait until the index is applied (step 4); a refusal refuses them. Then the reads that
     * waited go out in the next request.
     */
    private void onReadIndexReply(NodeContext context, RaftMessage.ReadIndexReply reply) {
        if (readRequest == null || !readRequest.equals(reply.read())) {
            return; // the answer to a request given up
        }
        context.cancelTimer(READ_INDEX_TIMER);
        readRequest = null;
        if (reply.granted()) {
            for (FollowerRead read : readBatch) {
                read.readIndex = reply.readIndex();
                readsToApply.add(read);
            }
            readBatch.clear();
            answerAppliedReads(context);
        } else {
            refuseFollowerReads(context, readBatch);
        }
        requestReadIndex(context);
    }

    /** The read-index timer: the request went unanswered, so its reads are refused and the waiting ones sent. */
    private void giveUpReadIndex(NodeContext context) {
        readRequest = null;
        refuseFollowerReads(context, readBatch);
        requestReadIndex(context);
    }

    /** Refuses these follower reads with this server's hint, and forgets them. */
    private void refuseFollowerReads(NodeContext context, List<FollowerRead> reads) {
        for (FollowerRead read : reads) {
            context.send(read.client, QueryReply.refused(read.query.sequence(), hint()));
        }
        reads.clear();
    }

    /**
     * Steps 4 and 5 at a follower: a granted read whose index this server has applied is answered from its own state,
     * with its leader as hint; so is a held {@code SERIALIZABLE} query, with this server's hint (ADR-0036).
     */
    private void answerAppliedReads(NodeContext context) {
        var answered = new ArrayList<FollowerRead>();
        for (FollowerRead read : readsToApply) {
            if (read.readIndex <= lastApplied) {
                context.send(read.client, QueryReply.answer(read.query.sequence(), values.get(read.query.key()),
                        lastApplied, read.query.mode() == ReadMode.SERIALIZABLE ? hint() : leader));
                answered.add(read);
            }
        }
        readsToApply.removeAll(answered);
    }

    private void appendAsLeader(NodeContext context, String command) {
        appendAsLeader(context, command, null);
    }

    private void appendAsLeader(NodeContext context, String command, RequestId request) {
        appendAsLeader(context, new LogEntry(currentTerm, command, request));
    }

    /**
     * Appends an entry of this term; a configuration entry's membership takes effect at once (ADR-0021).
     * With a session timeout, the entry carries this leader's reading, or the time of the entry before
     * it if that is later, so the log's time never runs backwards (ADR-0023, ADR-0024).
     */
    private void appendAsLeader(NodeContext context, LogEntry entry) {
        log.add(config.sessionTimeout() > 0 ? entry.at(Math.max(context.now().ticks(), lastTime())) : entry);
        write(context, new Disk.Append(log.getLast()));
        context.observe(new EntryAppended(lastIndex(), currentTerm, entry.command(), entry.membership()));
        if (entry.membership() != null) {
            membership = entry.membership();
            membershipIndex = lastIndex();
            context.observe(new MembershipAdopted(membershipIndex, membership));
        }
        advanceCommitIndex(context);
    }

    /** The time of the last entry, or of the snapshot's last entry once the log is empty; 0 without either. */
    private long lastTime() {
        return !log.isEmpty() ? log.getLast().time() : snapshot == null ? 0 : snapshot.time();
    }

    /**
     * To every server this leader replicates to: the other members, and its learners (ADR-0021,
     * ADR-0032). With a lease bound, each such broadcast is a new round (ADR-0024).
     */
    private void replicateToAll(NodeContext context) {
        if (config.leaseBound() > 0) {
            startLeaseRound(context);
        }
        for (NodeId peer : List.copyOf(nextIndex.keySet())) {
            sendAppendEntries(context, peer);
        }
    }

    /**
     * Entries from the peer's nextIndex (at most a batch), after the entry they must follow; the
     * snapshot instead when the peer needs entries it replaced (ADR-0020), whole or a chunk of it
     * (ADR-0034). With {@link RaftConfig#snapshotAnchor()}, entries anchored at the snapshot instead of
     * the snapshot for a peer {@link #anchorsAtSnapshot} trusts to hold its last entry (ADR-0034).
     */
    private void sendAppendEntries(NodeContext context, NodeId peer) {
        if (nextIndex.get(peer) <= snapshotIndex() && !anchorsAtSnapshot(context, peer)) {
            sendSnapshot(context, peer);
            return;
        }
        long previous = Math.max(nextIndex.get(peer) - 1, snapshotIndex()); // anchored at the snapshot, if below it
        int from = Math.toIntExact(previous - snapshotIndex());
        int to = Math.min(log.size(), from + MAX_ENTRIES_PER_MESSAGE);
        var entries = List.copyOf(log.subList(from, to));
        long probe = config.leaseBound() > 0 || !awaitingConfirmation.isEmpty() ? probeRound : 0;
        sentIndex.merge(peer, previous + entries.size(), Math::max);
        context.send(peer, new RaftMessage.AppendEntries(currentTerm, previous, termAt(previous), entries, commitIndex,
                probe));
    }

    /**
     * ADR-0034: whether a peer whose next entry the snapshot replaced is one reply behind rather than far behind:
     * this leader already sent it the snapshot's last entry in this term, has had no refusal from it since (a refusal
     * sets {@code sentIndex} back to its match index, below the snapshot), and heard from it within the minimum
     * election timeout. Its acknowledgement is then most likely on its way, and an AppendEntries anchored at the
     * snapshot's index and term passes its consistency check if it holds that entry; if not, it refuses, and the
     * snapshot follows.
     */
    private boolean anchorsAtSnapshot(NodeContext context, NodeId peer) {
        return config.snapshotAnchor() && sentIndex.getOrDefault(peer, 0L) >= snapshotIndex()
                && heardFromLately(context, peer);
    }

    /**
     * The snapshot to a peer that needs it: whole in one message (ADR-0020), or with {@link RaftConfig#snapshotChunk()}
     * the next chunk of the snapshot this leader is sending it (ADR-0034). Once the peer holds part of a snapshot, the
     * transfer keeps it, as LogCabin does, until the peer has it all or no longer needs it; a transfer the peer holds
     * nothing of yet takes this leader's latest snapshot (a refinement of LogCabin's rule).
     */
    private void sendSnapshot(NodeContext context, NodeId peer) {
        if (config.snapshotChunk() == 0) {
            context.send(peer, new RaftMessage.InstallSnapshot(currentTerm, snapshot));
            return;
        }
        ChunkedTransfer transfer = chunkedTransfers.get(peer);
        if (transfer == null || transfer.snapshot().index() < nextIndex.get(peer)
                || (transfer.offset() == 0 && transfer.snapshot().index() != snapshotIndex())) {
            transfer = new ChunkedTransfer(snapshot, 0);
            chunkedTransfers.put(peer, transfer);
        }
        int records = transfer.snapshot().records();
        int from = Math.toIntExact(transfer.offset());
        int to = Math.min(records, from + config.snapshotChunk());
        context.send(peer, new RaftMessage.InstallSnapshot(currentTerm, transfer.snapshot().slice(from, to), from,
                to == records));
    }

    /**
     * Commit the highest entry of the current term stored on a majority of the membership,
     * counting this leader if a member (Raft section 5.4.2; ADR-0021). Earlier-term entries commit
     * only underneath it.
     */
    private void advanceCommitIndex(NodeContext context) {
        for (long n = lastIndex(); n > commitIndex && termAt(n) == currentTerm; n--) {
            var stored = new TreeSet<NodeId>();
            if (storesDurably(n)) {
                stored.add(context.self());
            }
            for (var peer : matchIndex.entrySet()) {
                if (peer.getValue() >= n) {
                    stored.add(peer.getKey());
                }
            }
            if (membership.isMajority(stored)) {
                commitIndex = n;
                apply(context);
                if (!awaitingCommit.isEmpty()) {
                    var reads = List.copyOf(awaitingCommit);
                    awaitingCommit.clear();
                    serve(context, reads);
                }
                afterCommit(context);
                return;
            }
        }
    }

    /**
     * ADR-0021: a committed joint configuration is left (ADR-0032); the change whose configuration entry
     * committed ends; a leader outside its committed membership steps down (§4.2.2); and a change waiting
     * for a commit in this term appends its entry.
     */
    private void afterCommit(NodeContext context) {
        if (membership.isJoint() && membershipIndex <= commitIndex) {
            leaveJointConfiguration(context);
        }
        if (pendingChange != null && changeIndex != 0 && changeIndex <= commitIndex) {
            context.observe(new MembershipChangeCommitted(pendingChange.term(), pendingChange.change(), changeIndex));
            clearChange();
        }
        if (!membership.contains(context.self()) && membershipIndex <= commitIndex) {
            stepDown(context, null);
            return;
        }
        appendConfigurationIfReady(context);
    }

    /**
     * Apply committed entries in index order. First the sessions the entry's time leaves idle too
     * long expire (ADR-0023). A registration opens its client's session, unless it is a copy of the
     * registration of a session still open, which it then names (ADR-0030); one that would open a
     * session beyond {@link RaftConfig#maxSessions()} first evicts the least recently used. A request
     * its session has already executed, or that lies below the session's floor, is ignored (ADR-0016,
     * ADR-0022); one in a session without a record does not run. The leader that appended a request's entry, which
     * is an entry of its own term, answers the client. Then compact, if the threshold is reached.
     */
    private void apply(NodeContext context) {
        while (lastApplied < commitIndex) {
            long index = ++lastApplied;
            LogEntry entry = entryAt(index);
            sessions.expire(entry.time(), config.sessionTimeout())
                    .forEach((session, client) -> context.observe(new SessionExpired(index, client, session)));
            RequestId request = entry.request();
            Sessions.Verdict verdict = Sessions.Verdict.RUNS;
            long session = 0;
            if (entry.command().equals(REGISTER)) {
                var registration = sessions.register(index, request, entry.time(), config.maxSessions());
                registration.evicted().forEach((evicted, client) ->
                        context.observe(new SessionExpired(index, client, evicted, true)));
                session = registration.session();
                verdict = session == index ? Sessions.Verdict.RUNS : Sessions.Verdict.DUPLICATE;
                peakSessions = Math.max(peakSessions, sessions.live());
            } else if (request != null) {
                verdict = sessions.execute(request, entry.time(), index);
            }
            if (verdict == Sessions.Verdict.RUNS) {
                stateMachine.add(entry.command());
                KeyValue.apply(values, entry.command());
            }
            context.observe(EntryApplied.of(index, entry, verdict == Sessions.Verdict.DUPLICATE,
                    verdict == Sessions.Verdict.EXPIRED));
            if (request != null && role == Role.LEADER && entry.term() == currentTerm) {
                context.send(request.client(), entry.command().equals(REGISTER)
                        ? new RegisterReply(request.sequence(), session, context.self())
                        : verdict == Sessions.Verdict.EXPIRED ? ClientReply.sessionExpired(request.sequence(), context.self())
                        : ClientReply.success(request.sequence(), context.self(), request.seen().isPresent() ? index : 0));
            }
        }
        answerAppliedReads(context);
        compactIfDue(context);
    }

    /**
     * ADR-0020: once {@link RaftConfig#snapshotThreshold()} entries were applied since the last
     * snapshot, take one at the applied index and discard every entry up to it.
     */
    private void compactIfDue(NodeContext context) {
        if (config.snapshotThreshold() == 0 || lastApplied - snapshotIndex() < config.snapshotThreshold()) {
            return;
        }
        var taken = Snapshot.of(lastApplied, termAt(lastApplied), values, sessions.executed(), sessions.floors(),
                sessions.registered(), executedCount(), configurationAt(lastApplied), entryAt(lastApplied).time());
        storeSnapshot(context, taken);
        snapshotExecuted = taken.executed();
        stateMachine.clear();
        context.observe(new SnapshotTaken(taken.index(), taken.term()));
    }

    /** The state machine as the snapshot left it (empty without one), applied and committed through its index. */
    private void loadSnapshotState() {
        values.clear();
        sessions.clear();
        stateMachine.clear();
        if (snapshot != null) {
            values.putAll(snapshot.values());
            sessions.load(snapshot);
            peakSessions = Math.max(peakSessions, sessions.live());
        }
        snapshotExecuted = snapshot == null ? 0 : snapshot.executed();
        commitIndex = snapshotIndex();
        lastApplied = snapshotIndex();
    }

    /** The membership of the latest configuration entry at or below {@code index}, kept or compacted; null if none. */
    private Membership configurationAt(long index) {
        for (long i = index; i > snapshotIndex(); i--) {
            if (entryAt(i).membership() != null) {
                return entryAt(i).membership();
            }
        }
        return snapshot == null ? null : snapshot.membership();
    }

    /** The latest membership in the log, else the snapshot's, else the bootstrap's, and where it comes from. */
    private void loadMembership() {
        for (long index = lastIndex(); index > snapshotIndex(); index--) {
            if (entryAt(index).membership() != null) {
                membership = entryAt(index).membership();
                membershipIndex = index;
                return;
            }
        }
        boolean fromSnapshot = snapshot != null && snapshot.membership() != null;
        membership = fromSnapshot ? snapshot.membership() : bootstrap;
        membershipIndex = fromSnapshot ? snapshot.index() : 0;
    }

    /** Loads the membership again after the log or snapshot changed, observing it if it changed. */
    private void reloadMembership(NodeContext context) {
        Membership before = membership;
        long beforeIndex = membershipIndex;
        loadMembership();
        if (!membership.equals(before) || membershipIndex != beforeIndex) {
            context.observe(new MembershipAdopted(membershipIndex, membership));
        }
    }

    /**
     * Whether this server may start elections (ADR-0021): it knows a membership, and is a member
     * or does not know that membership to be committed. Until then a server outside its own
     * membership may still be needed to elect a leader, but it does not count its own vote
     * (Ongaro 2014, §4.2.2).
     */
    private boolean stands(NodeContext context) {
        return !membership.isEmpty() && (membership.contains(context.self()) || membershipIndex > commitIndex);
    }

    /** A follower whose standing changed while handling a message starts or cancels its election timer. */
    private void restand(NodeContext context, boolean stood) {
        if (stands(context) != stood) {
            resetElectionTimer(context);
        }
    }

    /**
     * Whether this log holds the entry at {@code index} with {@code term}. An index below the
     * snapshot is committed here, so a leader's entry there is the same one.
     */
    private boolean hasEntry(long index, long term) {
        return index < snapshotIndex() || (index <= lastIndex() && termAt(index) == term);
    }

    /** The entry at {@code index}; one the snapshot replaced, or beyond the log, is an invalid request. */
    private LogEntry entryAt(long index) {
        if (index <= snapshotIndex() || index > lastIndex()) {
            throw new IllegalStateException("No entry " + index + " in a log holding " + (snapshotIndex() + 1) + ".."
                    + lastIndex());
        }
        return log.get(Math.toIntExact(index - snapshotIndex() - 1));
    }

    /** The term at {@code index}: the snapshot's at its own index (0 at 0 without one), else the entry's. */
    private long termAt(long index) {
        if (index == snapshotIndex()) {
            return snapshot == null ? 0 : snapshot.term();
        }
        return entryAt(index).term();
    }

    /** The position of the last entry, in the log or else in the snapshot. */
    LogPosition last() {
        return lastIndex() == 0 ? LogPosition.EMPTY : new LogPosition(lastIndex(), termAt(lastIndex()));
    }

    /** Drop the entry at {@code index} and everything after it; committed entries are never dropped. */
    private void truncateFrom(NodeContext context, long index) {
        if (index <= commitIndex) {
            throw new ImpossibleState("Refusing to truncate committed entry " + index);
        }
        log.subList(Math.toIntExact(index - snapshotIndex() - 1), log.size()).clear();
        write(context, new Disk.Truncate(index));
    }

    /**
     * Stores {@code stored} as this server's snapshot and drops the entries it covers: those after its last entry stay
     * when the log holds that entry (a compaction, or a leader's snapshot of a prefix of this log), and the whole log
     * goes otherwise (Figure 5.3). One write to the disk (ADR-0038).
     */
    private void storeSnapshot(NodeContext context, Snapshot stored) {
        if (stored.index() <= lastIndex() && termAt(stored.index()) == stored.term()) {
            log.subList(0, Math.toIntExact(stored.index() - snapshotIndex())).clear();
        } else {
            log.clear();
        }
        snapshot = stored;
        write(context, new Disk.Install(stored));
    }

    /** ADR-0038: the durable state in memory, as the disk should hold it once synced. */
    private Disk.Image image() {
        return new Disk.Image(currentTerm, votedFor, snapshot, log);
    }

    /** ADR-0038: records a change to the durable state on the disk, if any; the first write since a sync starts one. */
    private void write(NodeContext context, Disk.Write write) {
        if (disk != null && disk.write(write)) {
            context.startTimer(SYNC_TIMER, config.diskDelay());
        }
    }

    /**
     * ADR-0038: the sync completes. Every write so far is durable; the messages held for it leave, in order; a leader
     * that counts itself only for synced entries (§10.2.1) may now commit more; and a candidate whose own vote, now
     * synced, is a majority of its membership leads.
     */
    private void sync(NodeContext context) {
        disk.sync(image());
        var held = List.copyOf(outbox);
        outbox.clear();
        for (HeldMessage message : held) {
            context.send(message.destination(), message.body());
        }
        if (role == Role.LEADER && !config.persistLater()) {
            advanceCommitIndex(context);
        }
        if (role == Role.CANDIDATE && hasMajority()) {
            becomeLeader(context);
        }
    }

    /**
     * §10.2.1 (ADR-0038): whether this leader counts itself as storing the entry at {@code index} of its term: once
     * its disk holds the entry; at once without a disk, or when it answers before it persists.
     */
    private boolean storesDurably(long index) {
        return disk == null || config.persistLater() || disk.synced().holds(index, termAt(index));
    }

    /**
     * ADR-0038: after a crash, the durable state is what the disk holds, with none of the unsynced writes or, with
     * torn writes, a prefix of them of a length drawn uniformly from none to all; observed when there were any.
     */
    private void restore(NodeContext context) {
        int unsynced = disk.pending();
        if (unsynced == 0) {
            return;
        }
        int kept = config.tornWrites() ? Math.toIntExact(context.drawDisk(unsynced + 1L)) : 0;
        Disk.Image restored = disk.restore(kept);
        currentTerm = restored.term();
        votedFor = restored.vote();
        snapshot = restored.snapshot();
        log.clear();
        log.addAll(restored.log());
        context.observe(new DiskRestored(kept, unsynced - kept, currentTerm, votedFor, lastIndex()));
        reloadMembership(context);
    }

    /** ADR-0038: with a disk and the rule that a server persists before it answers, a context that holds its sends. */
    private NodeContext gate(NodeContext context) {
        return disk == null || config.persistLater() || context instanceof Gate ? context : new Gate(context);
    }

    /**
     * ADR-0038 (item 6): runs a callback. A server that answers before it persists halts when the callback meets one of
     * the two states Raft rules out that lost writes can lead it into ({@link ImpossibleState}); every other failure,
     * and under the rule or without a disk every failure, fails the run.
     */
    private void guarded(NodeContext context, Runnable callback) {
        if (!config.persistLater()) {
            callback.run();
            return;
        }
        try {
            callback.run();
        } catch (ImpossibleState impossible) {
            halt(context, impossible);
        }
    }

    /** ADR-0038: stops for the rest of the run, noting the check's message: no timers, no role, nothing more done. */
    private void halt(NodeContext context, ImpossibleState impossible) {
        halted = true;
        for (String timer : List.of(ELECTION_TIMER, HEARTBEAT_TIMER, QUORUM_TIMER, TRANSFER_TIMER, CATCHUP_TIMER,
                READ_INDEX_TIMER, SYNC_TIMER)) {
            context.cancelTimer(timer);
        }
        role = Role.FOLLOWER;
        leader = null;
        context.observe(new Halted(impossible.getMessage()));
        observe(context);
    }

    /**
     * ADR-0038 (item 6): a state Raft rules out, met at one of two checks: a second leader in this server's term
     * ({@code followLeader}) and a committed entry to truncate ({@code truncateFrom}). A server answering before it
     * persists halts on it; any other server fails the run, as on every other failure.
     */
    static final class ImpossibleState extends IllegalStateException {
        private static final long serialVersionUID = 1L;

        ImpossibleState(String message) {
            super(message);
        }
    }

    /**
     * ADR-0038 (Figure 3.1: persistent state is "Updated on stable storage before responding to RPCs"): this server's
     * context, holding every message it sends while it has unsynced writes until they are synced.
     */
    private final class Gate implements NodeContext {
        private final NodeContext inner;

        private Gate(NodeContext inner) {
            this.inner = inner;
        }

        @Override
        public NodeId self() {
            return inner.self();
        }

        @Override
        public SimTime now() {
            return inner.now();
        }

        @Override
        public List<NodeId> neighbors() {
            return inner.neighbors();
        }

        @Override
        public void send(NodeId destination, MessageBody body) {
            if (disk.dirty()) {
                outbox.add(new HeldMessage(destination, body));
            } else {
                inner.send(destination, body);
            }
        }

        @Override
        public void startTimer(String name, long delayTicks) {
            inner.startTimer(name, delayTicks);
        }

        @Override
        public void cancelTimer(String name) {
            inner.cancelTimer(name);
        }

        @Override
        public long draw(long bound) {
            return inner.draw(bound);
        }

        @Override
        public long drawDisk(long bound) {
            return inner.drawDisk(bound);
        }

        @Override
        public void observe(Observation observation) {
            inner.observe(observation);
        }
    }

    private boolean hasMajority() {
        return membership.isMajority(votesReceived);
    }

    /**
     * A fresh timeout drawn uniformly from [min, max] on this node's own stream; none, and no
     * draw, for a node that may not stand (ADR-0021).
     */
    private void resetElectionTimer(NodeContext context) {
        if (!stands(context)) {
            context.cancelTimer(ELECTION_TIMER);
            return;
        }
        long spread = config.electionTimeoutMax() - config.electionTimeoutMin() + 1;
        context.startTimer(ELECTION_TIMER, config.electionTimeoutMin() + context.draw(spread));
    }

    /** The members other than this node: whom it asks for votes (ADR-0021). */
    private List<NodeId> voters(NodeContext context) {
        return membership.members().stream().filter(member -> !member.equals(context.self())).toList();
    }

    private void observe(NodeContext context) {
        RaftState current = state();
        if (!current.equals(lastObserved)) {
            context.observe(current);
            lastObserved = current;
        }
    }
}
