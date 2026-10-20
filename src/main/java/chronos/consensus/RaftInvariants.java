package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.TreeMap;

/**
 * Checks Raft election invariants over the {@link RaftState} observations in a trace
 * (ADR-0008). This is evidence about one observed run, not a proof for all runs.
 *
 * <ul>
 *   <li>Election safety: at most one leader per term.</li>
 *   <li>Term monotonicity: a node's observed term never decreases.</li>
 *   <li>Vote discipline: within a term, a node's vote never changes once cast.</li>
 *   <li>Leader legitimacy: a node becomes leader only after a majority of the
 *       cluster was observed voting for it in that term.</li>
 * </ul>
 */
public final class RaftInvariants {
    private RaftInvariants() {}

    /** Violations in observation order; empty when every check passes. */
    public static List<String> violations(List<TraceEvent> trace, int clusterSize) {
        if (clusterSize < 1) {
            throw new IllegalArgumentException("Cluster size must be positive");
        }
        var errors = new ArrayList<String>();
        var leaders = new TreeMap<Long, NodeId>();
        var lastTerm = new TreeMap<NodeId, Long>();
        var votes = new TreeMap<Long, TreeMap<NodeId, NodeId>>();
        for (TraceEvent event : trace) {
            if (!(event instanceof TraceEvent.Observed(SimTime time, NodeId node, RaftState state))) {
                continue;
            }
            String at = "t=" + time.ticks() + " " + node + ": ";
            Long previousTerm = lastTerm.put(node, state.term());
            if (previousTerm != null && state.term() < previousTerm) {
                errors.add(at + "term decreased from " + previousTerm + " to " + state.term());
            }
            var votesInTerm = votes.computeIfAbsent(state.term(), term -> new TreeMap<>());
            if (state.votedFor() != null) {
                NodeId earlier = votesInTerm.putIfAbsent(node, state.votedFor());
                if (earlier != null && !earlier.equals(state.votedFor())) {
                    errors.add(at + "changed its term-" + state.term() + " vote from " + earlier
                            + " to " + state.votedFor());
                }
            }
            if (state.role() == Role.LEADER) {
                NodeId existing = leaders.putIfAbsent(state.term(), node);
                if (existing != null && !existing.equals(node)) {
                    errors.add(at + "second leader in term " + state.term() + " (first: " + existing + ")");
                }
                long supporters = votesInTerm.values().stream().filter(node::equals).count();
                if (existing == null && supporters * 2 <= clusterSize) {
                    errors.add(at + "leader in term " + state.term() + " with only " + supporters
                            + " observed votes of " + clusterSize);
                }
            }
        }
        return List.copyOf(errors);
    }

    /** The first observed leader of each term, in term order. */
    public static TreeMap<Long, NodeId> leaders(List<TraceEvent> trace) {
        var leaders = new TreeMap<Long, NodeId>();
        for (TraceEvent event : trace) {
            if (event instanceof TraceEvent.Observed(_, NodeId node, RaftState state)
                    && state.role() == Role.LEADER) {
                leaders.putIfAbsent(state.term(), node);
            }
        }
        return leaders;
    }
}
