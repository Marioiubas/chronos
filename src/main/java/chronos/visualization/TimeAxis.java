package chronos.visualization;

import chronos.consensus.AddServer;
import chronos.consensus.AutoTransferRejected;
import chronos.consensus.CommandAbandoned;
import chronos.consensus.CommandCompleted;
import chronos.consensus.CommandRejected;
import chronos.consensus.DiskRestored;
import chronos.consensus.Halted;
import chronos.consensus.JointChange;
import chronos.consensus.MembershipChange;
import chronos.consensus.MembershipChangeAborted;
import chronos.consensus.MembershipChangeCommitted;
import chronos.consensus.MembershipChangeRejected;
import chronos.consensus.MembershipChangeStarted;
import chronos.consensus.QueryAnswered;
import chronos.consensus.QueryHeld;
import chronos.consensus.RaftState;
import chronos.consensus.RemoveServer;
import chronos.consensus.RequestHeld;
import chronos.consensus.Role;
import chronos.consensus.SessionLost;
import chronos.consensus.SessionOpened;
import chronos.consensus.SnapshotInstalled;
import chronos.consensus.SnapshotTaken;
import chronos.consensus.TransferAborted;
import chronos.consensus.TransferRejected;
import chronos.consensus.TransferStarted;
import chronos.core.NodeId;
import chronos.network.Observation;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Objects;
import java.util.Optional;
import java.util.TreeMap;
import java.util.stream.Collectors;

/**
 * A lab run's history on a time axis (ADR-0037), derived from its trace and its recorded actions only, like the
 * experiment timeline (ADR-0014): for every server, the {@link Span}s of ticks at whose end it had the same status and
 * term; the partitions ({@link Cut}); the actions; and a {@link Mark} for each trace note of a closed list of kinds.
 * Every value is what the laboratory's view would have shown at the end of that tick: a crashed server is
 * {@link NodeView.Status#DOWN} until it recovers, otherwise it has the role and term of its latest {@link RaftState}
 * note. Immutable, deterministic, and without any UI type.
 */
public record TimeAxis(long end, List<Lane> lanes, List<Cut> cuts, List<LabAction> actions, List<Mark> marks) {
    /** The first line of {@link #format()}. */
    public static final String SCHEMA = "chronos-axis/1";

    /** Ticks {@code from} to {@code to}, both included, at whose end a server had this status and term. */
    public record Span(long from, long to, NodeView.Status status, long term) {
        public Span {
            Objects.requireNonNull(status, "status");
            if (from < 0 || to < from || term < 0) {
                throw new IllegalArgumentException("A span needs 0 <= from <= to and a term >= 0");
            }
        }

        /** For example {@code L1 27-126}: the status's letter, the term, and the ticks. */
        public String text() {
            return String.valueOf(letter(status)) + term + " " + from + "-" + to;
        }
    }

    /**
     * One row of the axis: a server with its spans, which cover ticks 0 to the end without gaps, and its region letter
     * (empty without regions; ADR-0035); or a client, which has marks but no spans.
     */
    public record Lane(NodeId node, boolean server, String region, List<Span> spans) {
        public Lane {
            Objects.requireNonNull(node, "node");
            Objects.requireNonNull(region, "region");
            spans = List.copyOf(spans);
            if (!server && !spans.isEmpty()) {
                throw new IllegalArgumentException("A client's lane has no spans");
            }
        }

        /** The lane's name: the node, then its region when it has one, for example {@code n2 b}. */
        public String label() {
            return region.isEmpty() ? node.toString() : node + " " + region;
        }
    }

    /** A partition: from {@code from} to {@code to}, both included, {@code side} could not reach the rest. */
    public record Cut(long from, long to, List<NodeId> side) {
        public Cut {
            side = List.copyOf(side);
            if (from < 0 || to < from || side.isEmpty()) {
                throw new IllegalArgumentException("A cut needs 0 <= from <= to and a side");
            }
        }
    }

