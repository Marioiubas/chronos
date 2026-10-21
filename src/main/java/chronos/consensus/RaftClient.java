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
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * A client of the cluster on its own node (ADR-0016). It performs its operations in order, one
 * request outstanding, from tick {@code start}: first to the first server, then wherever
 * answers point it. A success for the current operation completes it; a refusal from the
 * server it asked, or no answer within {@code timeout} ticks, leads to a retry (or, at most
 * once, to giving up). Answers to earlier requests are ignored. It is never a member, keeps
 * no state on disk, and does not recover from a crash.
 *
 * <p>Since v1.7 (ADR-0018) an operation {@code ?key} reads a key, in the client's
 * {@link ReadMode}; every other operation is a write command. A read is retried in every mode,
 * with a new sequence number, because it changes nothing. A scenario may hand the client
 * further operations as {@link ClientCommand} input; they queue behind the current one.
 */
public final class RaftClient implements NodeBehavior {
    /** Fires once, at the start tick. */
    public static final String START_TIMER = "start";
    /** The retry timeout of the outstanding request. */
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

    private final List<NodeId> servers;
    private final List<String> operations;
    private final Mode mode;
    private final ReadMode readMode;
    private final long start;
    private final long timeout;

    /** Whether the client has begun: its start tick passed, or it had nothing to start with. */
    private boolean started;
    /** The operation being performed; {@code operations.size()} when all are done. */
    private int current;
    /** The tick the current operation was first sent at. */
    private long invokedAt;
    private long nextSequence = 1;
    /** The sequence number of the outstanding request, and which command each number was for. */
    private long sequence;
    private final TreeMap<Long, Integer> commandOf = new TreeMap<>();
    /** Requests sent for the current command. */
    private int attempts;
    /** The server the outstanding request went to; null when none is outstanding. */
    private NodeId target;
    /** Where the next request goes: the client's guess at the leader. */
    private NodeId guess;

    /** A client whose reads, if any, are linearizable. */
    public RaftClient(List<NodeId> servers, List<String> operations, Mode mode, long start, long timeout) {
        this(servers, operations, mode, ReadMode.READ_INDEX, start, timeout);
    }

    public RaftClient(List<NodeId> servers, List<String> operations, Mode mode, ReadMode readMode, long start,
            long timeout) {
        this.servers = List.copyOf(new TreeSet<>(servers));
        if (this.servers.isEmpty() || this.servers.size() != servers.size()) {
            throw new IllegalArgumentException("Servers must be a non-empty set of distinct nodes");
        }
        this.operations = new ArrayList<>();
        for (String operation : operations) {
            add(operation);
        }
        this.mode = Objects.requireNonNull(mode, "mode");
        this.readMode = Objects.requireNonNull(readMode, "readMode");
        if (start < 1 || timeout < 1) {
            throw new IllegalArgumentException("Start and timeout are at least one tick");
        }
        this.start = start;
        this.timeout = timeout;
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

    public Mode mode() {
        return mode;
    }

    public ReadMode readMode() {
        return readMode;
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
            started = true;
        } else {
            context.startTimer(START_TIMER, start);
        }
    }

    /** A further operation from the scenario: performed at once if the client is idle, else queued. */
    @Override
    public void onInput(NodeContext context, MessageBody input) {
        if (!(input instanceof ClientCommand(String operation))) {
            throw new IllegalArgumentException("Not a client operation: " + input);
        }
        add(operation);
        if (started && target == null && current == operations.size() - 1) {
            send(context, true);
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
                started = true;
                send(context, true);
            }
            case REQUEST_TIMER -> {
                if (target == null) {
                    throw new IllegalStateException("A retry timeout fired with no request outstanding");
                }
                guess = after(target);
                retryOrAbandon(context);
            }
            default -> throw new IllegalArgumentException("Unknown timer " + timer);
        }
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
            }
            case QueryReply reply -> {
                replySequence = reply.sequence();
                success = reply.answered();
                hint = reply.leaderHint();
            }
            default -> throw new IllegalArgumentException("Not a client reply: " + message.body());
        }
        Integer operation = commandOf.get(replySequence);
        if (operation == null || operation != current) {
            return; // an answer about an earlier operation
        }
        if (isRead(operations.get(current)) != message.body() instanceof QueryReply) {
            throw new IllegalArgumentException("A " + message.body() + " does not answer " + operations.get(current));
        }
        if (success) {
            context.cancelTimer(REQUEST_TIMER);
            if (message.body() instanceof QueryReply reply) {
                context.observe(new QueryAnswered(keyOf(operations.get(current)), reply.value(), reply.index(), readMode,
                        invokedAt, attempts));
            } else {
                context.observe(new CommandCompleted(operations.get(current), attempts));
            }
            guess = hint;
            next(context);
            return;
        }
        if (!message.source().equals(target) || replySequence != sequence) {
            return; // a refusal of a request the client no longer waits on
        }
        context.cancelTimer(REQUEST_TIMER);
        guess = hint != null && servers.contains(hint) ? hint : after(message.source());
        retryOrAbandon(context);
    }

    /**
     * A read is always retried with a new number. A write is abandoned at most once, and
     * otherwise sent again with a new number (at least once) or the same one (exactly once).
     */
    private void retryOrAbandon(NodeContext context) {
        if (isRead(operations.get(current))) {
            send(context, true);
        } else if (mode == Mode.AT_MOST_ONCE) {
            context.observe(new CommandAbandoned(operations.get(current)));
            next(context);
        } else {
            send(context, mode == Mode.AT_LEAST_ONCE);
        }
    }

    /** Moves to the next operation and sends it, or waits when none is left. */
    private void next(NodeContext context) {
        current++;
        attempts = 0;
        target = null;
        if (current < operations.size()) {
            send(context, true);
        }
    }

    /** Sends the current operation to the guessed leader, with a new or the same sequence number. */
    private void send(NodeContext context, boolean newSequence) {
        if (newSequence) {
            sequence = nextSequence++;
            commandOf.put(sequence, current);
        }
        if (attempts == 0) {
            invokedAt = context.now().ticks();
        }
        target = guess;
        attempts++;
        String operation = operations.get(current);
        context.send(target, isRead(operation) ? new ClientQuery(sequence, keyOf(operation), readMode)
                : new ClientRequest(sequence, operation));
        context.startTimer(REQUEST_TIMER, timeout);
    }

    /** Validates and appends an operation: a read of a valid key, or a write not seen before. */
    private void add(String operation) {
        Objects.requireNonNull(operation, "operation");
        if (isRead(operation)) {
            ClientQuery.requireKey(keyOf(operation));
        } else if (operations.contains(operation)) {
            throw new IllegalArgumentException("A client's commands must be distinct: " + operation);
        }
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
