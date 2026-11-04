package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.NodeBehavior;
import chronos.network.NodeContext;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.Locale;
import java.util.Objects;
import java.util.Optional;
import java.util.OptionalLong;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * A client of the cluster on its own node (ADR-0016). It performs its operations in order from
 * tick {@code start}: first to the first server, then wherever answers point it. A success for
 * an operation completes it; a refusal from the server it asked, or no answer within
 * {@code timeout} ticks, leads to a retry (or, at most once, to giving up). Answers to
 * operations no longer outstanding are ignored. It is never a member, keeps no state on disk,
 * and does not recover from a crash.
 *
 * <p>Since v1.7 (ADR-0018) an operation {@code ?key} reads a key, in the client's
 * {@link ReadMode}; every other operation is a write command. A read is retried in every mode,
 * with a new sequence number, because it changes nothing. A scenario may hand the client
 * further operations as {@link ClientCommand} input; they queue behind the ones in progress.
 *
 * <p>Since v1.11 (ADR-0022) its {@link ClientPolicy} says how it works. With a window above 1 it
 * keeps that many operations outstanding, each in a slot with its own retry timer, and sends
 * with each write its acknowledged floor. With {@link ReadMode#FOLLOWER}, and since ADR-0035
 * {@link ReadMode#SERIALIZABLE}, each read goes first to the policy's home server. A window of 1 behaves exactly as
 * before.
 *
 * <p>Since v1.12 (ADR-0023) a client whose policy has a {@link SessionPolicy} registers at its start
 * tick, retrying like a write, and starts its operations once registered; its writes then name its
 * session. Each keep-alive interval that passes with nothing outstanding, it sends a keep-alive,
 * which is not retried: an unanswered one only moves its guess at the leader. Until it is answered, its
 * number holds the floor that writes carry, since it may still be appended (corrected before v1.19). Told its session
 * expired, it stops, abandoning every operation it has not finished and any handed to it later, or
 * registers again and resends its outstanding operations in the new session.
 *
 * <p>Since v1.17 (ADR-0028) a client whose policy asks for FIFO order names, with each write it
 * sends, the current number of the write it issued just before while that one has no success;
 * registering again, it resends its outstanding operations in the order it issued them; and it
 * completes a write only on a success of its current session.
 *
 * <p>Since v1.19 (ADR-0030) a client whose session policy is {@link SessionPolicy#retried()} sends every
 * attempt of one registration with the number of the first, so the servers can tell a copy from a new
 * registration, and retries a keep-alive like an exactly-once write: with its number, one at a time, under
 * {@link #KEEPALIVE_RETRY_TIMER}, to the hint after a refusal and to the next server after the timeout,
 * until a success or an answer that the session expired. Since it may still be appended after a refusal,
 * its number holds the floor until a success or the session's loss.
 *
 * <p>Since v1.25 (ADR-0036) a client whose policy tracks what it has {@link ClientPolicy#seen() seen} keeps the highest
 * log index any answer has given it: a success of one of its requests, which then names the index its entry ran at,
 * or an answered read, at the index it was read at. It raises it with every such answer it receives, late ones
 * included, and sends it with every query, write, and keep-alive. Servers answer its reads only from a state at
 * least that far, so a read reflects every write of its own whose success it had heard, and never goes back from a
 * state it had read, before it sent the query (Ongaro 2014, §6.4.1, p. 75). Registrations carry nothing.
 */
public final class RaftClient implements NodeBehavior {
    /** Fires once, at the start tick. */
    public static final String START_TIMER = "start";
    /** The retry timeout of the outstanding request, for a client with a window of 1. */
    public static final String REQUEST_TIMER = "request";
    /** The retry timeout of an outstanding registration (ADR-0023). */
    public static final String REGISTER_TIMER = "register";
    /** Fires every keep-alive interval while the client holds a session (ADR-0023). */
    public static final String KEEPALIVE_TIMER = "keepalive";
    /** The retry timeout of an outstanding keep-alive, only with {@link SessionPolicy#retried()} (ADR-0030). */
    public static final String KEEPALIVE_RETRY_TIMER = "keepalive-retry";

    /** What the client does when a request is refused or unanswered. */
    public enum Mode {
        /** Never retries: a refusal or a timeout abandons the command. */
        AT_MOST_ONCE,
        /** Retries with a new sequence number, so the cluster cannot tell a retry from a new command. */
        AT_LEAST_ONCE,
        /** Retries with the same sequence number, so the sessions ignore a second appearance. */
        EXACTLY_ONCE;

        /** {@code at-most-once}, {@code at-least-once}, or {@code exactly-once}. */
        public String label() {
            return name().toLowerCase(Locale.ROOT).replace('_', '-');
        }

        /** The mode with this label. */
        public static Mode parse(String label) {
            for (Mode mode : values()) {
                if (mode.label().equals(label)) {
                    return mode;
                }
            }
            throw new IllegalArgumentException("Expected at-most-once, at-least-once, or exactly-once but got " + label);
        }
    }

    /** The prefix of an operation that reads a key. */
    public static final String READ_PREFIX = "?";

    /** What became of an operation so far (ADR-0022), as the laboratory shows it. */
    public enum Outcome {
        /** Not started: it waits for a free slot or the start tick. */
        WAITING,
        /** Sent, with no success yet. */
        OUTSTANDING,
        /** A write acknowledged, or a read answered. */
        COMPLETED,
        /** A write given up at most once, or any operation of a client that stopped after its session expired. */
        ABANDONED
    }

    /** An operation in progress, in its slot: its current sequence number, attempts, and where it went. */
    private static final class Outstanding {
        private final int operation;
        private final int slot;
        private long sequence;
        private int attempts;
        /** The tick it was first sent at. */
        private long invokedAt;
        /** The server its latest request went to. */
        private NodeId target;
        /** Where its next request goes. */
        private NodeId next;

        private Outstanding(int operation, int slot) {
            this.operation = operation;
            this.slot = slot;
        }
    }

    private final List<NodeId> servers;
    private final List<String> operations;
    private final ClientPolicy policy;

    /** Whether the client performs operations yet: from its start tick, or at once if it had none. */
    private boolean begun;
    /** The first operation not started yet; {@code operations.size()} when all have started. */
    private int nextOperation;
    private long nextSequence = 1;
    /** The operations in progress, by slot from 1 to the window. */
    private final TreeMap<Integer, Outstanding> slots = new TreeMap<>();
    /** Which operation each sequence number was for. */
    private final TreeMap<Long, Integer> operationOf = new TreeMap<>();
    /**
     * Sequence numbers of writes, and of keep-alives, sent without an answer yet: the lowest is the floor
     * (ADR-0022). A keep-alive goes through the log with a number of its own, so the floor must not pass it while
     * it may still be appended (Ongaro 2014, §6.3: "the lowest sequence number for which it has not yet received a
     * response"). A keep-alive leaves on a success, or, without retries, on a refusal from the server it was sent
     * to, which appended nothing; it is never sent again. A retried one stays through refusals (ADR-0030).
     */
    private final TreeSet<Long> unanswered = new TreeSet<>();
    /** The client's guess at the leader, where writes and leader reads go. */
    private NodeId guess;
    /** How each finished operation ended, by position; a read's answer too. */
    private final TreeMap<Integer, Outcome> finished = new TreeMap<>();
    private final TreeMap<Integer, QueryAnswered> answers = new TreeMap<>();
    /** The registered session the client works in (ADR-0023); 0 before it registers, after it lost one, or never. */
    private long session;
    /** The first sequence number of the current session: an answer to an earlier number is about an older one. */
    private long sessionSince;
    /** Whether a registration is outstanding; its latest attempt's number, where that went, and attempts so far. */
    private boolean registering;
    private long registerSequence;
    private NodeId registerTarget;
    private int registerAttempts;
    /** Whether the client stopped after its session expired: it starts nothing more. */
    private boolean stopped;
    /** The latest keep-alive without an answer, and where it went; 0 when none. */
    private long keepAliveSequence;
    private NodeId keepAliveTarget;
    /** ADR-0036: the highest log index an answer has given this client; 0 before any. Sent only when it tracks. */
    private long seen;

    /** A client with one operation at a time whose reads, if any, are linearizable. */
    public RaftClient(List<NodeId> servers, List<String> operations, Mode mode, long start, long timeout) {
        this(servers, operations, ClientPolicy.of(mode, start, timeout));
    }

    /** A client with one operation at a time reading at the leader in {@code readMode}. */
    public RaftClient(List<NodeId> servers, List<String> operations, Mode mode, ReadMode readMode, long start,
            long timeout) {
        this(servers, operations, ClientPolicy.of(mode, start, timeout).withReads(readMode));
    }

    public RaftClient(List<NodeId> servers, List<String> operations, ClientPolicy policy) {
        this.servers = List.copyOf(new TreeSet<>(servers));
        if (this.servers.isEmpty() || this.servers.size() != servers.size()) {
            throw new IllegalArgumentException("Servers must be a non-empty set of distinct nodes");
        }
        this.operations = new ArrayList<>();
        for (String operation : operations) {
            add(operation);
        }
        this.policy = Objects.requireNonNull(policy, "policy");
        if (policy.home() != null && !this.servers.contains(policy.home())) {
            throw new IllegalArgumentException("Home " + policy.home() + " is not one of the servers " + this.servers);
        }
        this.guess = this.servers.getFirst();
    }

    public List<NodeId> servers() {
        return servers;
    }

    /** Every operation so far, inputs included, in order. */
    public List<String> operations() {
        return List.copyOf(operations);
    }

    /** The write commands among the operations, in order. */
    public List<String> commands() {
        return operations.stream().filter(operation -> !isRead(operation)).toList();
    }

    public ClientPolicy policy() {
        return policy;
    }

    public Mode mode() {
        return policy.mode();
    }

    public ReadMode readMode() {
        return policy.readMode();
    }

    /** The operations in progress now, by their position in {@link #operations()}, in order. */
    public List<Integer> outstanding() {
        return slots.values().stream().map(outstanding -> outstanding.operation).sorted().toList();
    }

    /** How many operations have started: the rest wait for a free slot. */
    public int started() {
        return nextOperation;
    }

    /** What became of the operation at {@code position} in {@link #operations()} so far. */
    public Outcome outcome(int position) {
        if (position < 0 || position >= operations.size()) {
            throw new IllegalArgumentException("No operation " + position + " among " + operations.size());
        }
        if (finished.containsKey(position)) {
            return finished.get(position);
        }
        return position < nextOperation ? Outcome.OUTSTANDING : Outcome.WAITING;
    }

    /** The registered session the client works in now; 0 when it has none (ADR-0023). */
    public long session() {
        return session;
    }

    /** True once the client stopped after its session expired (ADR-0023). */
    public boolean stopped() {
        return stopped;
    }

    /** ADR-0036: the highest log index an answer has given this client so far; 0 before any. */
    public long seen() {
        return seen;
    }

    /** The answer to the read at {@code position}, once it completed. */
    public Optional<QueryAnswered> answer(int position) {
        return Optional.ofNullable(answers.get(position));
    }

    /**
     * Fails as handing this client {@code operation} would: a read of an invalid key, a write it
     * already has, or a command reserved for servers and keep-alives (ADR-0023). Lets a caller refuse
     * an operation before it is scheduled.
     */
    public void requireNew(String operation) {
        Objects.requireNonNull(operation, "operation");
        if (isRead(operation)) {
            ClientQuery.requireKey(keyOf(operation));
        } else if (RaftNode.serverMade(operation) || operation.equals(RaftNode.KEEPALIVE)) {
            throw new IllegalArgumentException("A client's commands exclude the reserved " + operation);
        } else if (operations.contains(operation)) {
            throw new IllegalArgumentException("A client's commands must be distinct: " + operation);
        }
    }

    /** True for an operation that reads a key ({@code ?key}). */
    public static boolean isRead(String operation) {
        return operation.startsWith(READ_PREFIX);
    }

    @Override
    public void onStart(NodeContext context) {
        if (servers.contains(context.self())) {
            throw new IllegalStateException(context.self() + " cannot be its own server");
        }
        if (operations.isEmpty() && policy.session() == null) {
            begun = true;
        } else {
            context.startTimer(START_TIMER, policy.start());
        }
    }

    /**
     * A further operation from the scenario: started at once if a slot is free, else queued.
     * Before the start tick a client with operations starts nothing: its first one is still waiting.
     * A client that stopped abandons it (ADR-0023).
     */
    @Override
    public void onInput(NodeContext context, MessageBody input) {
        if (!(input instanceof ClientCommand(String operation))) {
            throw new IllegalArgumentException("Not a client operation: " + input);
        }
        add(operation);
        if (stopped) {
            abandonWaiting(context);
        } else {
            fill(context);
        }
    }

    /** A client keeps nothing on disk, so it cannot resume after a crash. */
    @Override
    public void onRecover(NodeContext context) {
        throw new IllegalStateException("A client does not recover from a crash (ADR-0016)");
    }

    @Override
    public void onTimer(NodeContext context, String timer) {
        switch (timer) {
            case START_TIMER -> {
                begun = true;
                if (policy.session() != null) {
                    register(context);
                } else {
                    fill(context);
                }
                return;
            }
            case REGISTER_TIMER -> {
                guess = after(registerTarget);
                sendRegistration(context);
                return;
            }
            case KEEPALIVE_TIMER -> {
                keepAlive(context);
                return;
            }
            case KEEPALIVE_RETRY_TIMER -> {
                guess = after(keepAliveTarget);
                sendKeepAlive(context);
                return;
            }
            default -> { }
        }
        Outstanding outstanding = null;
        for (Outstanding candidate : slots.values()) {
            if (timerOf(candidate).equals(timer)) {
                outstanding = candidate;
            }
        }
        if (outstanding == null) {
            throw new IllegalStateException("Timer " + timer + " fired with no request outstanding in its slot");
        }
        NodeId next = after(outstanding.target);
        if (!followerRead(outstanding)) {
            guess = next;
        }
        outstanding.next = next;
        retryOrAbandon(context, outstanding);
    }

    @Override
    public void onMessage(NodeContext context, Message message) {
        if (!servers.contains(message.source())) {
            throw new IllegalArgumentException("Reply from non-server " + message.source());
        }
        if (policy.seen()) {
            // ADR-0036: every index an answer names has been seen, whatever becomes of the answer below.
            switch (message.body()) {
                case ClientReply reply -> seen = Math.max(seen, reply.index());
                case QueryReply reply -> seen = Math.max(seen, reply.index());
                default -> { }
            }
        }
        switch (message.body()) {
            case RegisterReply reply -> {
                onRegisterReply(context, message.source(), reply);
                return;
            }
            case ClientReply reply when reply.expired() -> {
                onSessionExpired(context, reply);
                return;
            }
            case ClientReply reply when keepAliveSequence != 0 && reply.sequence() == keepAliveSequence -> {
                onKeepAliveReply(context, message.source(), reply);
                return;
            }
            default -> { }
        }
        long replySequence;
        boolean success;
        NodeId hint;
        switch (message.body()) {
            case ClientReply reply -> {
                replySequence = reply.sequence();
                success = reply.applied();
                hint = reply.leaderHint();
                if (success) {
                    unanswered.remove(replySequence);
                }
            }
            case QueryReply reply -> {
                replySequence = reply.sequence();
                success = reply.answered();
                hint = reply.leaderHint();
            }
            default -> throw new IllegalArgumentException("Not a client reply: " + message.body());
        }
        if (success && policy.fifo() && message.body() instanceof ClientReply && replySequence < sessionSince) {
            return; // ADR-0028: a success from before this session; the write was resent in it and completes there
        }
        Integer operation = operationOf.get(replySequence);
        Outstanding outstanding = null;
        for (Outstanding candidate : slots.values()) {
            if (operation != null && candidate.operation == operation) {
                outstanding = candidate;
            }
        }
        if (outstanding == null) {
            return; // an answer about an operation no longer outstanding
        }
        String text = operations.get(outstanding.operation);
        if (isRead(text) != message.body() instanceof QueryReply) {
            throw new IllegalArgumentException("A " + message.body() + " does not answer " + text);
        }
        if (success) {
            context.cancelTimer(timerOf(outstanding));
            if (message.body() instanceof QueryReply reply) {
                var answered = new QueryAnswered(keyOf(text), reply.value(), reply.index(), policy.readMode(),
                        outstanding.invokedAt, outstanding.attempts, reply.lease());
                answers.put(outstanding.operation, answered);
                context.observe(answered);
            } else {
                context.observe(new CommandCompleted(text, outstanding.attempts));
            }
            finished.put(outstanding.operation, Outcome.COMPLETED);
            if (hint != null) {
                guess = hint;
            }
            finish(context, outstanding);
            return;
        }
        if (!message.source().equals(outstanding.target) || replySequence != outstanding.sequence || !working()) {
            return; // a refusal of a request the client no longer waits on, or sent before its session expired
        }
        context.cancelTimer(timerOf(outstanding));
        boolean useful = hint != null && servers.contains(hint);
        NodeId next = useful ? hint : after(message.source());
        if (!followerRead(outstanding) || useful) {
            guess = next;
        }
        outstanding.next = next;
        retryOrAbandon(context, outstanding);
    }

    /**
     * A read is always retried with a new number. A write is abandoned at most once, and
     * otherwise sent again with a new number (at least once) or the same one (exactly once).
     */
    private void retryOrAbandon(NodeContext context, Outstanding outstanding) {
        if (isRead(operations.get(outstanding.operation))) {
            send(context, outstanding, true);
        } else if (policy.mode() == Mode.AT_MOST_ONCE) {
            abandon(context, outstanding.operation);
            finish(context, outstanding);
        } else {
            send(context, outstanding, policy.mode() == Mode.AT_LEAST_ONCE);
        }
    }

    /** Frees the operation's slot and starts whatever can start now. */
    private void finish(NodeContext context, Outstanding outstanding) {
        slots.remove(outstanding.slot);
        fill(context);
    }

    /** Starts operations in order while a slot is free, once the client works. */
    private void fill(NodeContext context) {
        if (!working()) {
            return;
        }
        while (nextOperation < operations.size() && slots.size() < policy.window()) {
            int slot = 1;
            while (slots.containsKey(slot)) {
                slot++;
            }
            var outstanding = new Outstanding(nextOperation++, slot);
            slots.put(slot, outstanding);
            outstanding.next = followerRead(outstanding) ? policy.home() : guess;
            send(context, outstanding, true);
        }
    }

    /**
     * Sends the operation with a new or the same sequence number: a follower read to where it is
     * due, anything else to the guessed leader; a write from a client with a window carries the floor.
     */
    private void send(NodeContext context, Outstanding outstanding, boolean newSequence) {
        String operation = operations.get(outstanding.operation);
        if (newSequence) {
            outstanding.sequence = nextSequence++;
            operationOf.put(outstanding.sequence, outstanding.operation);
            if (!isRead(operation)) {
                unanswered.add(outstanding.sequence);
            }
        }
        if (outstanding.attempts == 0) {
            outstanding.invokedAt = context.now().ticks();
        }
        outstanding.target = followerRead(outstanding) ? outstanding.next : guess;
        outstanding.attempts++;
        if (isRead(operation)) {
            context.send(outstanding.target, new ClientQuery(outstanding.sequence, keyOf(operation), policy.readMode(),
                    seenToSend()));
        } else {
            long floor = policy.window() > 1 ? unanswered.first() : 0;
            context.send(outstanding.target, new ClientRequest(outstanding.sequence, operation, floor, session,
                    predecessorOf(outstanding), seenToSend()));
        }
        context.startTimer(timerOf(outstanding), policy.timeout());
    }

    /**
     * Whether the client performs operations now: from its start tick, unless it stopped; and, with a
     * session policy, only while it holds a session.
     */
    private boolean working() {
        return begun && !stopped && (policy.session() == null || session != 0);
    }

    /** ADR-0023: starts a registration; operations wait until it succeeds. */
    private void register(NodeContext context) {
        registering = true;
        registerAttempts = 0;
        registerSequence = 0;
        sendRegistration(context);
    }

    /**
     * Sends a registration attempt to the guessed leader: with a new number, or, with retries (ADR-0030),
     * with the number of this registration's first attempt.
     */
    private void sendRegistration(NodeContext context) {
        if (registerSequence == 0 || !policy.session().retried()) {
            registerSequence = nextSequence++;
        }
        registerTarget = guess;
        registerAttempts++;
        context.send(guess, new RegisterClient(registerSequence));
        context.startTimer(REGISTER_TIMER, policy.timeout());
    }

    /**
     * The first success of any attempt opens the session: the client resends what was outstanding,
     * with new numbers, and starts what waits. A refusal of the latest attempt sends another to the
     * hint, or else to the next server.
     */
    private void onRegisterReply(NodeContext context, NodeId source, RegisterReply reply) {
        if (!registering) {
            return; // an answer to a registration already settled
        }
        if (reply.registered()) {
            context.cancelTimer(REGISTER_TIMER);
            registering = false;
            session = reply.session();
            sessionSince = nextSequence;
            guess = reply.leaderHint();
            context.observe(new SessionOpened(session, registerAttempts));
            if (policy.session().keepAlive() > 0) {
                context.startTimer(KEEPALIVE_TIMER, policy.session().keepAlive());
            }
            var resend = new ArrayList<>(slots.values());
            if (policy.fifo()) {
                resend.sort(Comparator.comparingInt(outstanding -> outstanding.operation)); // ADR-0028: issue order
            }
            for (Outstanding outstanding : resend) {
                send(context, outstanding, true);
            }
            fill(context);
            return;
        }
        if (!source.equals(registerTarget) || reply.sequence() != registerSequence) {
            return; // a refusal of an attempt the client no longer waits on
        }
        context.cancelTimer(REGISTER_TIMER);
        boolean useful = reply.leaderHint() != null && servers.contains(reply.leaderHint());
        guess = useful ? reply.leaderHint() : after(source);
        sendRegistration(context);
    }

    /**
     * ADR-0023: the current session expired. The client forgets its keep-alive and its outstanding
     * requests' numbers, and stops or registers again. An answer about an older session changes nothing.
     */
    private void onSessionExpired(NodeContext context, ClientReply reply) {
        if (session == 0 || reply.sequence() < sessionSince) {
            return;
        }
        context.observe(new SessionLost(session));
        session = 0;
        keepAliveSequence = 0;
        context.cancelTimer(KEEPALIVE_TIMER);
        context.cancelTimer(KEEPALIVE_RETRY_TIMER);
        unanswered.clear();
        for (Outstanding outstanding : slots.values()) {
            context.cancelTimer(timerOf(outstanding));
        }
        if (policy.session().afterExpiry() == SessionPolicy.AfterExpiry.STOP) {
            stopped = true;
            for (Outstanding outstanding : List.copyOf(slots.values())) {
                abandon(context, outstanding.operation);
            }
            slots.clear();
            abandonWaiting(context);
        } else {
            register(context);
        }
    }

    /**
     * Each interval: if the last keep-alive went unanswered and the guess has not moved since, the next
     * server becomes the guess; with nothing outstanding, a new keep-alive goes to the guess. With retries
     * (ADR-0030) an outstanding keep-alive is still being retried, and a new one waits for it.
     */
    private void keepAlive(NodeContext context) {
        context.startTimer(KEEPALIVE_TIMER, policy.session().keepAlive());
        if (policy.session().retried()) {
            if (keepAliveSequence == 0 && slots.isEmpty()) {
                keepAliveSequence = nextSequence++;
                unanswered.add(keepAliveSequence); // the floor waits for it until a success (ADR-0030)
                sendKeepAlive(context);
            }
            return;
        }
        if (keepAliveSequence != 0 && guess.equals(keepAliveTarget)) {
            guess = after(keepAliveTarget);
        }
        keepAliveSequence = 0;
        if (!slots.isEmpty()) {
            return;
        }
        keepAliveSequence = nextSequence++;
        unanswered.add(keepAliveSequence); // the floor waits for it (ADR-0022, corrected before v1.19)
        keepAliveTarget = guess;
        context.send(guess, new ClientRequest(keepAliveSequence, RaftNode.KEEPALIVE, 0, session, 0, seenToSend()));
    }

    /** ADR-0030: sends the outstanding keep-alive, with its number, to the guessed leader, and waits for its answer. */
    private void sendKeepAlive(NodeContext context) {
        keepAliveTarget = guess;
        context.send(guess, new ClientRequest(keepAliveSequence, RaftNode.KEEPALIVE, 0, session, 0, seenToSend()));
        context.startTimer(KEEPALIVE_RETRY_TIMER, policy.timeout());
    }

    /**
     * A refusal of the latest keep-alive moves the guess to the hint, or else to the next server, unless it moved
     * already. A success, or without retries a refusal from the server it went to, answers it: its number no
     * longer holds the floor. With retries (ADR-0030) a success ends the keep-alive and makes the leader that
     * applied it the guess, and a refusal from where it went sends it again, with its number, to the hint or else
     * to the next server; its number holds the floor until a success or the session's loss.
     */
    private void onKeepAliveReply(NodeContext context, NodeId source, ClientReply reply) {
        if (reply.applied() || (!policy.session().retried() && source.equals(keepAliveTarget))) {
            unanswered.remove(reply.sequence()); // answered: applied, or refused where it went and not sent again
        }
        if (policy.session().retried()) {
            if (reply.applied()) {
                keepAliveSequence = 0;
                context.cancelTimer(KEEPALIVE_RETRY_TIMER);
                if (servers.contains(reply.leaderHint())) {
                    guess = reply.leaderHint(); // the leader that applied it, as a write's success does
                }
            } else if (source.equals(keepAliveTarget)) {
                boolean useful = reply.leaderHint() != null && servers.contains(reply.leaderHint());
                guess = useful ? reply.leaderHint() : after(source);
                sendKeepAlive(context);
            }
            return;
        }
        keepAliveSequence = 0;
        if (!reply.applied() && source.equals(keepAliveTarget) && guess.equals(keepAliveTarget)) {
            boolean useful = reply.leaderHint() != null && servers.contains(reply.leaderHint());
            guess = useful ? reply.leaderHint() : after(source);
        }
    }

    /** Gives up the operation at {@code position}. */
    private void abandon(NodeContext context, int position) {
        finished.put(position, Outcome.ABANDONED);
        context.observe(new CommandAbandoned(operations.get(position)));
    }

    /** Gives up every operation not started yet. */
    private void abandonWaiting(NodeContext context) {
        while (nextOperation < operations.size()) {
            abandon(context, nextOperation++);
        }
    }

    /**
     * ADR-0028: the current number of the write issued just before this one while it is outstanding; 0
     * when it succeeded, for the first write, or without FIFO order. Reads in between are skipped.
     */
    private long predecessorOf(Outstanding outstanding) {
        if (!policy.fifo()) {
            return 0;
        }
        int previous = outstanding.operation - 1;
        while (previous >= 0 && isRead(operations.get(previous))) {
            previous--;
        }
        for (Outstanding candidate : slots.values()) {
            if (candidate.operation == previous) {
                return candidate.sequence;
            }
        }
        return 0;
    }

    /** ADR-0036: the index this client has seen, for a client that tracks it; nothing otherwise. */
    private OptionalLong seenToSend() {
        return policy.seen() ? OptionalLong.of(seen) : OptionalLong.empty();
    }

    /** {@code request} with a window of 1, as before ADR-0022; else one timer per slot. */
    private String timerOf(Outstanding outstanding) {
        return policy.window() == 1 ? REQUEST_TIMER : REQUEST_TIMER + "-" + outstanding.slot;
    }

    /** A read sent first to the home server: a follower read (ADR-0022) or a serializable one (ADR-0035). */
    private boolean followerRead(Outstanding outstanding) {
        return policy.readMode().readsAtHome() && isRead(operations.get(outstanding.operation));
    }

    /** Validates and appends an operation: a read of a valid key, or a write not seen before. */
    private void add(String operation) {
        requireNew(operation);
        operations.add(operation);
    }

    private static String keyOf(String read) {
        return read.substring(READ_PREFIX.length());
    }

    /** The server after {@code server}, wrapping around. */
    private NodeId after(NodeId server) {
        return servers.get((servers.indexOf(server) + 1) % servers.size());
    }
}