    /** What a mark records; every other trace note makes none. */
    public enum Kind {
        /** A leadership transfer started or aborted (ADR-0019, ADR-0033). */
        TRANSFER,
        /** A membership change started, committed, or aborted (ADR-0021). */
        MEMBERSHIP,
        /** A snapshot taken, or installed from the leader (ADR-0020, ADR-0034). */
        SNAPSHOT,
        /** A write held for the one before it (ADR-0028), or a read held below what its client has seen (ADR-0036). */
        HELD,
        /** A command, transfer, or membership change refused, typically by a server that does not lead. */
        REFUSED,
        /** A client's write completed or its read answered (ADR-0022). */
        DONE,
        /** A client gave an operation up. */
        ABANDONED,
        /** A client's session opened or was lost (ADR-0023). */
        SESSION,
        /** A server restarted from what its disk kept, or halted on a state Raft rules out (ADR-0038). */
        DISK
    }

    /**
     * A trace note at the end of {@code tick}, on the lane of {@code node}, the node that noted it; {@code text} says
     * what after the kind's word, as {@link #describe()} prints it.
     */
    public record Mark(long tick, NodeId node, Kind kind, String text) {
        public Mark {
            Objects.requireNonNull(node, "node");
            Objects.requireNonNull(kind, "kind");
            Objects.requireNonNull(text, "text");
            if (tick < 0) {
                throw new IllegalArgumentException("A mark has a tick >= 0");
            }
        }

        /** The kind's word and the text, for example {@code transfer to n2} or {@code refused x=1}. */
        public String describe() {
            return kind.name().toLowerCase(Locale.ROOT) + " " + text;
        }
    }

    public TimeAxis {
        if (end < 0) {
            throw new IllegalArgumentException("An axis ends at a tick >= 0");
        }
        lanes = List.copyOf(lanes);
        cuts = List.copyOf(cuts);
        actions = List.copyOf(actions);
        marks = List.copyOf(marks);
    }

    /** The axis of a session's run so far, from tick 0 to its current tick. */
    public static TimeAxis of(LabSession session) {
        return of(session.setup(), session.cluster().network().trace(), session.actions(), session.now().ticks());
    }

    /**
     * The axis of a run of {@code setup} whose trace and actions end no later than {@code end}. Fails on a trace out of
     * time order, an event after {@code end}, or a note of a node the setup does not have.
     */
    public static TimeAxis of(LabSetup setup, List<TraceEvent> trace, List<LabAction> actions, long end) {
        Objects.requireNonNull(setup, "setup");
        Objects.requireNonNull(trace, "trace");
        if (end < 0) {
            throw new IllegalArgumentException("An axis ends at a tick >= 0");
        }
        var builder = new Builder(setup);
        long tick = 0;
        for (TraceEvent event : trace) {
            long at = event.time().ticks();
            if (at < tick || at > end) {
                throw new IllegalArgumentException("The trace is not in time order up to t=" + end + " at " + event);
            }
            if (at > tick) {
                builder.endOfTick(tick);
                tick = at;
            }
            builder.apply(event);
        }
        builder.endOfTick(tick);
        for (LabAction action : actions) {
            if (action.at().ticks() > end) {
                throw new IllegalArgumentException("An action after t=" + end + ": " + action.line());
            }
        }
        return builder.finish(end, actions);
    }

    /** The lane of {@code node}. */
    public Lane lane(NodeId node) {
        for (Lane lane : lanes) {
            if (lane.node().equals(node)) {
                return lane;
            }
        }
        throw new IllegalArgumentException("No lane for " + node);
    }

    /** The span of a server's lane that holds {@code tick}. */
    public Span span(NodeId server, long tick) {
        requireTick(tick);
        for (Span span : lane(server).spans()) {
            if (span.from() <= tick && tick <= span.to()) {
                return span;
            }
        }
        throw new IllegalArgumentException(server + " is a client, which has no status");
    }

    /** A server's status at the end of {@code tick}. */
    public NodeView.Status status(NodeId server, long tick) {
        return span(server, tick).status();
    }

