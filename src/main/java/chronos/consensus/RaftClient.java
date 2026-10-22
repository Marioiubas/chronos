package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.NodeBehavior;
import chronos.network.NodeContext;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Objects;
import java.util.Optional;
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
 * with each write its acknowledged floor. With {@link ReadMode#FOLLOWER} each read goes first to
 * the policy's home server. A window of 1 behaves exactly as before.
 */
public final class RaftClient implements NodeBehavior {
    /** Fires once, at the start tick. */
    public static final String START_TIMER = "start";
    /** The retry timeout of the outstanding request, for a client with a window of 1. */
    public static final String REQUEST_TIMER = "request";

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
        /** A write given up at most once. */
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
    /** Sequence numbers of writes sent without a success reply yet: the lowest is the floor (ADR-0022). */
    private final TreeSet<Long> unanswered = new TreeSet<>();
    /** The client's guess at the leader, where writes and leader reads go. */
    private NodeId guess;
    /** How each finished operation ended, by position; a read's answer too. */
    private final TreeMap<Integer, Outcome> finished = new TreeMap<>();
    private final TreeMap<Integer, QueryAnswered> answers = new TreeMap<>();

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

    /** The answer to the read at {@code position}, once it completed. */
    public Optional<QueryAnswered> answer(int position) {
        return Optional.ofNullable(answers.get(position));
    }

    /**
     * Fails as handing this client {@code operation} would: a read of an invalid key, or a write
     * it already has. Lets a caller refuse an operation before it is scheduled.
     */
    public void requireNew(String operation) {
        Objects.requireNonNull(operation, "operation");
        if (isRead(operation)) {
            ClientQuery.requireKey(keyOf(operation));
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
        if (operations.isEmpty()) {
            begun = true;
        } else {
            context.startTimer(START_TIMER, policy.start());
        }
    }

    /**
     * A further operation from the scenario: started at once if a slot is free, else queued.
     * Before the start tick a client with operations starts nothing: its first one is still waiting.
     */
    @Override
    public void onInput(NodeContext context, MessageBody input) {
        if (!(input instanceof ClientCommand(String operation))) {
            throw new IllegalArgumentException("Not a client operation: " + input);
        }
        add(operation);
        if (begun) {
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
        if (timer.equals(START_TIMER)) {
            begun = true;
            fill(context);
            return;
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
                        outstanding.invokedAt, outstanding.attempts);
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
        if (!message.source().equals(outstanding.target) || replySequence != outstanding.sequence) {
            return; // a refusal of a request the client no longer waits on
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
            context.observe(new CommandAbandoned(operations.get(outstanding.operation)));
            finished.put(outstanding.operation, Outcome.ABANDONED);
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

    /** Starts operations in order while a slot is free. */
    private void fill(NodeContext context) {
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
            context.send(outstanding.target, new ClientQuery(outstanding.sequence, keyOf(operation), policy.readMode()));
        } else {
            long floor = policy.window() > 1 ? unanswered.first() : 0;
            context.send(outstanding.target, new ClientRequest(outstanding.sequence, operation, floor));
        }
        context.startTimer(timerOf(outstanding), policy.timeout());
    }

    /** {@code request} with a window of 1, as before ADR-0022; else one timer per slot. */
    private String timerOf(Outstanding outstanding) {
        return policy.window() == 1 ? REQUEST_TIMER : REQUEST_TIMER + "-" + outstanding.slot;
    }

    private boolean followerRead(Outstanding outstanding) {
        return policy.readMode() == ReadMode.FOLLOWER && isRead(operations.get(outstanding.operation));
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
