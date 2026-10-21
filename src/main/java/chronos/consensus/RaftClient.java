package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Message;
import chronos.network.NodeBehavior;
import chronos.network.NodeContext;
import java.util.List;
import java.util.Locale;
import java.util.Objects;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * A client of the cluster on its own node (ADR-0016). It sends its commands in order, one
 * request outstanding, from tick {@code start}: first to the first server, then wherever
 * answers point it. A success for the current command completes it; a refusal from the
 * server it asked, or no answer within {@code timeout} ticks, leads to a retry (or, at most
 * once, to giving up). Answers to earlier requests are ignored. It is never a member, keeps
 * no state on disk, and does not recover from a crash.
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

    private final List<NodeId> servers;
    private final List<String> commands;
    private final Mode mode;
    private final long start;
    private final long timeout;

    /** The command being sent; {@code commands.size()} when all are done. */
    private int current;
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

    public RaftClient(List<NodeId> servers, List<String> commands, Mode mode, long start, long timeout) {
        this.servers = List.copyOf(new TreeSet<>(servers));
        if (this.servers.isEmpty() || this.servers.size() != servers.size()) {
            throw new IllegalArgumentException("Servers must be a non-empty set of distinct nodes");
        }
        this.commands = List.copyOf(commands);
        if (this.commands.stream().distinct().count() != this.commands.size()) {
            throw new IllegalArgumentException("A client's commands must be distinct");
        }
        this.mode = Objects.requireNonNull(mode, "mode");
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

    public List<String> commands() {
        return commands;
    }

    public Mode mode() {
        return mode;
    }

    @Override
    public void onStart(NodeContext context) {
        if (servers.contains(context.self())) {
            throw new IllegalStateException(context.self() + " cannot be its own server");
        }
        if (!commands.isEmpty()) {
            context.startTimer(START_TIMER, start);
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
            case START_TIMER -> send(context, true);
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
        if (!(message.body() instanceof ClientReply reply)) {
            throw new IllegalArgumentException("Not a client reply: " + message.body());
        }
        if (!servers.contains(message.source())) {
            throw new IllegalArgumentException("Reply from non-server " + message.source());
        }
        Integer command = commandOf.get(reply.sequence());
        if (command == null || command != current) {
            return; // an answer about an earlier command
        }
        if (reply.applied()) {
            context.cancelTimer(REQUEST_TIMER);
            context.observe(new CommandCompleted(commands.get(current), attempts));
            guess = reply.leaderHint();
            next(context);
            return;
        }
        if (!message.source().equals(target) || reply.sequence() != sequence) {
            return; // a refusal of a request the client no longer waits on
        }
        context.cancelTimer(REQUEST_TIMER);
        guess = reply.leaderHint() != null && servers.contains(reply.leaderHint()) ? reply.leaderHint()
                : after(message.source());
        retryOrAbandon(context);
    }

    /** At most once, give up and go on; otherwise send the current command again. */
    private void retryOrAbandon(NodeContext context) {
        if (mode == Mode.AT_MOST_ONCE) {
            context.observe(new CommandAbandoned(commands.get(current)));
            next(context);
        } else {
            send(context, mode == Mode.AT_LEAST_ONCE);
        }
    }

    /** Moves to the next command and sends it, or stops when none is left. */
    private void next(NodeContext context) {
        current++;
        attempts = 0;
        target = null;
        if (current < commands.size()) {
            send(context, true);
        }
    }

    /** Sends the current command to the guessed leader, with a new or the same sequence number. */
    private void send(NodeContext context, boolean newSequence) {
        if (newSequence) {
            sequence = nextSequence++;
            commandOf.put(sequence, current);
        }
        target = guess;
        attempts++;
        context.send(target, new ClientRequest(sequence, commands.get(current)));
        context.startTimer(REQUEST_TIMER, timeout);
    }

    /** The server after {@code server}, wrapping around. */
    private NodeId after(NodeId server) {
        return servers.get((servers.indexOf(server) + 1) % servers.size());
    }
}