    /** A server's term at the end of {@code tick}; a crashed server keeps the term it had. */
    public long term(NodeId server, long tick) {
        return span(server, tick).term();
    }

    /**
     * The leader at the end of {@code tick} by the laboratory's rule ({@code RaftCluster.currentLeader}): the up server
     * leading the highest term, the first in node order on a tie.
     */
    public Optional<NodeId> leader(long tick) {
        NodeId best = null;
        long bestTerm = -1;
        for (Lane lane : lanes) {
            if (lane.server()) {
                Span span = span(lane.node(), tick);
                if (span.status() == NodeView.Status.LEADER && span.term() > bestTerm) {
                    best = lane.node();
                    bestTerm = span.term();
                }
            }
        }
        return Optional.ofNullable(best);
    }

    /** The side cut off at the end of {@code tick}, empty while the network is whole. */
    public List<NodeId> side(long tick) {
        requireTick(tick);
        for (Cut cut : cuts) {
            if (cut.from() <= tick && tick <= cut.to()) {
                return cut.side();
            }
        }
        return List.of();
    }

    /** The marks noted at {@code tick}, in trace order. */
    public List<Mark> marksAt(long tick) {
        return marks.stream().filter(mark -> mark.tick() == tick).toList();
    }

    /** The actions applied at {@code tick}, in order. */
    public List<LabAction> actionsAt(long tick) {
        return actions.stream().filter(action -> action.at().ticks() == tick).toList();
    }

    /**
     * One line about {@code tick}, for the window's readout, for example
     * {@code t=115  leader n1 term 1  down n5  cut n1,n2  crash n5  n1: transfer to n2}.
     */
    public String describe(long tick) {
        requireTick(tick);
        var text = new StringBuilder("t=").append(tick);
        Optional<NodeId> leading = leader(tick);
        text.append(leading.map(node -> "  leader " + node + " term " + term(node, tick)).orElse("  no leader"));
        List<String> down = lanes.stream().filter(Lane::server)
                .filter(lane -> status(lane.node(), tick) == NodeView.Status.DOWN).map(lane -> lane.node().toString())
                .toList();
        if (!down.isEmpty()) {
            text.append("  down ").append(String.join(",", down));
        }
        List<NodeId> side = side(tick);
        if (!side.isEmpty()) {
            text.append("  cut ").append(names(side));
        }
        for (LabAction action : actionsAt(tick)) {
            text.append("  ").append(command(action));
        }
        for (Mark mark : marksAt(tick)) {
            text.append("  ").append(mark.node()).append(": ").append(mark.describe());
        }
        return text.toString();
    }

    /**
     * The axis as text, the {@code axis} command's output: a header, one line per lane (a server's spans, or
     * {@code client}), one per cut, one per action, and one per mark, for example {@code n1 F0 0-22 C1 23-26 L1 27-126}.
     */
    public String format() {
        long servers = lanes.stream().filter(Lane::server).count();
        var text = new StringBuilder("# ").append(SCHEMA).append(" end=").append(end).append(" servers=").append(servers)
                .append(" clients=").append(lanes.size() - servers).append('\n');
        for (Lane lane : lanes) {
            text.append(lane.region().isEmpty() ? lane.node().toString() : lane.node() + "@" + lane.region());
            if (lane.server()) {
                for (Span span : lane.spans()) {
                    text.append(' ').append(span.text());
                }
            } else {
                text.append(" client");
            }
            text.append('\n');
        }
        for (Cut cut : cuts) {
            text.append("cut ").append(names(cut.side())).append(' ').append(cut.from()).append('-').append(cut.to())
                    .append('\n');
        }
        for (LabAction action : actions) {
            text.append("action ").append(action.line()).append('\n');
        }
        for (Mark mark : marks) {
            text.append("mark t=").append(mark.tick()).append(' ').append(mark.node()).append(' ')
                    .append(mark.describe()).append('\n');
        }
        return text.toString();
    }

