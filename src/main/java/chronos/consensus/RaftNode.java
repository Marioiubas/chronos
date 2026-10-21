package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.NodeBehavior;
import chronos.network.NodeContext;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Objects;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * One Raft server for fixed membership, following the Raft paper's Figure 2: leader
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
 * <p>A leader handed a {@link TransferLeadership} (v1.8, ADR-0019; Ongaro 2014, §3.10) stops
 * accepting client operations, refusing them with the target as hint; catches the target up;
 * and sends it one {@link RaftMessage.TimeoutNow}, which makes the target start an election at
 * once, without a pre-vote. If the transfer has not ended after the minimum election timeout,
 * the leader aborts it and accepts client operations again. Observations:
 * {@link TransferStarted}, {@link TransferAborted}, and {@link TransferRejected}.
 */
public final class RaftNode implements NodeBehavior {
    public static final String ELECTION_TIMER = "election";
    public static final String HEARTBEAT_TIMER = "heartbeat";
    /** A leader's CheckQuorum period; started only with {@link RaftConfig#checkQuorum()}. */
    public static final String QUORUM_TIMER = "quorum";
    /** How long a leader waits for its transfer to end before aborting it (ADR-0019). */
    public static final String TRANSFER_TIMER = "transfer";
    /** Command a new leader appends so entries from earlier terms can commit through it (Raft section 8). */
    public static final String NOOP = "noop";
    /** Upper bound on entries per AppendEntries; the rest follow on the next exchange. */
    static final int MAX_ENTRIES_PER_MESSAGE = 16;

    private final RaftConfig config;
    private final List<NodeId> members;

    // Durable state ("persistent state on all servers" in Figure 2): survives crash and recovery.
    private long currentTerm;
    private NodeId votedFor;
    private final List<LogEntry> log;

    // Volatile state: onRecover resets all of it.
    private Role role = Role.FOLLOWER;
    /** Votes as a candidate, or pre-votes as a pre-candidate; each phase starts it afresh. */
    private final TreeSet<NodeId> votesReceived = new TreeSet<>();
    private NodeId leader;
    /** When this node last accepted a leader's AppendEntries; null if never (this incarnation). */
    private SimTime lastLeaderContact;
    private long commitIndex;
    private long lastApplied;
    private final List<String> stateMachine = new ArrayList<>();
    /** Each client's executed sequence numbers: part of the state machine, rebuilt by applying the log. */
    private final TreeMap<NodeId, TreeSet<Long>> sessions = new TreeMap<>();
    private final TreeMap<NodeId, Long> nextIndex = new TreeMap<>();
    private final TreeMap<NodeId, Long> matchIndex = new TreeMap<>();
    /** Peers whose AppendReply of this leader's term arrived since its last quorum check; each leadership starts it empty. */
    private final TreeSet<NodeId> heardSinceCheck = new TreeSet<>();
    /** READ_INDEX queries waiting for this leader's first commit in its term. */
    private final List<PendingRead> awaitingCommit = new ArrayList<>();
    /** READ_INDEX queries waiting for a majority to confirm their probe round. */
    private final List<PendingRead> awaitingConfirmation = new ArrayList<>();
    /** The latest probe round this incarnation started; rounds only grow. */
    private long probeRound;
    /** The member this leader is handing its leadership to; null when not transferring. */
    private NodeId transferTarget;
    /**
     * Whether the current transfer's {@link RaftMessage.TimeoutNow} has gone out; it is sent once.
     * Read only while {@link #transferTarget} is set, and each transfer starts it afresh.
     */
    private boolean timeoutNowSent;
    private RaftState lastObserved;

    /** A query a leader holds until it may answer: who asked, its round, its read index, and who confirmed it. */
    private static final class PendingRead {
        private final NodeId client;
        private final ClientQuery query;
        private long round;
        private long readIndex;
        private final TreeSet<NodeId> confirmed = new TreeSet<>();

