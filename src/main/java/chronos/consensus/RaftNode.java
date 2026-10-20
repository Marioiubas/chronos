package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Message;
import chronos.network.NodeBehavior;
import chronos.network.NodeContext;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Objects;
import java.util.TreeSet;

/**
 * One Raft server for fixed membership: leader election and heartbeats (v0.3,
 * ADR-0008), following the election rules of the Raft paper's Figure 2.
 *
 * <p>The role is a field, not a subclass, because one server changes role without
 * changing identity. Durable state (term, vote, log) is kept apart from volatile
 * state (role, votes received, known leader) so that crash recovery can later keep
 * the first and reset the second. Invalid states fail explicitly instead of being
 * patched over. A {@link RaftState} observation is recorded on every change.
 */
public final class RaftNode implements NodeBehavior {
    public static final String ELECTION_TIMER = "election";
    public static final String HEARTBEAT_TIMER = "heartbeat";

    private final RaftConfig config;
    private final List<NodeId> members;

    // Durable state ("persistent state on all servers" in Figure 2).
    private long currentTerm;
    private NodeId votedFor;
    private final List<LogEntry> log;

    // Volatile state.
    private Role role = Role.FOLLOWER;
    private final TreeSet<NodeId> votesReceived = new TreeSet<>();
    private NodeId leader;
    private RaftState lastObserved;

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

    @Override
    public void onStart(NodeContext context) {
        if (!members.contains(context.self())) {
            throw new IllegalStateException(context.self() + " is not a cluster member");
        }
        resetElectionTimer(context);
        observe(context);
    }

    @Override
    public void onTimer(NodeContext context, String timer) {
        switch (timer) {
            case ELECTION_TIMER -> startElection(context);
            case HEARTBEAT_TIMER -> {
                if (role != Role.LEADER) {
                    throw new IllegalStateException("Heartbeat timer fired on a " + role);
                }
                sendHeartbeats(context);
                context.startTimer(HEARTBEAT_TIMER, config.heartbeatInterval());
            }
            default -> throw new IllegalArgumentException("Unknown timer " + timer);
        }
        observe(context);
    }

    @Override
    public void onMessage(NodeContext context, Message message) {
        if (!(message.body() instanceof RaftMessage body)) {
            throw new IllegalArgumentException("Not a Raft message: " + message.body());
        }
        NodeId sender = message.source();
        if (!members.contains(sender)) {
            throw new IllegalArgumentException("Message from non-member " + sender);
        }
        // Any newer term: adopt it, forget the old vote, and follow.
        if (body.term() > currentTerm) {
            currentTerm = body.term();
            votedFor = null;
            stepDown(context, null);
        }
        switch (body) {
            case RaftMessage.RequestVote request -> onRequestVote(context, sender, request);
            case RaftMessage.VoteReply reply -> onVoteReply(context, sender, reply);
            case RaftMessage.AppendEntries append -> onAppendEntries(context, sender, append);
            case RaftMessage.AppendReply _ -> { /* replication replies are handled in v0.4 */ }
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

    private void onAppendEntries(NodeContext context, NodeId sender, RaftMessage.AppendEntries append) {
        if (append.term() < currentTerm) {
            context.send(sender, new RaftMessage.AppendReply(currentTerm, false, 0));
            return;
        }
        if (role == Role.LEADER || (leader != null && !leader.equals(sender))) {
            throw new IllegalStateException("Two leaders in term " + currentTerm + ": "
                    + (role == Role.LEADER ? context.self() : leader) + " and " + sender);
        }
        if (role == Role.CANDIDATE) {
            stepDown(context, sender);
        }
        leader = sender;
        resetElectionTimer(context);
        // v0.3 heartbeats carry no entries; the log-consistency check arrives with replication in v0.4.
        context.send(sender, new RaftMessage.AppendReply(currentTerm, true, LogPosition.lastOf(log).index()));
    }

    private void startElection(NodeContext context) {
        if (role == Role.LEADER) {
            throw new IllegalStateException("A leader's election timer fired");
        }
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
        sendHeartbeats(context);
        context.startTimer(HEARTBEAT_TIMER, config.heartbeatInterval());
    }

    /** Become a follower; a former leader stops heartbeats and needs an election timer again. */
    private void stepDown(NodeContext context, NodeId newLeader) {
        if (role == Role.LEADER) {
            context.cancelTimer(HEARTBEAT_TIMER);
            resetElectionTimer(context);
        }
        role = Role.FOLLOWER;
        votesReceived.clear();
        leader = newLeader;
    }

    private void sendHeartbeats(NodeContext context) {
        LogPosition last = LogPosition.lastOf(log);
        for (NodeId peer : peers(context)) {
            context.send(peer, new RaftMessage.AppendEntries(currentTerm, last.index(), last.term(), List.of(), 0));
        }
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