    /** The one-letter name of a status: L, C, P (pre-candidate), F, or D (down). */
    public static char letter(NodeView.Status status) {
        return switch (status) {
            case LEADER -> 'L';
            case CANDIDATE -> 'C';
            case PRE_CANDIDATE -> 'P';
            case FOLLOWER -> 'F';
            case DOWN -> 'D';
        };
    }

    /** An action's line without its tick, for example {@code crash n5}. */
    public static String command(LabAction action) {
        return action.line().substring(action.line().indexOf(' ') + 1);
    }

    private void requireTick(long tick) {
        if (tick < 0 || tick > end) {
            throw new IllegalArgumentException("Tick " + tick + " is outside 0.." + end);
        }
    }

    private static String names(List<NodeId> nodes) {
        return nodes.stream().map(NodeId::toString).collect(Collectors.joining(","));
    }

    /** The mark a trace note makes, if its kind is one the axis shows. */
    static Optional<Mark> markOf(long tick, NodeId node, Observation observation) {
        return Optional.ofNullable(switch (observation) {
            case TransferStarted started -> new Mark(tick, node, Kind.TRANSFER, "to " + started.target());
            case TransferAborted aborted -> new Mark(tick, node, Kind.TRANSFER, "to " + aborted.target() + " aborted");
            case TransferRejected refused -> new Mark(tick, node, Kind.REFUSED,
                    "transfer to " + refused.target() + " (" + refused.reason() + ")");
            case AutoTransferRejected refused -> new Mark(tick, node, Kind.REFUSED,
                    "transfer (auto) (" + refused.reason() + ")");
            case MembershipChangeStarted started -> new Mark(tick, node, Kind.MEMBERSHIP, change(started.change()));
            case MembershipChangeCommitted committed -> new Mark(tick, node, Kind.MEMBERSHIP,
                    change(committed.change()) + " committed at " + committed.index());
            case MembershipChangeAborted aborted -> new Mark(tick, node, Kind.MEMBERSHIP,
                    change(aborted.change()) + " aborted (" + aborted.reason() + ")");
            case MembershipChangeRejected refused -> new Mark(tick, node, Kind.REFUSED,
                    change(refused.change()) + " (" + refused.reason() + ")");
            case SnapshotTaken taken -> new Mark(tick, node, Kind.SNAPSHOT, "taken at " + taken.index());
            case SnapshotInstalled installed -> new Mark(tick, node, Kind.SNAPSHOT, "installed at " + installed.index());
            case RequestHeld held -> new Mark(tick, node, Kind.HELD,
                    held.request().client() + "#" + held.request().sequence());
            case QueryHeld held -> new Mark(tick, node, Kind.HELD,
                    "read " + held.client() + "#" + held.sequence() + " until " + held.seen());
            case CommandRejected refused -> new Mark(tick, node, Kind.REFUSED, refused.command());
            case CommandCompleted completed -> new Mark(tick, node, Kind.DONE, completed.command());
            case QueryAnswered answered -> new Mark(tick, node, Kind.DONE,
                    "?" + answered.key() + " = " + ClusterView.answerText(answered));
            case CommandAbandoned abandoned -> new Mark(tick, node, Kind.ABANDONED, abandoned.command());
            case SessionOpened opened -> new Mark(tick, node, Kind.SESSION, opened.session() + " opened");
            case SessionLost lost -> new Mark(tick, node, Kind.SESSION, lost.session() + " lost");
            case DiskRestored restored -> new Mark(tick, node, Kind.DISK, restored.lost() + " of "
                    + (restored.kept() + restored.lost()) + " unsynced writes lost");
            case Halted halted -> new Mark(tick, node, Kind.DISK, "halted: " + halted.reason());
            default -> null;
        });
    }

    private static String change(MembershipChange change) {
        return switch (change) {
            case AddServer(NodeId server) -> "add " + server;
            case RemoveServer(NodeId server) -> "remove " + server;
            case JointChange(var target) -> "joint " + names(List.copyOf(target.members()));
        };
    }