        private PendingRead(NodeId client, ClientQuery query) {
            this.client = client;
            this.query = query;
        }
    }

    public RaftNode(RaftConfig config, Collection<NodeId> members) {
        this(config, members, List.of());
    }

    /** Starts with an existing durable log; its terms must never decrease. */
    public RaftNode(RaftConfig config, Collection<NodeId> members, List<LogEntry> initialLog) {
        this.config = Objects.requireNonNull(config, "config");
        var sorted = new TreeSet<NodeId>(members);
        if (sorted.isEmpty() || sorted.size() != members.size()) {
            throw new IllegalArgumentException("Members must be a non-empty set of distinct nodes");
        }
        this.members = List.copyOf(sorted);
        this.log = new ArrayList<>(initialLog);
        for (int i = 1; i < log.size(); i++) {
            if (log.get(i).term() < log.get(i - 1).term()) {
                throw new IllegalArgumentException("Log terms must never decrease");
            }
        }
    }

    /** The current term, role, vote, and known leader. */
    public RaftState state() {
        return new RaftState(currentTerm, role, votedFor, leader);
    }

    /** A copy of the durable log. */
    public List<LogEntry> log() {
        return List.copyOf(log);
    }

    public long commitIndex() {
        return commitIndex;
    }

    /** Commands applied to this incarnation's state machine, in log order; ignored duplicates are absent. */
    public List<String> appliedCommands() {
        return List.copyOf(stateMachine);
    }

    /** The index of the last entry this incarnation applied, ignored duplicates included. */
    public long appliedIndex() {
        return lastApplied;
    }

    @Override
    public void onStart(NodeContext context) {
        if (!members.contains(context.self())) {
            throw new IllegalStateException(context.self() + " is not a cluster member");
        }
        resetElectionTimer(context);
        observe(context);
    }

    /** Keeps term, vote, and log; resets every volatile field, then starts as a follower. */
    @Override
    public void onRecover(NodeContext context) {
        role = Role.FOLLOWER;
        votesReceived.clear();
        leader = null;
        lastLeaderContact = null;
        commitIndex = 0;
        lastApplied = 0;
        stateMachine.clear();
        sessions.clear();
        nextIndex.clear();
        matchIndex.clear();
        heardSinceCheck.clear();
        awaitingCommit.clear();
        awaitingConfirmation.clear();
        probeRound = 0;
        transferTarget = null;
        lastObserved = null;
        onStart(context);
    }

