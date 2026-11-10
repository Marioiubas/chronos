package chronos.experiment;

import chronos.consensus.DiskRestored;
import chronos.consensus.EntryApplied;
import chronos.consensus.Membership;
import chronos.consensus.MembershipAdopted;
import chronos.consensus.RaftMessage;
import chronos.consensus.RaftNode;
import chronos.consensus.RaftState;
import chronos.consensus.Role;
import chronos.consensus.SnapshotInstalled;
import chronos.consensus.SnapshotRestored;
import chronos.core.NodeId;
import chronos.network.Message;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.Collection;
import java.util.EnumMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.OptionalLong;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * How one run unfolded (ADR-0014): every {@link Series} at the end of every tick from 0
 * to the run's last tick, after all events of that tick, and the {@link TimeMetric}s
 * computed from them. It replays the typed trace's observations and faults, never its
 * text, so it adds nothing to the simulation itself. A node's applied index follows its
 * applied entries, and jumps to a snapshot's index when it installs or restores one (ADR-0020).
 * A node's membership starts as its bootstrap membership and follows its
 * {@link MembershipAdopted} observations (ADR-0021). For {@link Series#CONFIRMED} it also replays
 * deliveries: the replies and granted votes each node received in its current term, within a
 * window of ticks (ADR-0025). For {@link Series#COMMITTING} it notes the last tick each node applied a
 * client command of its current term, which a leader does exactly when it commits one, within the same
 * window (ADR-0031). Two available leaders at once contradict election safety and fail loudly, unless a server
 * had lost writes in a crash before that tick (a {@link DiskRestored} note with a loss, ADR-0038): then the tick has
 * no available leader. After the first lost write the timeline leaves election safety to the monitor
 * ({@code RaftInvariants}), which still reports every split, for the rest of the run, harmless losses included.
 */
public final class Timeline {
    private final long end;
    private final long window;
    private final EnumMap<Series, long[]> samples = new EnumMap<>(Series.class);
    private final EnumMap<TimeMetric, OptionalLong> metrics = new EnumMap<>(TimeMetric.class);

    /** A leader that could commit: which node, in which term. */
    private record Leadership(NodeId node, long term) {}

    /** What the trace has shown about one node so far. */
    private static final class NodeState {
        long term;
        Role role = Role.FOLLOWER;
        boolean up = true;
        long applied;
        Membership membership;
        /** The last tick each server's reply or granted vote reached this node in its current term. */
        final TreeMap<NodeId, Long> heard = new TreeMap<>();
        /** The last tick this node applied a client command in its current term; -1 for none (ADR-0031). */
        long committed = -1;

        NodeState(Membership membership) {
            this.membership = membership;
        }
    }

    private Timeline(long end, long window) {
        this.end = end;
        this.window = window;
    }

    /**
     * The timeline of a finished run, up to the tick it ended at; the window of {@link Series#CONFIRMED} and
     * {@link Series#COMMITTING} is its minimum election timeout.
     */
    public static Timeline of(ScenarioRun run) {
        var network = run.cluster().network();
        Membership bootstrap = run.cluster().bootstrap();
        var bootstraps = new TreeMap<NodeId, Membership>();
        run.cluster().members().forEach(id -> bootstraps.put(id, bootstrap.contains(id) ? bootstrap : Membership.EMPTY));
        return of(network.trace(), bootstraps, network.now().ticks(), run.cluster().config().electionTimeoutMin());
    }

    /**
     * The timeline of a trace of these members, whose membership never changes, sampled up to
     * {@code end}; a leader is {@link Series#CONFIRMED} by what it heard, and {@link Series#COMMITTING}
     * by what it committed, in the last {@code window} ticks. The trace must be in time order, end no
     * later than {@code end}, and name only these members.
     */
    public static Timeline of(List<TraceEvent> trace, Collection<NodeId> members, long end, long window) {
        if (members.isEmpty()) {
            throw new IllegalArgumentException("A timeline needs members and a non-negative end tick");
        }
        var bootstraps = new TreeMap<NodeId, Membership>();
        Membership all = Membership.of(members);
        members.forEach(id -> bootstraps.put(id, all));
        return of(trace, bootstraps, end, window);
    }

    /**
     * Like {@link #of(List, Collection, long, long)}, for servers starting from {@code bootstraps}, each
     * server's bootstrap membership (ADR-0021); a spare's is empty.
     */
    public static Timeline of(List<TraceEvent> trace, Map<NodeId, Membership> bootstraps, long end, long window) {
        Objects.requireNonNull(trace, "trace");
        if (bootstraps.isEmpty() || end < 0) {
            throw new IllegalArgumentException("A timeline needs members and a non-negative end tick");
        }
        if (window < 1) {
            throw new IllegalArgumentException("A window of at least one tick, not " + window);
        }
        var timeline = new Timeline(end, window);
        timeline.replay(trace, new TreeMap<>(bootstraps));
        return timeline;
    }

    /** The run's last tick; samples exist for ticks 0 to {@code end()}. */
    public long end() {
        return end;
    }

    /** The series' value at the end of {@code tick}. */
    public long value(Series series, long tick) {
        if (tick < 0 || tick > end) {
            throw new IllegalArgumentException("Tick " + tick + " is outside 0.." + end);
        }
        return samples.get(series)[Math.toIntExact(tick)];
    }

    public OptionalLong metric(TimeMetric metric) {
        return metrics.get(metric);
    }

    private void replay(List<TraceEvent> trace, TreeMap<NodeId, Membership> bootstraps) {
        var nodes = new TreeMap<NodeId, NodeState>();
        bootstraps.forEach((id, membership) -> nodes.put(id, new NodeState(membership)));
        for (Series series : Series.values()) {
            samples.put(series, new long[Math.toIntExact(end + 1)]);
        }
        TreeSet<NodeId> side = null;
        long highestTerm = 0;
        long previousTime = 0;
        Leadership current = null;
        long currentSince = 0;
        long firstAvailable = -1;
        long unavailable = 0;
        long firstConfirmed = -1;
        long unconfirmed = 0;
        long firstCommitting = -1;
        long stalled = 0;
        long stall = 0;
        long longestStall = 0;
        long stale = 0;
        boolean lostWrites = false; // ADR-0038: whether a server has lost writes in a crash so far
        int next = 0;
        for (long tick = 0; tick <= end; tick++) {
            for (; next < trace.size() && trace.get(next).time().ticks() <= tick; next++) {
                TraceEvent event = trace.get(next);
                if (event.time().ticks() < previousTime) {
                    throw new IllegalArgumentException("The trace is not in time order at " + event);
                }
                previousTime = event.time().ticks();
                switch (event) {
                    case TraceEvent.Observed(_, NodeId node, RaftState state) -> {
                        NodeState known = known(nodes, node);
                        if (state.term() != known.term) {
                            known.heard.clear();
                            known.committed = -1;
                        }
                        known.term = state.term();
                        known.role = state.role();
                        highestTerm = Math.max(highestTerm, state.term());
                    }
                    case TraceEvent.Observed(_, NodeId node, EntryApplied applied) -> {
                        NodeState known = known(nodes, node);
                        known.applied = applied.index();
                        if (isClientCommand(applied) && applied.term() == known.term) {
                            known.committed = tick;
                        }
                    }
                    case TraceEvent.Observed(_, NodeId node, SnapshotInstalled installed) ->
                            known(nodes, node).applied = installed.index();
                    case TraceEvent.Observed(_, NodeId node, SnapshotRestored restored) ->
                            known(nodes, node).applied = restored.index();
                    case TraceEvent.Observed(_, NodeId node, MembershipAdopted adopted) ->
                            known(nodes, node).membership = adopted.membership();
                    case TraceEvent.Observed(_, _, DiskRestored restored) -> lostWrites |= restored.lost() > 0;
                    case TraceEvent.Crashed(_, NodeId node) -> {
                        NodeState known = known(nodes, node);
                        known.up = false;
                        known.heard.clear();
                        known.committed = -1;
                    }
                    case TraceEvent.Delivered(_, Message message) -> hear(nodes, message, tick);
                    case TraceEvent.Recovered(_, NodeId node) -> {
                        NodeState known = known(nodes, node);
                        known.up = true;
                        known.applied = 0;
                    }
                    case TraceEvent.Partitioned(_, List<NodeId> partitioned, _) -> side = new TreeSet<>(partitioned);
                    case TraceEvent.Healed _ -> side = null;
                    default -> { }
                }
            }
            Leadership available = available(nodes, side, tick, lostWrites);
            long leaders = nodes.values().stream().filter(state -> state.up && state.role == Role.LEADER).count();
            int index = Math.toIntExact(tick);
            samples.get(Series.AVAILABLE)[index] = available == null ? 0 : 1;
            samples.get(Series.LEADERS)[index] = leaders;
            samples.get(Series.TERM)[index] = highestTerm;
            samples.get(Series.APPLIED_SPREAD)[index] = spread(nodes);
            boolean confirmed = available != null && confirmed(nodes, available.node(), tick, window);
            samples.get(Series.CONFIRMED)[index] = confirmed ? 1 : 0;
            if (confirmed && firstConfirmed < 0) {
                firstConfirmed = tick;
            }
            if (!confirmed && firstConfirmed >= 0) {
                unconfirmed++;
            }
            boolean committing = available != null && committedWithin(nodes.get(available.node()), tick, window);
            samples.get(Series.COMMITTING)[index] = committing ? 1 : 0;
            if (committing && firstCommitting < 0) {
                firstCommitting = tick;
            }
            if (!committing && firstCommitting >= 0) {
                stalled++;
                stall++;
                longestStall = Math.max(longestStall, stall);
            } else {
                stall = 0;
            }
            if (!Objects.equals(available, current)) {
                current = available;
                currentSince = tick;
            }
            if (available != null && firstAvailable < 0) {
                firstAvailable = tick;
            }
            if (available == null && firstAvailable >= 0) {
                unavailable++;
            }
            if (leaders > (available == null ? 0 : 1)) {
                stale++;
            }
        }
        if (next < trace.size()) {
            throw new IllegalArgumentException("The trace continues after the end tick " + end);
        }
        metrics.put(TimeMetric.UNAVAILABLE_TICKS, firstAvailable < 0 ? OptionalLong.empty() : OptionalLong.of(unavailable));
        metrics.put(TimeMetric.STALE_TICKS, OptionalLong.of(stale));
        metrics.put(TimeMetric.SETTLED_TICK, current == null ? OptionalLong.empty() : OptionalLong.of(currentSince));
        metrics.put(TimeMetric.UNCONFIRMED_TICKS,
                firstConfirmed < 0 ? OptionalLong.empty() : OptionalLong.of(unconfirmed));
        metrics.put(TimeMetric.STALLED_TICKS, firstCommitting < 0 ? OptionalLong.empty() : OptionalLong.of(stalled));
        metrics.put(TimeMetric.LONGEST_STALL,
                firstCommitting < 0 ? OptionalLong.empty() : OptionalLong.of(longestStall));
    }

    /**
     * ADR-0031: whether {@code leader} applied a client command of its current term in the last {@code window}
     * ticks: the tick itself and the {@code window - 1} before it.
     */
    private static boolean committedWithin(NodeState leader, long tick, long window) {
        return leader.committed >= 0 && leader.committed > tick - window;
    }

    /**
     * ADR-0031: an entry a client asked for (or a scenario handed to a leader), not one servers make (a no-op,
     * a configuration entry, a registration) nor a keep-alive.
     */
    private static boolean isClientCommand(EntryApplied applied) {
        return !RaftNode.serverMade(applied.command()) && !applied.command().equals(RaftNode.KEEPALIVE);
    }

    /**
     * ADR-0025: a reply ({@code AppendReply}, success or refusal; since ADR-0034 also a {@code SnapshotReply}) or
     * a granted vote delivered in the receiver's current term means the receiver heard from its sender at
     * {@code tick}.
     */
    private static void hear(TreeMap<NodeId, NodeState> nodes, Message message, long tick) {
        NodeState receiver = nodes.get(message.destination());
        if (receiver == null) {
            return; // a client
        }
        long term = switch (message.body()) {
            case RaftMessage.AppendReply reply -> reply.term();
            case RaftMessage.SnapshotReply reply -> reply.term(); // ADR-0034: a chunk's answer, like an AppendReply
            case RaftMessage.VoteReply vote when vote.granted() -> vote.term();
            default -> -1;
        };
        if (term == receiver.term) {
            receiver.heard.put(message.source(), tick);
        }
    }

    /**
     * Whether {@code leader} heard, in the last {@code window} ticks, from servers that with itself
     * are a majority of its own membership; {@link Membership#isMajority} counts members only.
     */
    private static boolean confirmed(TreeMap<NodeId, NodeState> nodes, NodeId leader, long tick, long window) {
        NodeState state = nodes.get(leader);
        var heard = new TreeSet<NodeId>();
        heard.add(leader);
        state.heard.forEach((server, at) -> {
            if (at > tick - window) {
                heard.add(server);
            }
        });
        return state.membership.isMajority(heard);
    }

    /**
     * The up leader whose side's up members of its own membership are a majority of it and hold
     * no higher term, or null. Two at once would contradict election safety, so that fails loudly, unless servers
     * had lost writes before ({@code lostWrites}, ADR-0038): then neither is available, and election safety is the
     * monitor's to check.
     */
    private static Leadership available(TreeMap<NodeId, NodeState> nodes, TreeSet<NodeId> side, long tick,
            boolean lostWrites) {
        var found = new ArrayList<Leadership>();
        for (var entry : nodes.entrySet()) {
            NodeState leader = entry.getValue();
            if (!leader.up || leader.role != Role.LEADER) {
                continue;
            }
            boolean onSide = side != null && side.contains(entry.getKey());
            var reachable = new TreeSet<NodeId>();
            long highest = 0;
            for (var other : nodes.entrySet()) {
                boolean sameSide = side == null || side.contains(other.getKey()) == onSide;
                if (other.getValue().up && sameSide && leader.membership.contains(other.getKey())) {
                    reachable.add(other.getKey());
                    highest = Math.max(highest, other.getValue().term);
                }
            }
            if (leader.membership.isMajority(reachable) && leader.term >= highest) {
                found.add(new Leadership(entry.getKey(), leader.term));
            }
        }
        if (found.size() > 1 && !lostWrites) {
            throw new IllegalStateException("Two available leaders at t=" + tick + ": " + found);
        }
        if (found.size() > 1) {
            return null; // ADR-0038: a split after lost writes; neither leader serves the whole cluster
        }
        return found.isEmpty() ? null : found.getFirst();
    }

    /** The highest applied index minus the lowest among up nodes; 0 when none is up. */
    private static long spread(TreeMap<NodeId, NodeState> nodes) {
        long low = Long.MAX_VALUE;
        long high = Long.MIN_VALUE;
        for (NodeState state : nodes.values()) {
            if (state.up) {
                low = Math.min(low, state.applied);
                high = Math.max(high, state.applied);
            }
        }
        return low == Long.MAX_VALUE ? 0 : high - low;
    }

    private static NodeState known(TreeMap<NodeId, NodeState> nodes, NodeId node) {
        NodeState state = nodes.get(node);
        if (state == null) {
            throw new IllegalArgumentException("The trace names " + node + ", which is not a member");
        }
        return state;
    }
}