    /** The replay: each server's state and open span, the cut, and the marks so far. */
    private static final class Builder {
        private final LabSetup setup;
        private final TreeMap<NodeId, ServerState> servers = new TreeMap<>();
        private final List<NodeId> clients;
        private final List<Mark> marks = new ArrayList<>();
        private final List<Cut> cuts = new ArrayList<>();
        private List<NodeId> side = List.of();
        private List<NodeId> openSide = List.of();
        private long openCutFrom;

        /** What the trace has shown about one server, and its spans so far. */
        private static final class ServerState {
            Role role = Role.FOLLOWER;
            long term;
            boolean up = true;
            final List<Span> spans = new ArrayList<>();
            NodeView.Status openStatus = NodeView.Status.FOLLOWER;
            long openTerm;
            long openFrom;

            NodeView.Status status() {
                if (!up) {
                    return NodeView.Status.DOWN;
                }
                return switch (role) {
                    case LEADER -> NodeView.Status.LEADER;
                    case CANDIDATE -> NodeView.Status.CANDIDATE;
                    case PRE_CANDIDATE -> NodeView.Status.PRE_CANDIDATE;
                    case FOLLOWER -> NodeView.Status.FOLLOWER;
                };
            }
        }

        Builder(LabSetup setup) {
            this.setup = setup;
            setup.servers().forEach(server -> servers.put(server, new ServerState()));
            this.clients = setup.clientNodes();
        }

        void apply(TraceEvent event) {
            switch (event) {
                case TraceEvent.Observed(_, NodeId node, RaftState state) -> {
                    ServerState server = server(node);
                    server.role = state.role();
                    server.term = state.term();
                }
                case TraceEvent.Observed(var time, NodeId node, Observation observation) -> {
                    requireKnown(node);
                    markOf(time.ticks(), node, observation).ifPresent(marks::add);
                }
                case TraceEvent.Crashed(_, NodeId node) -> server(node).up = false;
                case TraceEvent.Recovered(_, NodeId node) -> server(node).up = true;
                case TraceEvent.Partitioned partitioned -> side = partitioned.side();
                case TraceEvent.Healed _ -> side = List.of();
                default -> { }
            }
        }

        /** Closes a span wherever a server's status or term at the end of {@code tick} differs from its open span. */
        void endOfTick(long tick) {
            for (ServerState server : servers.values()) {
                NodeView.Status status = server.status();
                if (status != server.openStatus || server.term != server.openTerm) {
                    if (server.openFrom < tick) {
                        server.spans.add(new Span(server.openFrom, tick - 1, server.openStatus, server.openTerm));
                    }
                    server.openStatus = status;
                    server.openTerm = server.term;
                    server.openFrom = tick;
                }
            }
            if (!side.equals(openSide)) {
                if (!openSide.isEmpty() && openCutFrom < tick) {
                    cuts.add(new Cut(openCutFrom, tick - 1, openSide));
                }
                openSide = side;
                openCutFrom = tick;
            }
        }

        TimeAxis finish(long end, List<LabAction> actions) {
            var lanes = new ArrayList<Lane>();
            int index = 0;
            for (var entry : servers.entrySet()) {
                ServerState server = entry.getValue();
                server.spans.add(new Span(server.openFrom, end, server.openStatus, server.openTerm));
                String region = setup.regions().isEmpty() ? "" : String.valueOf(setup.regions().charAt(index));
                lanes.add(new Lane(entry.getKey(), true, region, server.spans));
                index++;
            }
            for (NodeId client : clients) {
                lanes.add(new Lane(client, false, "", List.of()));
            }
            if (!openSide.isEmpty()) {
                cuts.add(new Cut(openCutFrom, end, openSide));
            }
            return new TimeAxis(end, lanes, cuts, actions, marks);
        }

        private ServerState server(NodeId node) {
            ServerState server = servers.get(node);
            if (server == null) {
                throw new IllegalArgumentException("A server's note or fault for " + node + ", which is not a server");
            }
            return server;
        }

        private void requireKnown(NodeId node) {
            if (!servers.containsKey(node) && !clients.contains(node)) {
                throw new IllegalArgumentException("A note of " + node + ", which this lab does not have");
            }
        }
    }
}