    @Override
    public void onInput(NodeContext context, MessageBody input) {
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
            default -> throw new IllegalArgumentException("Not a client command or a transfer: " + input);
        }
    }

    @Override
    public void onTimer(NodeContext context, String timer) {
        switch (timer) {
            case ELECTION_TIMER -> {
                if (role == Role.LEADER) {
                    throw new IllegalStateException("A leader's election timer fired");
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
            default -> throw new IllegalArgumentException("Unknown timer " + timer);
        }
        observe(context);
    }

    @Override
    public void onMessage(NodeContext context, Message message) {
        if (message.body() instanceof ClientRequest request) {
            onClientRequest(context, message.source(), request);
            return;
        }
        if (message.body() instanceof ClientQuery query) {
            onClientQuery(context, message.source(), query);
            return;
        }
        if (!(message.body() instanceof RaftMessage body)) {
            throw new IllegalArgumentException("Not a Raft message: " + message.body());
        }
        NodeId sender = message.source();
        if (!members.contains(sender)) {
            throw new IllegalArgumentException("Message from non-member " + sender);
        }
        // Any newer term: adopt it, forget the old vote, and follow. A pre-vote request
        // proposes a term nobody holds yet, and a grant echoes it, so neither counts.
        if (body.term() > currentTerm && !isProposal(body)) {
            currentTerm = body.term();
            votedFor = null;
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
        }
        observe(context);
    }

    private void onRequestVote(NodeContext context, NodeId candidate, RaftMessage.RequestVote request) {
        var candidateLog = new LogPosition(request.lastLogIndex(), request.lastLogTerm());
        boolean grant = request.term() == currentTerm
                && (votedFor == null || votedFor.equals(candidate))
                && candidateLog.isAtLeastAsUpToDateAs(LogPosition.lastOf(log));
        if (grant) {
            votedFor = candidate;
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
                && candidateLog.isAtLeastAsUpToDateAs(LogPosition.lastOf(log))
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
     * now, as if the election timer had fired. Not a pre-vote: the others still hear from that
     * leader, so they would refuse one. A request from an earlier term is stale. In its own term
     * this node can only be a follower or a pre-candidate, so anything else fails.
     */
    private void onTimeoutNow(NodeContext context, RaftMessage.TimeoutNow request) {
        if (request.term() < currentTerm) {
            return;
        }
        if (role == Role.LEADER || role == Role.CANDIDATE) {
            throw new IllegalStateException("A " + role + " of term " + currentTerm + " was told to time out");
        }
        startElection(context);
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
            context.send(sender, new RaftMessage.AppendReply(currentTerm, false, 0, append.probe()));
            return;
        }
        if (role == Role.LEADER || (leader != null && !leader.equals(sender))) {
            throw new IllegalStateException("Two leaders in term " + currentTerm + ": "
                    + (role == Role.LEADER ? context.self() : leader) + " and " + sender);
        }
        if (role == Role.CANDIDATE || role == Role.PRE_CANDIDATE) {
            stepDown(context, sender);
        }
        leader = sender;
        lastLeaderContact = context.now();
        resetElectionTimer(context);
        // Consistency check: our log must contain the entry the leader's new entries follow.
        if (!hasEntry(append.prevLogIndex(), append.prevLogTerm())) {
            context.send(sender, new RaftMessage.AppendReply(currentTerm, false, 0, append.probe()));
            return;
        }
        long index = append.prevLogIndex();
        for (LogEntry entry : append.entries()) {
            index++;
            if (index <= log.size()) {
                if (termAt(index) == entry.term()) {
                    continue; // already present; never truncate a matching entry
                }
                truncateFrom(index);
            }
            log.add(entry);
        }
        long lastNewIndex = append.prevLogIndex() + append.entries().size();
        if (append.leaderCommit() > commitIndex) {
            commitIndex = Math.max(commitIndex, Math.min(append.leaderCommit(), lastNewIndex));
            apply(context);
        }
        context.send(sender, new RaftMessage.AppendReply(currentTerm, true, lastNewIndex, append.probe()));
    }

    private void onAppendReply(NodeContext context, NodeId follower, RaftMessage.AppendReply reply) {
        if (role != Role.LEADER || reply.term() != currentTerm) {
            return; // stale reply from an earlier term or role
        }
        heardSinceCheck.add(follower); // a refusal counts too: the follower accepted this leader
        confirmReads(context, follower, reply.probe());
        if (reply.success()) {
            long match = Math.max(matchIndex.get(follower), reply.matchIndex());
            matchIndex.put(follower, match);
            nextIndex.put(follower, Math.max(nextIndex.get(follower), match + 1));
            advanceCommitIndex(context);
            if (nextIndex.get(follower) <= log.size()) {
                sendAppendEntries(context, follower);
            } else if (follower.equals(transferTarget)) {
                handOverIfCaughtUp(context);
            }
        } else {
            // Back off one entry and retry, never below what the follower already matches.
            nextIndex.put(follower, Math.max(matchIndex.get(follower) + 1, nextIndex.get(follower) - 1));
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
        LogPosition last = LogPosition.lastOf(log);
        long proposed = Math.incrementExact(currentTerm);
        for (NodeId peer : peers(context)) {
            context.send(peer, new RaftMessage.PreVote(proposed, last.index(), last.term()));
        }
    }

    private void startElection(NodeContext context) {
        currentTerm = Math.incrementExact(currentTerm);
        role = Role.CANDIDATE;
        votedFor = context.self();
        votesReceived.clear();
        votesReceived.add(context.self());
        leader = null;
        resetElectionTimer(context);
        if (hasMajority()) {
            becomeLeader(context);
            return;
        }
        LogPosition last = LogPosition.lastOf(log);
        for (NodeId peer : peers(context)) {
            context.send(peer, new RaftMessage.RequestVote(currentTerm, last.index(), last.term()));
        }
    }

    private void becomeLeader(NodeContext context) {
        role = Role.LEADER;
        leader = context.self();
        context.cancelTimer(ELECTION_TIMER);
        nextIndex.clear();
        matchIndex.clear();
        for (NodeId peer : peers(context)) {
            nextIndex.put(peer, log.size() + 1L);
            matchIndex.put(peer, 0L);
        }
        appendAsLeader(context, NOOP);
        replicateToAll(context);
        context.startTimer(HEARTBEAT_TIMER, config.heartbeatInterval());
        heardSinceCheck.clear();
        if (config.checkQuorum()) {
            context.startTimer(QUORUM_TIMER, config.electionTimeoutMin());
        }
    }

    /**
     * CheckQuorum (ADR-0013): with replies from a majority (counting this leader) since the
     * last check, check again after another minimum timeout; otherwise step down in this
     * term, keeping the vote, so later commands are rejected instead of silently lost.
     */
    private void checkQuorum(NodeContext context) {
        if ((heardSinceCheck.size() + 1) * 2 > members.size()) {
            heardSinceCheck.clear();
            context.startTimer(QUORUM_TIMER, config.electionTimeoutMin());
        } else {
            stepDown(context, null);
        }
    }

    /**
     * Become a follower; a former leader stops heartbeats, quorum checks, and any transfer, and
     * needs an election timer again.
     */
    private void stepDown(NodeContext context, NodeId newLeader) {
        if (role == Role.LEADER) {
            context.cancelTimer(HEARTBEAT_TIMER);
            context.cancelTimer(QUORUM_TIMER);
            context.cancelTimer(TRANSFER_TIMER);
            transferTarget = null;
            resetElectionTimer(context);
            nextIndex.clear();
            matchIndex.clear();
            // A leader steps down on seeing a higher term, before its successor's first message: no hint yet.
            for (PendingRead read : awaitingCommit) {
                context.send(read.client, QueryReply.refused(read.query.sequence(), null));
            }
            for (PendingRead read : awaitingConfirmation) {
                context.send(read.client, QueryReply.refused(read.query.sequence(), null));
            }
            awaitingCommit.clear();
            awaitingConfirmation.clear();
        }
        role = Role.FOLLOWER;
        votesReceived.clear();
        leader = newLeader;
    }

    /**
     * ADR-0019: a leader not already transferring hands its leadership to another member. It
     * stops accepting client operations, and tells the target to time out once it is caught up;
     * the transfer timer bounds the wait.
     */
    private void startTransfer(NodeContext context, NodeId target) {
        if (!members.contains(target)) {
            throw new IllegalArgumentException("Transfer to non-member " + target);
        }
        TransferRejected.Reason refusal = role != Role.LEADER ? TransferRejected.Reason.NOT_LEADER
                : transferTarget != null ? TransferRejected.Reason.BUSY
                : target.equals(context.self()) ? TransferRejected.Reason.SELF : null;
        if (refusal != null) {
            context.observe(new TransferRejected(target, refusal));
            return;
        }
        transferTarget = target;
        timeoutNowSent = false;
        context.observe(new TransferStarted(currentTerm, target));
        context.startTimer(TRANSFER_TIMER, config.electionTimeoutMin());
        if (matchIndex.get(target) < log.size()) {
            sendAppendEntries(context, target); // its reply hands over once it shows the target caught up
        }
        handOverIfCaughtUp(context);
    }

    /** Step 3 of §3.10: once the target stores this leader's whole log, tell it to time out, once. */
    private void handOverIfCaughtUp(NodeContext context) {
        if (!timeoutNowSent && matchIndex.get(transferTarget) == log.size()) {
            timeoutNowSent = true;
            context.send(transferTarget, new RaftMessage.TimeoutNow(currentTerm));
        }
    }

    /** True while this node takes client operations: it leads and is not transferring. */
    private boolean acceptsClients() {
        return role == Role.LEADER && transferTarget == null;
    }

    /** Where a refused client should go: the transfer's target while transferring, else the known leader. */
    private NodeId hint() {
        return transferTarget != null ? transferTarget : leader;
    }

    /** A leader appends the request; anyone else answers with its leader hint (ADR-0016). */
    private void onClientRequest(NodeContext context, NodeId client, ClientRequest request) {
        if (members.contains(client)) {
            throw new IllegalArgumentException("Client request from member " + client);
        }
        if (!acceptsClients()) {
            context.send(client, new ClientReply(request.sequence(), false, hint()));
            return;
        }
        appendAsLeader(context, request.command(), new RequestId(client, request.sequence()));
        replicateToAll(context);
    }

    /**
     * A non-leader refuses with its hint. A leader answers a {@code LOCAL} query at once, and
     * holds a {@code READ_INDEX} one until it has committed an entry of its term (step 1 of
     * Ongaro's §6.4) and a majority has confirmed a probe round started for it (steps 2-3).
     */
    private void onClientQuery(NodeContext context, NodeId client, ClientQuery query) {
        if (members.contains(client)) {
            throw new IllegalArgumentException("Client query from member " + client);
        }
        if (!acceptsClients()) {
            context.send(client, QueryReply.refused(query.sequence(), hint()));
            return;
        }
        var read = new PendingRead(client, query);
        if (query.mode() == ReadMode.LOCAL) {
            answer(context, read);
        } else if (termAt(commitIndex) != currentTerm) {
            awaitingCommit.add(read);
        } else {
            startProbe(context, List.of(read));
        }
    }

    /** Steps 2 and 3: note the commit index, start a new round, and send it to every peer. */
    private void startProbe(NodeContext context, List<PendingRead> reads) {
        probeRound++;
        for (PendingRead read : reads) {
            read.round = probeRound;
            read.readIndex = commitIndex;
            awaitingConfirmation.add(read);
        }
        confirmReads(context, context.self(), 0); // answers at once when this leader alone is a majority
        if (!awaitingConfirmation.isEmpty()) {
            replicateToAll(context);
        }
    }

    /**
     * A reply in this leader's term echoing round {@code probe} confirms every waiting query of
     * that round or earlier; a query confirmed by a majority, counting this leader, is answered.
     */
    private void confirmReads(NodeContext context, NodeId peer, long probe) {
        var answered = new ArrayList<PendingRead>();
        for (PendingRead read : awaitingConfirmation) {
            if (read.round <= probe) {
                read.confirmed.add(peer);
            }
            if ((read.confirmed.size() + 1) * 2 > members.size()) {
                answered.add(read);
            }
        }
        awaitingConfirmation.removeAll(answered);
        for (PendingRead read : answered) {
            answer(context, read);
        }
    }

    /** Steps 4 and 5: this leader applies as it commits, so its state is already at the read index. */
    private void answer(NodeContext context, PendingRead read) {
        if (lastApplied < read.readIndex) {
            throw new IllegalStateException("Applied index " + lastApplied + " is behind read index " + read.readIndex);
        }
        context.send(read.client, QueryReply.answer(read.query.sequence(), KeyValue.valueOf(stateMachine, read.query.key()),
                lastApplied, context.self()));
    }

    private void appendAsLeader(NodeContext context, String command) {
        appendAsLeader(context, command, null);
    }

    private void appendAsLeader(NodeContext context, String command, RequestId request) {
        log.add(new LogEntry(currentTerm, command, request));
        context.observe(new EntryAppended(log.size(), currentTerm, command));
        advanceCommitIndex(context);
    }

    private void replicateToAll(NodeContext context) {
        for (NodeId peer : peers(context)) {
            sendAppendEntries(context, peer);
        }
    }

    /** Entries from the peer's nextIndex (at most a batch), after the entry they must follow. */
    private void sendAppendEntries(NodeContext context, NodeId peer) {
        long previous = nextIndex.get(peer) - 1;
        int from = Math.toIntExact(previous);
        int to = Math.min(log.size(), from + MAX_ENTRIES_PER_MESSAGE);
        var entries = List.copyOf(log.subList(from, to));
        long probe = awaitingConfirmation.isEmpty() ? 0 : probeRound;
        context.send(peer, new RaftMessage.AppendEntries(currentTerm, previous, termAt(previous), entries, commitIndex,
                probe));
    }

    /**
     * Commit the highest entry of the current term stored on a majority, counting this
     * leader (Raft section 5.4.2). Earlier-term entries commit only underneath it.
     */
    private void advanceCommitIndex(NodeContext context) {
        for (long n = log.size(); n > commitIndex && termAt(n) == currentTerm; n--) {
            long stored = 1;
            for (long match : matchIndex.values()) {
                if (match >= n) {
                    stored++;
                }
            }
            if (stored * 2 > members.size()) {
                commitIndex = n;
                apply(context);
                if (!awaitingCommit.isEmpty()) {
                    var reads = List.copyOf(awaitingCommit);
                    awaitingCommit.clear();
                    startProbe(context, reads);
                }
                return;
            }
        }
    }

    /**
     * Apply committed entries in index order. A request its client's session has already
     * executed is ignored (ADR-0016). The leader that appended a request's entry, which is an
     * entry of its own term, answers the client.
     */
    private void apply(NodeContext context) {
        while (lastApplied < commitIndex) {
            lastApplied++;
            LogEntry entry = log.get(Math.toIntExact(lastApplied - 1));
            RequestId request = entry.request();
            boolean duplicate = request != null
                    && !sessions.computeIfAbsent(request.client(), client -> new TreeSet<>()).add(request.sequence());
            if (!duplicate) {
                stateMachine.add(entry.command());
            }
            context.observe(new EntryApplied(lastApplied, entry.term(), entry.command(), request, duplicate));
            if (request != null && role == Role.LEADER && entry.term() == currentTerm) {
                context.send(request.client(), new ClientReply(request.sequence(), true, context.self()));
            }
        }
    }

    private boolean hasEntry(long index, long term) {
        return index == 0 || (index <= log.size() && termAt(index) == term);
    }

    private long termAt(long index) {
        return index == 0 ? 0 : log.get(Math.toIntExact(index - 1)).term();
    }

    /** Drop the entry at {@code index} and everything after it; committed entries are never dropped. */
    private void truncateFrom(long index) {
        if (index <= commitIndex) {
            throw new IllegalStateException("Refusing to truncate committed entry " + index);
        }
        log.subList(Math.toIntExact(index - 1), log.size()).clear();
    }

    private boolean hasMajority() {
        return votesReceived.size() * 2 > members.size();
    }

    /** A fresh timeout drawn uniformly from [min, max] on this node's own stream. */
    private void resetElectionTimer(NodeContext context) {
        long spread = config.electionTimeoutMax() - config.electionTimeoutMin() + 1;
        context.startTimer(ELECTION_TIMER, config.electionTimeoutMin() + context.draw(spread));
    }

    private List<NodeId> peers(NodeContext context) {
        return members.stream().filter(member -> !member.equals(context.self())).toList();
    }

    private void observe(NodeContext context) {
        RaftState current = state();
        if (!current.equals(lastObserved)) {
            context.observe(current);
            lastObserved = current;
        }
    }
}
