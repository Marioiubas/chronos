package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * Checks Raft invariants over a trace (ADR-0008, ADR-0009). This is evidence about one
 * observed run, not a proof for all runs.
 *
 * <p>{@link #violations} reads the observations in trace order:
 * <ul>
 *   <li>Election safety: at most one leader per term.</li>
 *   <li>Term monotonicity: a node's observed term never decreases.</li>
 *   <li>Vote discipline: within a term, a node's vote never changes once cast.</li>
 *   <li>Leader legitimacy: a node becomes leader only after a majority of the
 *       cluster was observed voting for it in that term.</li>
 *   <li>Pre-vote keeps the term (ADR-0012): a node becomes a pre-candidate only in
 *       the term of its previous observation.</li>
 *   <li>One leadership per term (ADR-0013): once a node is observed in a term as
 *       anything but leader after leading it, it never leads that term again, across
 *       incarnations. Only an election makes a leader, and an election raises the term.</li>
 *   <li>State-machine safety: no two different entries are ever applied at one
 *       index, across nodes and incarnations.</li>
 *   <li>Apply order: each incarnation of a node applies indexes 1, 2, 3, ... with
 *       no gaps or repeats; a recovery starts again from 1.</li>
 *   <li>Exactly-once execution (ADR-0016): each incarnation of a node executes a client
 *       request at most once, and ignores a request as a duplicate only after executing
 *       it. A recovery starts again, because the node applies its log again.</li>
 *   <li>Read values (ADR-0018): an answered read's value is the key's value in the
 *       executed log at the read's index.</li>
 *   <li>Linearizable reads (ADR-0018): a {@link ReadMode#READ_INDEX} read is never stale
 *       ({@link Reads}). A {@link ReadMode#LOCAL} read may be.</li>
 *   <li>Transfer discipline (ADR-0019): a node starts a leadership transfer only while it is
 *       observed leading that term, and appends nothing until the transfer ends, by an abort
 *       or by any observation of it not leading that term.</li>
 * </ul>
 *
 * <p>{@link #logViolations} checks the durable logs at the end of a run:
 * <ul>
 *   <li>Log matching: two logs with the same term at an index are identical up to it.</li>
 *   <li>Leader completeness (end-of-run form): every applied entry is stored in a
 *       majority of logs and in the log of the last observed leader.</li>
 * </ul>
 */
public final class RaftInvariants {
    private RaftInvariants() {}

    /** Violations in observation order; empty when every check passes. */
    public static List<String> violations(List<TraceEvent> trace, int clusterSize) {
        if (clusterSize < 1) {
            throw new IllegalArgumentException("Cluster size must be positive");
        }
        var checker = new TraceChecker(clusterSize);
        var reads = new Reads();
        for (TraceEvent event : trace) {
            reads.accept(event).ifPresent(checker::onRead);
            switch (event) {
                case TraceEvent.Observed(SimTime time, NodeId node, RaftState state) ->
                        checker.onState(time, node, state);
                case TraceEvent.Observed(SimTime time, NodeId node, EntryApplied entry) ->
                        checker.onApplied(time, node, entry);
                case TraceEvent.Observed(SimTime time, NodeId node, EntryAppended entry) ->
                        checker.onAppended(time, node, entry);
                case TraceEvent.Observed(SimTime time, NodeId node, TransferStarted transfer) ->
                        checker.onTransferStarted(time, node, transfer);
                case TraceEvent.Observed(_, NodeId node, TransferAborted _) -> checker.onTransferAborted(node);
                case TraceEvent.Recovered(_, NodeId node) -> checker.onRecovered(node);
                default -> { }
            }
        }
        return List.copyOf(checker.errors);
    }

    /**
     * Log matching and leader completeness over the final durable logs of every
     * member, using the entries the trace shows as applied.
     */
    public static List<String> logViolations(Map<NodeId, List<LogEntry>> finalLogs, List<TraceEvent> trace) {
        var logs = new TreeMap<NodeId, List<LogEntry>>(finalLogs);
        var errors = new ArrayList<String>();
        var nodes = List.copyOf(logs.keySet());
        for (int i = 0; i < nodes.size(); i++) {
            for (int j = i + 1; j < nodes.size(); j++) {
                checkMatching(nodes.get(i), logs.get(nodes.get(i)), nodes.get(j), logs.get(nodes.get(j)), errors);
            }
        }
        var lastLeader = leaders(trace).lastEntry();
        if (lastLeader != null && !logs.containsKey(lastLeader.getValue())) {
            throw new IllegalArgumentException("No final log for leader " + lastLeader.getValue());
        }
        for (Map.Entry<Long, LogEntry> applied : appliedEntries(trace).entrySet()) {
            long index = applied.getKey();
            LogEntry entry = applied.getValue();
            long stored = logs.values().stream().filter(log -> holds(log, index, entry)).count();
            if (stored * 2 <= logs.size()) {
                errors.add("applied entry " + index + " " + entry + " is stored on only " + stored
                        + " of " + logs.size() + " logs");
            }
            if (lastLeader != null && !holds(logs.get(lastLeader.getValue()), index, entry)) {
                errors.add("applied entry " + index + " " + entry + " is missing from the log of "
                        + lastLeader.getValue() + ", leader of term " + lastLeader.getKey());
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

    /** The first entry applied at each index anywhere in the trace. */
    private static TreeMap<Long, LogEntry> appliedEntries(List<TraceEvent> trace) {
        var applied = new TreeMap<Long, LogEntry>();
        for (TraceEvent event : trace) {
            if (event instanceof TraceEvent.Observed(_, _, EntryApplied entry)) {
                applied.putIfAbsent(entry.index(), new LogEntry(entry.term(), entry.command(), entry.request()));
            }
        }
        return applied;
    }

    /** The highest index where both logs hold the same term must head identical prefixes. */
    private static void checkMatching(NodeId first, List<LogEntry> firstLog, NodeId second,
            List<LogEntry> secondLog, List<String> errors) {
        for (int index = Math.min(firstLog.size(), secondLog.size()); index >= 1; index--) {
            if (firstLog.get(index - 1).term() == secondLog.get(index - 1).term()) {
                if (!firstLog.subList(0, index).equals(secondLog.subList(0, index))) {
                    errors.add("logs of " + first + " and " + second + " have the same term at index "
                            + index + " but different entries up to it");
                }
                return;
            }
        }
    }

    private static boolean holds(List<LogEntry> log, long index, LogEntry entry) {
        return index <= log.size() && log.get(Math.toIntExact(index - 1)).equals(entry);
    }

    /** What the trace has shown so far, and the violations found in it. */
    private static final class TraceChecker {
        private final int clusterSize;
        private final List<String> errors = new ArrayList<>();
        private final TreeMap<Long, NodeId> leaders = new TreeMap<>();
        private final TreeMap<NodeId, Long> lastTerm = new TreeMap<>();
        /** Each node's last observed role, kept across a crash so a recovery shows leadership ending. */
        private final TreeMap<NodeId, Role> lastRole = new TreeMap<>();
        /** For each node, the terms in which its leadership has already ended. */
        private final TreeMap<NodeId, TreeSet<Long>> leadershipsEnded = new TreeMap<>();
        private final TreeMap<Long, TreeMap<NodeId, NodeId>> votes = new TreeMap<>();
        private final TreeMap<Long, LogEntry> applied = new TreeMap<>();
        private final TreeMap<NodeId, Long> nextApply = new TreeMap<>();
        /** Each node incarnation's executed client requests. */
        private final TreeMap<NodeId, TreeSet<RequestId>> executed = new TreeMap<>();
        /** The transfer each leader is making now, if any. */
        private final TreeMap<NodeId, TransferStarted> transferring = new TreeMap<>();

        private TraceChecker(int clusterSize) {
            this.clusterSize = clusterSize;
        }

        void onState(SimTime time, NodeId node, RaftState state) {
            String at = at(time, node);
            Long previousTerm = lastTerm.put(node, state.term());
            Role previousRole = lastRole.put(node, state.role());
            TransferStarted transfer = transferring.get(node);
            if (transfer != null && (state.role() != Role.LEADER || state.term() != transfer.term())) {
                transferring.remove(node);
            }
            var ended = leadershipsEnded.computeIfAbsent(node, id -> new TreeSet<>());
            if (previousRole == Role.LEADER && state.role() != Role.LEADER) {
                ended.add(previousTerm);
            }
            if (state.role() == Role.LEADER && ended.contains(state.term())) {
                errors.add(at + "leads term " + state.term() + " again after its leadership of that term ended");
            }
            if (previousTerm != null && state.term() < previousTerm) {
                errors.add(at + "term decreased from " + previousTerm + " to " + state.term());
            }
            if (state.role() == Role.PRE_CANDIDATE && (previousTerm == null || state.term() != previousTerm)) {
                errors.add(at + "became a pre-candidate in term " + state.term()
                        + (previousTerm == null ? " without an earlier state" : " after term " + previousTerm));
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

        void onApplied(SimTime time, NodeId node, EntryApplied applied) {
            String at = at(time, node);
            long expected = nextApply.getOrDefault(node, 1L);
            if (applied.index() != expected) {
                errors.add(at + "applied index " + applied.index() + " but its next index was " + expected);
            }
            nextApply.put(node, applied.index() + 1);
            if (applied.request() != null) {
                boolean first = executed.computeIfAbsent(node, id -> new TreeSet<>()).add(applied.request());
                if (applied.executed() && !first) {
                    errors.add(at + "executed request " + applied.request() + " again at index " + applied.index());
                }
                if (applied.duplicate() && first) {
                    errors.add(at + "ignored request " + applied.request() + " at index " + applied.index()
                            + " without having executed it");
                }
            }
            var entry = new LogEntry(applied.term(), applied.command(), applied.request());
            LogEntry first = this.applied.putIfAbsent(applied.index(), entry);
            if (first != null && !first.equals(entry)) {
                errors.add(at + "applied " + entry + " at index " + applied.index() + " where " + first
                        + " was applied before");
            }
        }

        void onAppended(SimTime time, NodeId node, EntryAppended entry) {
            TransferStarted transfer = transferring.get(node);
            if (transfer != null) {
                errors.add(at(time, node) + "appended entry " + entry.index() + " while transferring to "
                        + transfer.target());
            }
        }

        void onTransferStarted(SimTime time, NodeId node, TransferStarted transfer) {
            if (lastRole.get(node) != Role.LEADER || lastTerm.get(node) != transfer.term()) {
                errors.add(at(time, node) + "started a transfer to " + transfer.target() + " in term "
                        + transfer.term() + " without leading it");
            }
            transferring.put(node, transfer);
        }

        void onTransferAborted(NodeId node) {
            transferring.remove(node);
        }

        void onRead(Reads.Outcome outcome) {
            String at = at(outcome.answeredAt(), outcome.client());
            QueryAnswered read = outcome.read();
            if (!outcome.valueMatches()) {
                errors.add(at + "read " + read.key() + "=" + read.value() + " at index " + read.index()
                        + " where the log gives " + outcome.expected());
            }
            if (read.mode() == ReadMode.READ_INDEX && outcome.stale()) {
                errors.add(at + "linearizable read of " + read.key() + " at index " + read.index()
                        + " missed a write acknowledged at index " + outcome.acknowledgedIndex() + " before it began");
            }
        }

        void onRecovered(NodeId node) {
            nextApply.remove(node);
            executed.remove(node);
        }

        private static String at(SimTime time, NodeId node) {
            return "t=" + time.ticks() + " " + node + ": ";
        }
    }
}
