package chronos.experiment;

import chronos.consensus.EntryApplied;
import chronos.consensus.RaftState;
import chronos.consensus.Role;
import chronos.consensus.SnapshotInstalled;
import chronos.consensus.SnapshotRestored;
import chronos.core.NodeId;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.Collection;
import java.util.EnumMap;
import java.util.List;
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
 */
public final class Timeline {
    private final long end;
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
    }

    private Timeline(long end) {
        this.end = end;
    }

    /** The timeline of a finished run, up to the tick it ended at. */
    public static Timeline of(ScenarioRun run) {
        var network = run.cluster().network();
        return of(network.trace(), run.cluster().members(), network.now().ticks());
    }

    /**
     * The timeline of a trace of these members, sampled up to {@code end}. The trace must
     * be in time order, end no later than {@code end}, and name only these members.
     */
    public static Timeline of(List<TraceEvent> trace, Collection<NodeId> members, long end) {
        Objects.requireNonNull(trace, "trace");
        if (members.isEmpty() || end < 0) {
            throw new IllegalArgumentException("A timeline needs members and a non-negative end tick");
        }
        var timeline = new Timeline(end);
        timeline.replay(trace, new TreeSet<>(members));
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

    private void replay(List<TraceEvent> trace, TreeSet<NodeId> members) {
        var nodes = new TreeMap<NodeId, NodeState>();
        members.forEach(id -> nodes.put(id, new NodeState()));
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
        long stale = 0;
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
                        known.term = state.term();
                        known.role = state.role();
                        highestTerm = Math.max(highestTerm, state.term());
                    }
                    case TraceEvent.Observed(_, NodeId node, EntryApplied applied) -> known(nodes, node).applied = applied.index();
                    case TraceEvent.Observed(_, NodeId node, SnapshotInstalled installed) ->
                            known(nodes, node).applied = installed.index();
                    case TraceEvent.Observed(_, NodeId node, SnapshotRestored restored) ->
                            known(nodes, node).applied = restored.index();
                    case TraceEvent.Crashed(_, NodeId node) -> known(nodes, node).up = false;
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
            Leadership available = available(nodes, side, members.size(), tick);
            long leaders = nodes.values().stream().filter(state -> state.up && state.role == Role.LEADER).count();
            int index = Math.toIntExact(tick);
            samples.get(Series.AVAILABLE)[index] = available == null ? 0 : 1;
            samples.get(Series.LEADERS)[index] = leaders;
            samples.get(Series.TERM)[index] = highestTerm;
            samples.get(Series.APPLIED_SPREAD)[index] = spread(nodes);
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
    }

    /**
     * The up leader whose side's up nodes are a majority of the members and hold no higher
     * term, or null. Two at once would contradict election safety, so that fails loudly.
     */
    private static Leadership available(TreeMap<NodeId, NodeState> nodes, TreeSet<NodeId> side, int members, long tick) {
        var found = new ArrayList<Leadership>();
        for (var entry : nodes.entrySet()) {
            NodeState leader = entry.getValue();
            if (!leader.up || leader.role != Role.LEADER) {
                continue;
            }
            boolean onSide = side != null && side.contains(entry.getKey());
            long reachable = 0;
            long highest = 0;
            for (var other : nodes.entrySet()) {
                boolean sameSide = side == null || side.contains(other.getKey()) == onSide;
                if (other.getValue().up && sameSide) {
                    reachable++;
                    highest = Math.max(highest, other.getValue().term);
                }
            }
            if (reachable * 2 > members && leader.term >= highest) {
                found.add(new Leadership(entry.getKey(), leader.term));
            }
        }
        if (found.size() > 1) {
            throw new IllegalStateException("Two available leaders at t=" + tick + ": " + found);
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
