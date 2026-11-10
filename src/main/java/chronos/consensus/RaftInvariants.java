package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Objects;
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
 *       cluster was observed voting for it in that term; with memberships (ADR-0021), a
 *       majority of the members of its own latest membership, and with a joint membership
 *       (ADR-0032), a majority of each half.</li>
 *   <li>Pre-vote keeps the term (ADR-0012): a node becomes a pre-candidate only in
 *       the term of its previous observation.</li>
 *   <li>One leadership per term (ADR-0013): once a node is observed in a term as
 *       anything but leader after leading it, it never leads that term again, across
 *       incarnations. Only an election makes a leader, and an election raises the term.</li>
 *   <li>State-machine safety: no two different entries are ever applied at one
 *       index, across nodes and incarnations.</li>
 *   <li>Apply order: each incarnation of a node applies indexes 1, 2, 3, ... with
 *       no gaps or repeats; a recovery starts again from 1. After installing or restoring a
 *       snapshot at {@code k} (ADR-0020), the next applied index is {@code k + 1}.</li>
 *   <li>Exactly-once execution (ADR-0016): each incarnation of a node executes a client
 *       request at most once, and ignores a request as a duplicate only after executing
 *       it. A recovery starts again, because the node applies its log again. Installing or
 *       restoring a snapshot at {@code k} sets the requests executed to those of the entries
 *       applied, anywhere, at indexes up to {@code k}.</li>
 *   <li>Snapshots (ADR-0020): a node takes a snapshot only at the index it applied last, and
 *       every snapshot taken, installed, or restored at {@code k} has the term of the entry
 *       applied at {@code k}.</li>
 *   <li>Read values (ADR-0018): an answered read's value is the key's value in the
 *       executed log at the read's index.</li>
 *   <li>Linearizable reads (ADR-0018, ADR-0022): a {@link ReadMode#READ_INDEX} or
 *       {@link ReadMode#FOLLOWER} read is never stale ({@link Reads}), nor a {@link ReadMode#LEASE} one
 *       (ADR-0024): a stale lease read is a violation whatever broke the bound. A {@link ReadMode#LOCAL}
 *       read may be, and so may a {@link ReadMode#SERIALIZABLE} one (ADR-0035).</li>
 *   <li>Transfer discipline (ADR-0019): a node starts a leadership transfer only while it is
 *       observed leading that term, only to another member of its latest membership (ADR-0033;
 *       another node, without memberships), and appends nothing until the transfer ends, by an
 *       abort or by any observation of it not leading that term.</li>
 *   <li>Configuration discipline (ADR-0021): a node appends a configuration entry only one
 *       server apart from its latest membership, or into a joint membership that leaves it, or out
 *       of a joint membership to its incoming members (ADR-0032), after applying the entry that
 *       membership comes from and an entry of the new entry's term. Each node's membership starts as its bootstrap
 *       membership and follows its {@link MembershipAdopted} observations, across crashes.</li>
 *   <li>Session records (ADR-0023): each node incarnation opens a registered session when it applies
 *       its registration entry, and runs or ignores a request in a registered session only while that
 *       session is open there; it answers one as expired only when the session is not. It expires only
 *       open sessions, and every node that applies an index expires the same sessions just before it.
 *       Installing or restoring a snapshot at {@code k} opens the sessions registered at indexes up to
 *       {@code k} and not expired at any of them.</li>
 *   <li>Registrations and the bound (ADR-0030): a registration opens a session only while no session it
 *       opened is open on that node, and is ignored as a duplicate only while one is, which it then uses;
 *       every node that applies a registration opens a session there or ignores it alike. A session is
 *       evicted only just before a registration that opens one, and only the least recently used open
 *       session: the one whose latest applied entry has the lowest index. Every node that applies an index
 *       evicts there the sessions the first one evicted, and expires by time those it expired by time. A
 *       registration is not held to the exactly-once rule above: once its session is gone, a later copy may
 *       open another.</li>
 *   <li>FIFO client order (ADR-0028): each node incarnation runs a request whose entry names the
 *       client's write before it only after it ran that write, itself or through a snapshot it
 *       installed or restored.</li>
 *   <li>What a client has seen (ADR-0036): a read whose query carried the index its client had seen is served at
 *       an index no lower than the first execution of any write of that client whose success the client had heard,
 *       nor than any earlier answer it had heard, before it sent that query ({@link Reads}), in every read mode.
 *       Clients never recover, so this holds per client for the whole run.</li>
 *   <li>Disks (ADR-0038): a server that recovered from what its disk held ({@link DiskRestored}) is checked from that
 *       state on: its term and vote are those its disk kept, so losing a write is not itself a violation; what it
 *       does after (two leaders in a term, a second leadership of a term, an index applied twice with different
 *       entries) is checked as above. A server that halted ({@link Halted}) met a state Raft rules out: a violation.</li>
 * </ul>
 *
 * <p>{@link #logViolations} checks the durable logs at the end of a run. A log holds the entries
 * after its node's snapshot index (ADR-0020), 0 without a snapshot:
 * <ul>
 *   <li>Log matching: two logs with the same term at an index are identical up to it, among
 *       the indexes both keep.</li>
 *   <li>Leader completeness (end-of-run form): every applied entry is stored in the logs of a
 *       majority of the latest committed membership (the membership of the last configuration
 *       entry applied anywhere, else the initial one; every node, without memberships; a majority
 *       of each half, for a committed joint membership, ADR-0032) and in the
 *       log of the last observed leader. A log whose snapshot covers the index counts as storing
 *       it: the snapshot rules above check its term.</li>
 * </ul>
 *
 * <p>{@link #stateViolations} checks the state machines at the end of a run (ADR-0034): servers that
 * applied through the same index hold the same state machine (keys, sessions and floors, registered
 * sessions, commands executed), however each got there (applying entries, restoring its snapshot, or
 * installing a leader's, whole or in chunks). It compares end states only: a state that differed
 * earlier and was overwritten since goes unseen.
 */
public final class RaftInvariants {
    private RaftInvariants() {}

    /**
     * ADR-0034: one violation for each server whose state differs from that of the first server, in node order, that
     * applied through the same index; {@code applied} and {@code states} give every server's applied index and state
     * (compared with {@code equals}). Empty when the states agree.
     */
    public static List<String> stateViolations(Map<NodeId, Long> applied, Map<NodeId, ?> states) {
        if (!applied.keySet().equals(states.keySet())) {
            throw new IllegalArgumentException("Applied indexes for " + applied.keySet() + " but states for "
                    + states.keySet());
        }
        var errors = new ArrayList<String>();
        var first = new TreeMap<Long, NodeId>();
        for (NodeId node : new TreeSet<>(applied.keySet())) {
            NodeId reference = first.putIfAbsent(applied.get(node), node);
            if (reference != null && !states.get(reference).equals(states.get(node))) {
                errors.add(node + " applied through index " + applied.get(node) + " like " + reference
                        + " but holds the state " + states.get(node) + " where " + reference + " holds "
                        + states.get(reference));
            }
        }
        return List.copyOf(errors);
    }

    /**
     * Violations in observation order, for a cluster of {@code clusterSize} whose membership never
     * changes; empty when every check passes.
     */
    public static List<String> violations(List<TraceEvent> trace, int clusterSize) {
        if (clusterSize < 1) {
            throw new IllegalArgumentException("Cluster size must be positive");
        }
        return violations(trace, new TraceChecker(clusterSize, Map.of()));
    }

    /**
     * Violations in observation order for servers starting from {@code bootstraps}, every server's
     * bootstrap membership (ADR-0021); empty when every check passes.
     */
    public static List<String> violations(List<TraceEvent> trace, Map<NodeId, Membership> bootstraps) {
        if (bootstraps.isEmpty()) {
            throw new IllegalArgumentException("Bootstrap memberships for at least one server");
        }
        return violations(trace, new TraceChecker(0, bootstraps));
    }

    private static List<String> violations(List<TraceEvent> trace, TraceChecker checker) {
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
                case TraceEvent.Observed(SimTime time, NodeId node, SnapshotTaken taken) ->
                        checker.onSnapshotTaken(time, node, taken);
                case TraceEvent.Observed(SimTime time, NodeId node, SnapshotInstalled installed) ->
                        checker.onSnapshotLoaded(time, node, "installed", installed.index(), installed.term());
                case TraceEvent.Observed(SimTime time, NodeId node, SnapshotRestored restored) ->
                        checker.onSnapshotLoaded(time, node, "restored", restored.index(), restored.term());
                case TraceEvent.Observed(_, NodeId node, MembershipAdopted adopted) -> checker.onAdopted(node, adopted);
                case TraceEvent.Observed(SimTime time, NodeId node, SessionExpired expired) ->
                        checker.onSessionExpired(time, node, expired);
                case TraceEvent.Observed(_, NodeId node, DiskRestored restored) -> checker.onDiskRestored(node, restored);
                case TraceEvent.Observed(SimTime time, NodeId node, Halted halted) ->
                        checker.errors.add(TraceChecker.at(time, node) + "halted: " + halted.reason());
                case TraceEvent.Recovered(_, NodeId node) -> checker.onRecovered(node);
                default -> { }
            }
        }
        return List.copyOf(checker.errors);
    }

    /**
     * Log matching and leader completeness over the final durable logs of every
     * member of a cluster whose membership never changes, using the entries the trace shows as
     * applied. Every log starts at index 1.
     */
    public static List<String> logViolations(Map<NodeId, List<LogEntry>> finalLogs, List<TraceEvent> trace) {
        var offsets = new TreeMap<NodeId, Long>();
        finalLogs.keySet().forEach(node -> offsets.put(node, 0L));
        return logViolations(finalLogs, offsets, trace);
    }

    /**
     * Like {@link #logViolations(Map, List)}, for logs that start after their node's snapshot
     * index (ADR-0020): {@code offsets} gives it for every node with a log.
     */
    public static List<String> logViolations(Map<NodeId, List<LogEntry>> finalLogs, Map<NodeId, Long> offsets,
            List<TraceEvent> trace) {
        return logViolations(finalLogs, offsets, Membership.of(finalLogs.keySet()), trace);
    }

    /**
     * Like {@link #logViolations(Map, Map, List)}, for a cluster that started with the members of
     * {@code bootstrap} and may have changed them (ADR-0021): an applied entry must be stored in
     * the logs of a majority of the latest committed membership, a majority of each half for a
     * committed joint membership (ADR-0032).
     */
    public static List<String> logViolations(Map<NodeId, List<LogEntry>> finalLogs, Map<NodeId, Long> offsets,
            Membership bootstrap, List<TraceEvent> trace) {
        var logs = new TreeMap<NodeId, List<LogEntry>>(finalLogs);
        if (!offsets.keySet().equals(logs.keySet())) {
            throw new IllegalArgumentException("Offsets for " + offsets.keySet() + " but logs for " + logs.keySet());
        }
        Membership committed = committedMembership(trace, bootstrap);
        if (!logs.keySet().containsAll(committed.members())) {
            throw new IllegalArgumentException("No final log for every member of " + committed);
        }
        var errors = new ArrayList<String>();
        var nodes = List.copyOf(logs.keySet());
        for (int i = 0; i < nodes.size(); i++) {
            for (int j = i + 1; j < nodes.size(); j++) {
                NodeId first = nodes.get(i);
                NodeId second = nodes.get(j);
                checkMatching(first, logs.get(first), offsets.get(first), second, logs.get(second), offsets.get(second),
                        errors);
            }
        }
        var lastLeader = leaders(trace).lastEntry();
        if (lastLeader != null && !logs.containsKey(lastLeader.getValue())) {
            throw new IllegalArgumentException("No final log for leader " + lastLeader.getValue());
        }
        for (Map.Entry<Long, LogEntry> applied : appliedEntries(trace).entrySet()) {
            long index = applied.getKey();
            LogEntry entry = applied.getValue();
            var storing = nodes.stream().filter(node -> holds(logs.get(node), offsets.get(node), index, entry)).toList();
            if (!committed.isMajority(storing)) {
                long stored = storing.stream().filter(committed::contains).count();
                errors.add("applied entry " + index + " " + entry + " is stored on only " + stored
                        + " of " + committed.size() + " logs");
            }
            NodeId leader = lastLeader == null ? null : lastLeader.getValue();
            if (leader != null && !holds(logs.get(leader), offsets.get(leader), index, entry)) {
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

    /**
     * The membership of the configuration entry at the highest index applied anywhere in the
     * trace, else {@code bootstrap} (ADR-0021).
     */
    public static Membership committedMembership(List<TraceEvent> trace, Membership bootstrap) {
        Membership committed = bootstrap;
        long highest = 0;
        for (TraceEvent event : trace) {
            if (event instanceof TraceEvent.Observed(_, _, EntryApplied entry) && entry.membership() != null
                    && entry.index() > highest) {
                committed = entry.membership();
                highest = entry.index();
            }
        }
        return committed;
    }

    /** The first entry applied at each index anywhere in the trace. */
    private static TreeMap<Long, LogEntry> appliedEntries(List<TraceEvent> trace) {
        var applied = new TreeMap<Long, LogEntry>();
        for (TraceEvent event : trace) {
            if (event instanceof TraceEvent.Observed(_, _, EntryApplied entry)) {
                applied.putIfAbsent(entry.index(), entry.entry());
            }
        }
        return applied;
    }

    /**
     * Among the indexes both logs keep, the highest where they hold the same term must head
     * identical entries from the first index both keep.
     */
    private static void checkMatching(NodeId first, List<LogEntry> firstLog, long firstOffset, NodeId second,
            List<LogEntry> secondLog, long secondOffset, List<String> errors) {
        long from = Math.max(firstOffset, secondOffset) + 1;
        for (long index = Math.min(firstOffset + firstLog.size(), secondOffset + secondLog.size()); index >= from;
                index--) {
            if (entry(firstLog, firstOffset, index).term() == entry(secondLog, secondOffset, index).term()) {
                for (long earlier = from; earlier <= index; earlier++) {
                    if (!entry(firstLog, firstOffset, earlier).equals(entry(secondLog, secondOffset, earlier))) {
                        errors.add("logs of " + first + " and " + second + " have the same term at index "
                                + index + " but different entries up to it");
                        return;
                    }
                }
                return;
            }
        }
    }

    /** The entry at absolute {@code index} of a log that starts after {@code offset}. */
    private static LogEntry entry(List<LogEntry> log, long offset, long index) {
        return log.get(Math.toIntExact(index - offset - 1));
    }

    /** Whether the log holds {@code entry} at {@code index}; an index its snapshot covers counts as held. */
    private static boolean holds(List<LogEntry> log, long offset, long index, LogEntry entry) {
        return index <= offset || (index <= offset + log.size() && entry(log, offset, index).equals(entry));
    }

    /** What the trace has shown so far, and the violations found in it. */
    private static final class TraceChecker {
        /** The cluster size without memberships; 0 when every server has a bootstrap membership. */
        private final int clusterSize;
        /** Each server's latest membership and the index it comes from (ADR-0021); empty without memberships. */
        private final TreeMap<NodeId, Membership> memberships = new TreeMap<>();
        private final TreeMap<NodeId, Long> membershipIndexes = new TreeMap<>();
        /** The term of the entry each node incarnation applied last, its snapshot's after loading one. */
        private final TreeMap<NodeId, Long> lastAppliedTerm = new TreeMap<>();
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
        /**
         * Each node incarnation's open registered sessions (ADR-0023): the registration that opened each, as
         * its identity, and the index of the latest entry applied in it (ADR-0030).
         */
        private final TreeMap<NodeId, TreeMap<Long, Open>> openSessions = new TreeMap<>();
        /** ADR-0030: whether the registration at each index opened a session, as the first node to apply it decided. */
        private final TreeMap<Long, Boolean> registrationOpened = new TreeMap<>();
        /** ADR-0030: the sessions each node evicted since it last applied an entry, which must open a session. */
        private final TreeMap<NodeId, TreeSet<Long>> evicting = new TreeMap<>();
        /**
         * The sessions each node expired since it last applied an entry, before the next one, each marked as
         * evicted (ADR-0030) or expired by time.
         */
        private final TreeMap<NodeId, TreeMap<Long, Boolean>> expiring = new TreeMap<>();
        /** The sessions expired just before each index, and how, as the first node to apply it expired them. */
        private final TreeMap<Long, TreeMap<Long, Boolean>> expiredAt = new TreeMap<>();

        private TraceChecker(int clusterSize, Map<NodeId, Membership> bootstraps) {
            this.clusterSize = clusterSize;
            bootstraps.forEach((node, membership) -> {
                memberships.put(node, Objects.requireNonNull(membership, "membership"));
                membershipIndexes.put(node, 0L);
            });
        }

        /** The node's latest membership, or null without memberships. */
        private Membership membershipOf(NodeId node) {
            Membership membership = memberships.get(node);
            if (membership == null && clusterSize == 0) {
                throw new IllegalArgumentException("No bootstrap membership for " + node);
            }
            return membership;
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
                var supporters = votesInTerm.entrySet().stream().filter(vote -> vote.getValue().equals(node))
                        .map(Map.Entry::getKey).toList();
                Membership own = membershipOf(node);
                boolean majority = own == null ? supporters.size() * 2 > clusterSize : own.isMajority(supporters);
                if (existing == null && !majority) {
                    errors.add(at + "leader in term " + state.term() + " with only "
                            + (own == null ? supporters.size() : supporters.stream().filter(own::contains).count())
                            + " observed votes of " + (own == null ? clusterSize : own.size())
                            + (own != null && own.isJoint() ? ", not a majority of both halves of " + own : ""));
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
            lastAppliedTerm.put(node, applied.term());
            checkExpiries(at, node, applied.index());
            checkEvictions(at, node, applied);
            if (applied.request() != null) {
                // A request is its client, session, and number; copies may carry different floors (ADR-0022)
                // and name different predecessors (ADR-0028).
                RequestId request = applied.request().identity();
                var requests = executed.computeIfAbsent(node, id -> new TreeSet<>());
                // ADR-0030: a registration may open a session again once its first is gone (checkRegistration).
                boolean registration = applied.command().equals(RaftNode.REGISTER);
                if (applied.executed() && !requests.add(request) && !registration) {
                    errors.add(at + "executed request " + request + " again at index " + applied.index());
                }
                if (applied.duplicate() && requests.add(request) && !registration) {
                    errors.add(at + "ignored request " + request + " at index " + applied.index()
                            + " without having executed it");
                }
                // ADR-0028: a request that names the write before it runs only after this incarnation ran that write.
                if (applied.executed()) {
                    applied.request().predecessor().filter(previous -> !requests.contains(previous)).ifPresent(previous ->
                            errors.add(at + "executed request " + request + " at index " + applied.index()
                                    + " before the request it follows, " + previous));
                }
                checkSession(at, node, applied);
            }
            LogEntry entry = applied.entry();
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
            if (entry.membership() != null) {
                checkConfiguration(at(time, node), node, entry);
            }
        }

        /**
         * ADR-0021: one server apart from the node's membership, or into or out of a joint configuration
         * (ADR-0032), after applying the entry that membership comes from and an entry of this term (Ongaro,
         * raft-dev, 10 July 2015).
         */
        private void checkConfiguration(String at, NodeId node, EntryAppended entry) {
            Membership previous = membershipOf(node);
            if (previous == null) {
                errors.add(at + "appended configuration entry " + entry.index() + " without a known membership");
                return;
            }
            if (!previous.mayChangeTo(entry.membership())) {
                errors.add(at + "appended configuration " + entry.membership() + " at index " + entry.index()
                        + ", which may not follow " + previous);
            }
            long applied = nextApply.getOrDefault(node, 1L) - 1;
            if (applied < membershipIndexes.get(node)) {
                errors.add(at + "appended configuration entry " + entry.index() + " having applied through " + applied
                        + ", before its configuration entry " + membershipIndexes.get(node));
            }
            Long appliedTerm = lastAppliedTerm.get(node);
            if (appliedTerm == null || appliedTerm != entry.term()) {
                errors.add(at + "appended configuration entry " + entry.index() + " in term " + entry.term()
                        + " before applying an entry of that term");
            }
        }

        /**
         * ADR-0023: the sessions this node expired just before {@code index} are those the first node
         * to apply it expired there, each evicted or expired by time alike (ADR-0030).
         */
        private void checkExpiries(String at, NodeId node, long index) {
            var expired = expiring.computeIfAbsent(node, id -> new TreeMap<>());
            TreeMap<Long, Boolean> first = expiredAt.putIfAbsent(index, new TreeMap<>(expired));
            if (first != null && !first.equals(expired)) {
                errors.add(at + "expired sessions " + removals(expired) + " before index " + index + " where "
                        + removals(first) + " were expired before");
            }
            expired.clear();
        }

        /** The sessions in order, an evicted one marked as such: {@code [2, 3 (evicted)]}. */
        private static String removals(TreeMap<Long, Boolean> removed) {
            var names = new ArrayList<String>();
            removed.forEach((session, evicted) -> names.add(evicted ? session + " (evicted)" : String.valueOf(session)));
            return names.toString();
        }

        /**
         * ADR-0023: a registration opens its session for its client; a request in a registered session
         * runs or is ignored only while the session is open for the request's client, and is answered as
         * expired only when it is not.
         */
        private void checkSession(String at, NodeId node, EntryApplied applied) {
            var sessions = openSessions.computeIfAbsent(node, id -> new TreeMap<>());
            if (applied.command().equals(RaftNode.REGISTER)) {
                checkRegistration(at, sessions, applied);
                return;
            }
            long session = applied.request().session();
            if (session == 0) {
                if (applied.expired()) {
                    errors.add(at + "answered request " + applied.request() + " at index " + applied.index()
                            + " as expired in its implicit session");
                }
                return;
            }
            Open record = sessions.get(session);
            boolean open = record != null && applied.request().client().equals(record.registration().client());
            if (!applied.expired() && !open) {
                errors.add(at + (applied.executed() ? "executed" : "ignored") + " request " + applied.request()
                        + " at index " + applied.index() + " in session " + session + ", which was not open");
            }
            if (applied.expired() && open) {
                errors.add(at + "answered request " + applied.request() + " at index " + applied.index()
                        + " as expired in open session " + session);
            }
            if (open && !applied.expired()) {
                sessions.put(session, new Open(record.registration(), applied.index()));
            }
        }

        /**
         * ADR-0030: a registration opens a session only while none it opened is open here, and is a duplicate
         * only while one is, which it then uses; every node decides alike at an index.
         */
        private void checkRegistration(String at, TreeMap<Long, Open> sessions, EntryApplied applied) {
            RequestId registration = applied.request().identity();
            Long earlier = null;
            for (var open : sessions.entrySet()) {
                if (open.getValue().registration().equals(registration)) {
                    earlier = open.getKey();
                }
            }
            if (applied.expired()) {
                errors.add(at + "answered registration " + registration + " at index " + applied.index() + " as expired");
            } else if (applied.executed() && earlier != null) {
                errors.add(at + "opened session " + applied.index() + " for registration " + registration
                        + " while session " + earlier + ", which it opened, was open");
            } else if (applied.duplicate() && earlier == null) {
                errors.add(at + "ignored registration " + registration + " at index " + applied.index()
                        + " with no session it opened open");
            }
            if (applied.executed()) {
                sessions.put(applied.index(), new Open(registration, applied.index()));
            } else if (earlier != null) {
                sessions.put(earlier, new Open(registration, applied.index()));
            }
            Boolean first = registrationOpened.putIfAbsent(applied.index(), applied.executed());
            if (first != null && first != applied.executed()) {
                errors.add(at + (applied.executed() ? "opened a session for" : "ignored") + " registration "
                        + registration + " at index " + applied.index() + " where the first node to apply it "
                        + (first ? "opened one" : "ignored it"));
            }
        }

        /** ADR-0030: the sessions a node evicted just before an index are evicted for a registration that opens one. */
        private void checkEvictions(String at, NodeId node, EntryApplied applied) {
            var evicted = evicting.remove(node);
            if (evicted != null && !evicted.isEmpty()
                    && (!applied.command().equals(RaftNode.REGISTER) || !applied.executed())) {
                errors.add(at + "evicted sessions " + evicted + " before index " + applied.index()
                        + ", which opens no session");
            }
        }

        /** ADR-0023: only an open session expires, just before the node's next index. */
        void onSessionExpired(SimTime time, NodeId node, SessionExpired expired) {
            String at = at(time, node);
            long next = nextApply.getOrDefault(node, 1L);
            if (expired.index() != next) {
                errors.add(at + "expired session " + expired.session() + " before index " + expired.index()
                        + " but its next index was " + next);
            }
            var sessions = openSessions.computeIfAbsent(node, id -> new TreeMap<>());
            if (expired.evicted() && sessions.containsKey(expired.session())) {
                // ADR-0030: only the least recently used open session is evicted.
                long leastRecent = sessions.entrySet().stream()
                        .min((a, b) -> Long.compare(a.getValue().lastIndex(), b.getValue().lastIndex()))
                        .orElseThrow().getKey();
                if (leastRecent != expired.session()) {
                    errors.add(at + "evicted session " + expired.session() + " before index " + expired.index()
                            + " while session " + leastRecent + " was less recently used");
                }
                evicting.computeIfAbsent(node, id -> new TreeSet<>()).add(expired.session());
            }
            if (sessions.remove(expired.session()) == null) {
                errors.add(at + "expired session " + expired.session() + ", which was not open");
            }
            expiring.computeIfAbsent(node, id -> new TreeMap<>()).put(expired.session(), expired.evicted());
        }

        void onAdopted(NodeId node, MembershipAdopted adopted) {
            memberships.put(node, adopted.membership());
            membershipIndexes.put(node, adopted.index());
        }

        void onTransferStarted(SimTime time, NodeId node, TransferStarted transfer) {
            if (lastRole.get(node) != Role.LEADER || lastTerm.get(node) != transfer.term()) {
                errors.add(at(time, node) + "started a transfer to " + transfer.target() + " in term "
                        + transfer.term() + " without leading it");
            }
            // ADR-0033: a transfer goes to another member, whoever chose it (ADR-0019, ADR-0021).
            Membership own = membershipOf(node);
            if (transfer.target().equals(node)) {
                errors.add(at(time, node) + "started a transfer to itself");
            } else if (own != null && !own.contains(transfer.target())) {
                errors.add(at(time, node) + "started a transfer to " + transfer.target() + ", outside its membership " + own);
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
            if (read.mode().linearizable() && outcome.stale()) {
                errors.add(at + "linearizable read of " + read.key() + " at index " + read.index()
                        + " missed a write acknowledged at index " + outcome.acknowledgedIndex() + " before it began");
            }
            if (outcome.before().tracked() && outcome.missedOwnWrite()) {
                errors.add(at + "read of " + read.key() + " at index " + read.index() + " missed its own write at index "
                        + outcome.before().ownWrite() + ", acknowledged before it sent the query");
            }
            if (outcome.before().tracked() && outcome.wentBackward()) {
                errors.add(at + "read of " + read.key() + " at index " + read.index() + " went back from index "
                        + outcome.before().answered() + ", read before it sent the query");
            }
        }

        /**
         * ADR-0038: the server restarts from what its disk kept, so its term and vote are checked from there: votes it
         * cast in later terms, or a vote its disk lost in that term, no longer count as its.
         */
        void onDiskRestored(NodeId node, DiskRestored restored) {
            Long before = lastTerm.put(node, restored.term());
            if (lastRole.put(node, Role.FOLLOWER) == Role.LEADER) {
                // Its leadership of the term it held before the crash ended there, whatever its disk kept.
                leadershipsEnded.computeIfAbsent(node, id -> new TreeSet<>()).add(before);
            }
            for (var cast : votes.tailMap(restored.term(), false).values()) {
                cast.remove(node);
            }
            var votesInTerm = votes.computeIfAbsent(restored.term(), term -> new TreeMap<>());
            if (restored.vote() == null) {
                votesInTerm.remove(node);
            } else {
                votesInTerm.put(node, restored.vote());
            }
        }

        void onRecovered(NodeId node) {
            nextApply.remove(node);
            executed.remove(node);
            lastAppliedTerm.remove(node);
            openSessions.remove(node);
            expiring.remove(node);
            evicting.remove(node);
        }

        /** Taken only at the node's last applied index, with the term applied there. */
        void onSnapshotTaken(SimTime time, NodeId node, SnapshotTaken taken) {
            long lastApplied = nextApply.getOrDefault(node, 1L) - 1;
            if (taken.index() != lastApplied) {
                errors.add(at(time, node) + "took a snapshot at index " + taken.index() + " after applying through "
                        + lastApplied);
            }
            checkSnapshotTerm(time, node, "took", taken.index(), taken.term());
        }

        /** Installed or restored: the node continues after the snapshot, having executed what it covers. */
        void onSnapshotLoaded(SimTime time, NodeId node, String verb, long index, long term) {
            checkSnapshotTerm(time, node, verb, index, term);
            nextApply.put(node, index + 1);
            lastAppliedTerm.put(node, term);
            var requests = new TreeSet<RequestId>();
            applied.headMap(index, true).values().stream().map(LogEntry::request).filter(Objects::nonNull)
                    .map(RequestId::identity).forEach(requests::add);
            executed.put(node, requests);
            openSessions.put(node, sessionsThrough(index));
            expiring.remove(node);
            evicting.remove(node);
        }

        /**
         * The registered sessions open after applying every index up to {@code index}, with their latest entries,
         * replayed from the entries the first node applied there: the sessions expired before each index go,
         * a registration opens one or uses the one it opened (ADR-0030), and a request in an open session uses it.
         */
        private TreeMap<Long, Open> sessionsThrough(long index) {
            var open = new TreeMap<Long, Open>();
            applied.headMap(index, true).forEach((at, entry) -> {
                open.keySet().removeAll(expiredAt.getOrDefault(at, new TreeMap<>()).keySet());
                RequestId request = entry.request();
                if (entry.command().equals(RaftNode.REGISTER)) {
                    if (registrationOpened.getOrDefault(at, true)) {
                        open.put(at, new Open(request.identity(), at));
                    } else {
                        open.replaceAll((session, kept) -> kept.registration().equals(request.identity())
                                ? new Open(kept.registration(), at) : kept);
                    }
                } else if (request != null && request.session() != 0) {
                    Open kept = open.get(request.session());
                    if (kept != null && kept.registration().client().equals(request.client())) {
                        open.put(request.session(), new Open(kept.registration(), at));
                    }
                }
            });
            return open;
        }

        private void checkSnapshotTerm(SimTime time, NodeId node, String verb, long index, long term) {
            LogEntry entry = applied.get(index);
            if (entry == null || entry.term() != term) {
                errors.add(at(time, node) + verb + " a snapshot at index " + index + " of term " + term + " where "
                        + (entry == null ? "nothing" : "an entry of term " + entry.term()) + " was applied");
            }
        }

        private static String at(SimTime time, NodeId node) {
            return "t=" + time.ticks() + " " + node + ": ";
        }
    }

    /** ADR-0030: an open registered session, by the registration that opened it, and its latest entry's index. */
    private record Open(RequestId registration, long lastIndex) {}
}
