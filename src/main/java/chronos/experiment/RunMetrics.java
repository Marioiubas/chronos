package chronos.experiment;

import chronos.consensus.ClientReply;
import chronos.consensus.ClientRequest;
import chronos.consensus.CommandCompleted;
import chronos.consensus.CommandRejected;
import chronos.consensus.DiskRestored;
import chronos.consensus.EntryAppended;
import chronos.consensus.EntryApplied;
import chronos.consensus.Halted;
import chronos.consensus.LogEntry;
import chronos.consensus.MembershipChangeAborted;
import chronos.consensus.MembershipChangeCommitted;
import chronos.consensus.MembershipChangeStarted;
import chronos.consensus.QueryAnswered;
import chronos.consensus.QueryHeld;
import chronos.consensus.QueryReply;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftInvariants;
import chronos.consensus.RaftMessage;
import chronos.consensus.RaftNode;
import chronos.consensus.RaftState;
import chronos.consensus.ReadMode;
import chronos.consensus.Reads;
import chronos.consensus.RequestHeld;
import chronos.consensus.Role;
import chronos.consensus.SessionExpired;
import chronos.consensus.SessionLost;
import chronos.consensus.SnapshotInstalled;
import chronos.consensus.SnapshotRestored;
import chronos.consensus.SnapshotTaken;
import chronos.consensus.Transfers;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Link;
import chronos.network.Message;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import java.util.Collection;
import java.util.Collections;
import java.util.EnumMap;
import java.util.List;
import java.util.Map;
import java.util.OptionalLong;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * Every {@link Metric} of one finished run, computed from the typed trace and the final
 * cluster, never from text. A value is missing only where a metric says so. Client, read,
 * transfer, snapshot, membership, session, and FIFO metrics, and probe rounds (ADR-0016, ADR-0018, ADR-0019,
 * ADR-0020, ADR-0021, ADR-0022, ADR-0023, ADR-0027, ADR-0028), and lease overlaps (ADR-0029) are 0 in a run without them, except {@link Metric#CLIENT_FINISH}, which is then missing; {@link Metric#ENTRIES_SENT} and {@link Metric#MAX_LOG} are measured
 * in every run. {@link Metric#CLOCK_SPREAD} is 1000 when every server clock is exact, and
 * {@link Metric#FIRST_LEADER_RANK} is missing without a leader (ADR-0029). No-op, configuration, registration, and keep-alive entries are not client commands,
 * so the accepted and applied counts, and the client metrics, leave them out.
 */
public record RunMetrics(Map<Metric, OptionalLong> values) {
    public RunMetrics {
        if (values.size() != Metric.values().length) {
            throw new IllegalArgumentException("Every metric needs a value (or an explicit empty one)");
        }
        values = Collections.unmodifiableMap(new EnumMap<>(values));
    }

    public OptionalLong get(Metric metric) {
        return values.get(metric);
    }

    /** Measures a finished run. */
    public static RunMetrics of(ScenarioRun run) {
        RaftCluster cluster = run.cluster();
        long sent = 0;
        long delivered = 0;
        long dropped = 0;
        long commands = 0;
        long rejected = 0;
        long finalTerm = 0;
        SimTime firstLeader = null;
        NodeId firstLeaderNode = null;
        // Entries as (index, term, command) so equal commands at different positions stay distinct.
        var accepted = new TreeSet<String>();
        var applied = new TreeSet<String>();
        long requests = 0;
        long completed = 0;
        long snapshotsTaken = 0;
        long snapshotsSent = 0;
        long snapshotsInstalled = 0;
        long entriesSent = 0;
        long changes = 0;
        long changesCommitted = 0;
        long changesAborted = 0;
        long changeTicks = 0;
        // When the change of each term started; a term has one leader, which makes one change at a time.
        var changeStarts = new TreeMap<Long, SimTime>();
        // Each log index applied for a client request, once: whether it executed, and which command it was.
        var clientEntries = new TreeMap<Long, EntryApplied>();
        // Messages each node sent and received (ADR-0022).
        var traffic = new TreeMap<NodeId, Long>();
        long answered = 0;
        long lastCompletion = 0;
        // ADR-0023: registration indexes applied anywhere, sessions expired anywhere, and expiry answers.
        var registrations = new TreeSet<Long>();
        var expiredSessions = new TreeSet<Long>();
        long expiredReplies = 0;
        // Probe rounds as leader, term, and round (ADR-0027).
        var rounds = new TreeSet<String>();
        // ADR-0028: write copies leaders held back.
        long held = 0;
        // ADR-0036: queries servers did not answer at once for what their clients had seen.
        long heldReads = 0;
        // ADR-0030: registrations applied as copies, sessions evicted, sessions lost, and keep-alives sent again.
        var copies = new TreeSet<Long>();
        var evicted = new TreeSet<Long>();
        long lost = 0;
        var keepAlives = new TreeSet<String>();
        long keepAliveRetries = 0;
        // ADR-0034: the records the messages sent carried, and those of snapshots.
        long records = 0;
        long snapshotRecords = 0;
        for (TraceEvent event : cluster.network().trace()) {
            switch (event) {
                case TraceEvent.Sent(_, Message message) -> {
                    sent++;
                    records += message.body().payload();
                    if (message.body() instanceof RaftMessage.InstallSnapshot install) {
                        snapshotRecords += install.payload();
                    }
                    traffic.merge(message.source(), 1L, Long::sum);
                    switch (message.body()) {
                        case ClientRequest request when isClientCommand(request.command()) -> requests++;
                        case ClientRequest request when request.command().equals(RaftNode.KEEPALIVE) -> {
                            if (!keepAlives.add(message.source() + "#" + request.sequence())) {
                                keepAliveRetries++;
                            }
                        }
                        case ClientReply reply when reply.expired() -> expiredReplies++;
                        case RaftMessage.InstallSnapshot _ -> snapshotsSent++;
                        case RaftMessage.AppendEntries append -> {
                            entriesSent += append.entries().size();
                            if (append.probe() > 0) {
                                rounds.add(message.source() + " " + append.term() + " " + append.probe());
                            }
                        }
                        default -> { }
                    }
                }
                case TraceEvent.Delivered(_, Message message) -> {
                    delivered++;
                    traffic.merge(message.destination(), 1L, Long::sum);
                }
                case TraceEvent.Dropped _ -> dropped++;
                case TraceEvent.Input _ -> commands++;
                case TraceEvent.Observed(SimTime time, NodeId node, RaftState state) -> {
                    finalTerm = Math.max(finalTerm, state.term());
                    if (state.role() == Role.LEADER && firstLeader == null) {
                        firstLeader = time;
                        firstLeaderNode = node;
                    }
                }
                case TraceEvent.Observed(_, _, CommandRejected _) -> rejected++;
                case TraceEvent.Observed(SimTime time, _, CommandCompleted _) -> {
                    completed++;
                    lastCompletion = Math.max(lastCompletion, time.ticks());
                }
                case TraceEvent.Observed(SimTime time, _, QueryAnswered _) -> {
                    answered++;
                    lastCompletion = Math.max(lastCompletion, time.ticks());
                }
                case TraceEvent.Observed(_, _, SnapshotTaken _) -> snapshotsTaken++;
                case TraceEvent.Observed(_, _, SessionExpired expired) -> {
                    expiredSessions.add(expired.session());
                    if (expired.evicted()) {
                        evicted.add(expired.session());
                    }
                }
                case TraceEvent.Observed(_, _, SessionLost _) -> lost++;
                case TraceEvent.Observed(_, _, SnapshotInstalled _) -> snapshotsInstalled++;
                case TraceEvent.Observed(_, _, RequestHeld _) -> held++;
                case TraceEvent.Observed(_, _, QueryHeld _) -> heldReads++;
                case TraceEvent.Observed(SimTime time, _, MembershipChangeStarted started) -> {
                    changes++;
                    changeStarts.put(started.term(), time);
                }
                case TraceEvent.Observed(SimTime time, _, MembershipChangeCommitted committed) -> {
                    changesCommitted++;
                    changeTicks += time.ticks() - changeStarts.remove(committed.term()).ticks();
                }
                case TraceEvent.Observed(_, _, MembershipChangeAborted aborted) -> {
                    changesAborted++;
                    changeStarts.remove(aborted.term());
                }
                case TraceEvent.Observed(_, _, EntryAppended entry) -> {
                    if (isCommand(entry.command(), entry.membership() != null)) {
                        accepted.add(key(entry.index(), new LogEntry(entry.term(), entry.command())));
                    }
                }
                case TraceEvent.Observed(_, _, EntryApplied entry) -> {
                    if (isCommand(entry.command(), entry.membership() != null)) {
                        applied.add(key(entry.index(), new LogEntry(entry.term(), entry.command())));
                    }
                    if (entry.request() != null && isClientCommand(entry.command())) {
                        clientEntries.putIfAbsent(entry.index(), entry);
                    }
                    if (entry.command().equals(RaftNode.REGISTER)) {
                        (entry.duplicate() ? copies : registrations).add(entry.index());
                    }
                }
                default -> { }
            }
        }
        long neverApplied = accepted.stream().filter(entry -> !applied.contains(entry)).count();
        // Executions per client command, identified by client and command text (a client's commands are distinct).
        var executions = new TreeMap<String, Long>();
        for (EntryApplied entry : clientEntries.values()) {
            if (entry.executed()) {
                executions.merge(entry.request().client() + " " + entry.command(), 1L, Long::sum);
            }
        }
        long clientCommands = cluster.clients().values().stream().mapToLong(client -> client.commands().size()).sum();
        var values = new EnumMap<Metric, OptionalLong>(Metric.class);
        values.put(Metric.EVENTS, OptionalLong.of(run.events()));
        values.put(Metric.SENT, OptionalLong.of(sent));
        values.put(Metric.DELIVERED, OptionalLong.of(delivered));
        values.put(Metric.DROPPED, OptionalLong.of(dropped));
        values.put(Metric.FIRST_LEADER_TICK,
                firstLeader == null ? OptionalLong.empty() : OptionalLong.of(firstLeader.ticks()));
        values.put(Metric.LEADER_TERMS, OptionalLong.of(RaftInvariants.leaders(cluster.network().trace()).size()));
        values.put(Metric.FINAL_TERM, OptionalLong.of(finalTerm));
        values.put(Metric.COMMANDS, OptionalLong.of(commands));
        values.put(Metric.REJECTED, OptionalLong.of(rejected));
        values.put(Metric.ACCEPTED, OptionalLong.of(accepted.size()));
        values.put(Metric.APPLIED, OptionalLong.of(applied.size()));
        values.put(Metric.ACCEPTED_NOT_APPLIED, OptionalLong.of(neverApplied));
        values.put(Metric.CONVERGED, OptionalLong.of(cluster.converged() ? 1 : 0));
        values.put(Metric.VIOLATIONS, OptionalLong.of(cluster.violations().size()));
        values.put(Metric.CLIENT_COMMANDS, OptionalLong.of(clientCommands));
        values.put(Metric.CLIENT_REQUESTS, OptionalLong.of(requests));
        values.put(Metric.CLIENT_COMPLETED, OptionalLong.of(completed));
        values.put(Metric.CLIENT_EXECUTED, OptionalLong.of(executions.size()));
        values.put(Metric.CLIENT_DUPLICATES, OptionalLong.of(executions.values().stream().mapToLong(n -> n - 1).sum()));
        List<Reads.Outcome> reads = Reads.of(cluster.network().trace());
        values.put(Metric.CLIENT_READS, OptionalLong.of(reads.size()));
        values.put(Metric.STALE_READS, OptionalLong.of(reads.stream().filter(Reads.Outcome::stale).count()));
        values.put(Metric.READ_TICKS, OptionalLong.of(reads.stream().mapToLong(Reads.Outcome::ticks).sum()));
        values.put(Metric.LEASE_READS, OptionalLong.of(reads.stream().filter(read -> read.read().lease()).count()));
        values.put(Metric.LEASE_FALLBACKS, OptionalLong.of(reads.stream()
                .filter(read -> read.read().mode() == ReadMode.LEASE && !read.read().lease()).count()));
        values.put(Metric.PROBE_ROUNDS, OptionalLong.of(rounds.size()));
        List<Transfers.Outcome> transfers = Transfers.of(cluster.network().trace());
        List<Transfers.Outcome> handedOver = transfers.stream()
                .filter(transfer -> transfer.result() == Transfers.Result.COMPLETED).toList();
        values.put(Metric.TRANSFERS, OptionalLong.of(transfers.size()));
        values.put(Metric.TRANSFERS_COMPLETED, OptionalLong.of(handedOver.size()));
        values.put(Metric.TRANSFERS_ABORTED, OptionalLong.of(transfers.stream()
                .filter(transfer -> transfer.result() == Transfers.Result.ABORTED).count()));
        values.put(Metric.TRANSFER_TICKS, OptionalLong.of(handedOver.stream().mapToLong(Transfers.Outcome::ticks).sum()));
        values.put(Metric.SNAPSHOTS_TAKEN, OptionalLong.of(snapshotsTaken));
        values.put(Metric.SNAPSHOTS_SENT, OptionalLong.of(snapshotsSent));
        values.put(Metric.SNAPSHOTS_INSTALLED, OptionalLong.of(snapshotsInstalled));
        values.put(Metric.ENTRIES_SENT, OptionalLong.of(entriesSent));
        values.put(Metric.MAX_LOG, OptionalLong.of(cluster.logs().values().stream().mapToLong(List::size).max().orElse(0)));
        values.put(Metric.MEMBERSHIP_CHANGES, OptionalLong.of(changes));
        values.put(Metric.MEMBERSHIP_COMMITTED, OptionalLong.of(changesCommitted));
        values.put(Metric.MEMBERSHIP_ABORTED, OptionalLong.of(changesAborted));
        values.put(Metric.MEMBERSHIP_TICKS, OptionalLong.of(changeTicks));
        long operations = cluster.clients().values().stream().mapToLong(client -> client.operations().size()).sum();
        values.put(Metric.CLIENT_FINISH, operations > 0 && completed + answered == operations
                ? OptionalLong.of(lastCompletion) : OptionalLong.empty());
        values.put(Metric.REORDERED_WRITES, OptionalLong.of(reordered(cluster, clientEntries)));
        values.put(Metric.SESSION_SIZE, OptionalLong.of(cluster.members().stream()
                .mapToLong(id -> cluster.node(id).largestSession()).max().orElse(0)));
        values.put(Metric.BUSIEST_MESSAGES, OptionalLong.of(cluster.members().stream()
                .mapToLong(id -> traffic.getOrDefault(id, 0L)).max().orElse(0)));
        values.put(Metric.REGISTRATIONS, OptionalLong.of(registrations.size()));
        values.put(Metric.SESSIONS_EXPIRED, OptionalLong.of(expiredSessions.size()));
        values.put(Metric.EXPIRED_REPLIES, OptionalLong.of(expiredReplies));
        values.put(Metric.SESSIONS_LIVE, OptionalLong.of(cluster.members().stream()
                .mapToLong(id -> cluster.node(id).liveSessions()).max().orElse(0)));
        values.put(Metric.HELD_WRITES, OptionalLong.of(held));
        values.put(Metric.DUPLICATE_REGISTRATIONS, OptionalLong.of(copies.size()));
        values.put(Metric.SESSIONS_EVICTED, OptionalLong.of(evicted.size()));
        // members() is every server, spares and servers a membership change removed included.
        values.put(Metric.SESSIONS_PEAK, OptionalLong.of(cluster.members().stream()
                .mapToLong(id -> cluster.node(id).peakSessions()).max().orElse(0)));
        values.put(Metric.SESSIONS_LOST, OptionalLong.of(lost));
        values.put(Metric.KEEPALIVE_RETRIES, OptionalLong.of(keepAliveRetries));
        values.put(Metric.RECORDS_SENT, OptionalLong.of(records));
        values.put(Metric.SNAPSHOT_RECORDS, OptionalLong.of(snapshotRecords));
        values.put(Metric.CATCH_UP_TICKS, catchUpTicks(cluster.network().trace(), cluster.members()));
        values.put(Metric.FAR_MESSAGES, OptionalLong.of(farMessages(cluster.network().trace(),
                cluster.network().topology())));
        values.put(Metric.FIRST_LEADER,
                firstLeaderNode == null ? OptionalLong.empty() : OptionalLong.of(firstLeaderNode.number()));
        values.put(Metric.MISSED_OWN_WRITES, OptionalLong.of(reads.stream().filter(Reads.Outcome::missedOwnWrite).count()));
        values.put(Metric.BACKWARD_READS, OptionalLong.of(reads.stream().filter(Reads.Outcome::wentBackward).count()));
        values.put(Metric.HELD_READS, OptionalLong.of(heldReads));
        disk(cluster.network().trace(), values);
        clocks(cluster, values);
        return new RunMetrics(values);
    }

    /**
     * ADR-0038, from the trace: syncs (firings of the {@code sync} timer), writes lost in crashes, votes granted to a second
     * candidate in a term (sent {@code VoteReply} grants), terms whose leadership started twice, indexes applied with two
     * different entries, and halts. Each is 0 in a run without a disk.
     */
    static void disk(List<TraceEvent> trace, Map<Metric, OptionalLong> values) {
        long syncs = 0;
        long writesLost = 0;
        long halts = 0;
        var granted = new TreeMap<NodeId, TreeMap<Long, TreeSet<NodeId>>>();
        var leaderships = new TreeMap<Long, Long>();
        var leading = new TreeMap<NodeId, Long>();
        var applied = new TreeMap<Long, LogEntry>();
        var replaced = new TreeSet<Long>();
        for (TraceEvent event : trace) {
            switch (event) {
                case TraceEvent.TimerFired(_, _, String timer) when timer.equals(RaftNode.SYNC_TIMER) -> syncs++;
                case TraceEvent.Observed(_, _, DiskRestored restored) -> writesLost += restored.lost();
                case TraceEvent.Observed(_, _, Halted _) -> halts++;
                case TraceEvent.Observed(_, NodeId node, RaftState state) -> {
                    // A leadership starts when a server is observed leading a term it was not leading at its last note.
                    Long led = state.role() == Role.LEADER ? leading.put(node, state.term()) : leading.remove(node);
                    if (state.role() == Role.LEADER && (led == null || led != state.term())) {
                        leaderships.merge(state.term(), 1L, Long::sum);
                    }
                }
                case TraceEvent.Crashed(_, NodeId node) -> leading.remove(node);
                case TraceEvent.Observed(_, _, EntryApplied entry) -> {
                    LogEntry first = applied.putIfAbsent(entry.index(), entry.entry());
                    if (first != null && !first.equals(entry.entry())) {
                        replaced.add(entry.index());
                    }
                }
                case TraceEvent.Sent(_, Message message) when message.body() instanceof RaftMessage.VoteReply reply
                        && reply.granted() -> granted.computeIfAbsent(message.source(), voter -> new TreeMap<>())
                        .computeIfAbsent(reply.term(), term -> new TreeSet<>()).add(message.destination());
                default -> { }
            }
        }
        long doubleVotes = 0;
        for (var terms : granted.values()) {
            for (var candidates : terms.values()) {
                doubleVotes += candidates.size() - 1;
            }
        }
        values.put(Metric.SYNCS, OptionalLong.of(syncs));
        values.put(Metric.WRITES_LOST, OptionalLong.of(writesLost));
        values.put(Metric.DOUBLE_VOTES, OptionalLong.of(doubleVotes));
        values.put(Metric.SPLIT_TERMS, OptionalLong.of(leaderships.values().stream().filter(count -> count > 1).count()));
        values.put(Metric.LOST_COMMITS, OptionalLong.of(replaced.size()));
        values.put(Metric.HALTS, OptionalLong.of(halts));
    }

    /**
     * ADR-0029, over the servers (the topology's nodes that are not clients): lease answers sent while a server
     * had been observed leading a later term than the answering leader's; the spread of the server clock rates in
     * force at the end of each tick; and the first leader's rank by clock rate.
     *
     * <p>The answering leader's last observed term is the term it leads: a {@code RaftNode} observes its state at
     * the end of each handler, so a newer leader's state observed earlier in the trace means the promise was broken
     * before the answer. Clock changes at one tick count together: only the rates in force once every change of
     * the tick has happened enter the spread.
     */
    private static void clocks(RaftCluster cluster, EnumMap<Metric, OptionalLong> values) {
        var servers = new TreeSet<NodeId>(cluster.network().topology().nodes());
        servers.removeAll(cluster.clients().keySet());
        var rates = new TreeMap<NodeId, Integer>();
        servers.forEach(server -> rates.put(server, 1000));
        var terms = new TreeMap<NodeId, Long>();
        long newestLeaderTerm = 0;
        long overlaps = 0;
        long spread = 1000;
        Long changedAt = null;
        OptionalLong rank = OptionalLong.empty();
        for (TraceEvent event : cluster.network().trace()) {
            if (changedAt != null && event.time().ticks() != changedAt) {
                spread = Math.max(spread, spread(rates));
                changedAt = null;
            }
            switch (event) {
                case TraceEvent.ClockChanged(SimTime time, NodeId node, int rate) when servers.contains(node) -> {
                    rates.put(node, rate);
                    changedAt = time.ticks();
                }
                case TraceEvent.Observed(_, NodeId node, RaftState state) -> {
                    terms.put(node, state.term());
                    if (state.role() == Role.LEADER) {
                        newestLeaderTerm = Math.max(newestLeaderTerm, state.term());
                        if (rank.isEmpty()) {
                            int own = rates.get(node);
                            rank = OptionalLong.of(1 + rates.values().stream().filter(other -> other > own).count());
                        }
                    }
                }
                case TraceEvent.Sent(_, Message message)
                        when message.body() instanceof QueryReply reply && reply.lease() -> {
                    if (newestLeaderTerm > terms.getOrDefault(message.source(), 0L)) {
                        overlaps++;
                    }
                }
                default -> { }
            }
        }
        if (changedAt != null) {
            spread = Math.max(spread, spread(rates));
        }
        values.put(Metric.LEASE_OVERLAPS, OptionalLong.of(overlaps));
        values.put(Metric.CLOCK_SPREAD, OptionalLong.of(spread));
        values.put(Metric.FIRST_LEADER_RANK, rank);
    }

    /**
     * ADR-0034: for each recovery of a server, the ticks until it applied the highest index any server had applied
     * when it recovered (its own snapshot restored counts), summed; missing when one never got there before its next
     * crash or the end. Applied indexes follow {@link EntryApplied}, {@link SnapshotInstalled}, and
     * {@link SnapshotRestored}, as the timeline's do. Only the recoveries of {@code members} count.
     */
    static OptionalLong catchUpTicks(List<TraceEvent> trace, Collection<NodeId> members) {
        var applied = new TreeMap<NodeId, Long>();
        // A recovered server still catching up: when it recovered, and the index it must reach.
        var recovering = new TreeMap<NodeId, long[]>();
        long total = 0;
        boolean missing = false;
        for (TraceEvent event : trace) {
            switch (event) {
                case TraceEvent.Recovered(SimTime time, NodeId node) when members.contains(node) ->
                        recovering.put(node, new long[] {time.ticks(),
                                applied.values().stream().mapToLong(Long::longValue).max().orElse(0)});
                case TraceEvent.Crashed(_, NodeId node) -> missing |= recovering.remove(node) != null;
                case TraceEvent.Observed(SimTime time, NodeId node, EntryApplied entry) ->
                        total += reached(recovering, applied, node, entry.index(), time);
                case TraceEvent.Observed(SimTime time, NodeId node, SnapshotInstalled installed) ->
                        total += reached(recovering, applied, node, installed.index(), time);
                case TraceEvent.Observed(SimTime time, NodeId node, SnapshotRestored restored) ->
                        total += reached(recovering, applied, node, restored.index(), time);
                default -> { }
            }
        }
        return missing || !recovering.isEmpty() ? OptionalLong.empty() : OptionalLong.of(total);
    }

    /** Records that {@code node} applied {@code index} at {@code time}: the ticks its catch-up took, if this ends it. */
    private static long reached(TreeMap<NodeId, long[]> recovering, TreeMap<NodeId, Long> applied, NodeId node,
            long index, SimTime time) {
        applied.put(node, index);
        long[] recovery = recovering.get(node);
        if (recovery == null || index < recovery[1]) {
            return 0;
        }
        recovering.remove(node);
        return time.ticks() - recovery[0];
    }

    /**
     * ADR-0035: the messages handed to a link slower than the topology's fastest link; a message with no link counts
     * in neither. On a mesh with regions these are the messages between two regions; when every link has the same
     * latency there are none.
     */
    static long farMessages(List<TraceEvent> trace, Topology topology) {
        long fastest = topology.links().stream().mapToLong(Link::latencyTicks).min().orElse(0);
        long far = 0;
        for (TraceEvent event : trace) {
            if (event instanceof TraceEvent.Sent(_, Message message)
                    && topology.latency(message.source(), message.destination()).orElse(fastest) > fastest) {
                far++;
            }
        }
        return far;
    }

    /** The fastest rate over the slowest, per thousand, rounded up. */
    private static long spread(TreeMap<NodeId, Integer> rates) {
        long fastest = rates.values().stream().mapToLong(Integer::longValue).max().orElse(1000);
        long slowest = rates.values().stream().mapToLong(Integer::longValue).min().orElse(1000);
        return Math.ceilDiv(1000 * fastest, slowest);
    }

    /**
     * ADR-0022: for each client, its writes in the order it issued them, each at the index of its first
     * execution; a write counts when a write issued after it was first executed at a lower index.
     */
    private static long reordered(RaftCluster cluster, TreeMap<Long, EntryApplied> clientEntries) {
        var firstExecution = new TreeMap<String, Long>();
        for (EntryApplied entry : clientEntries.values()) {
            if (entry.executed()) {
                firstExecution.putIfAbsent(entry.request().client() + " " + entry.command(), entry.index());
            }
        }
        long reordered = 0;
        for (var client : cluster.clients().entrySet()) {
            long earliestLater = Long.MAX_VALUE;
            List<String> writes = client.getValue().commands();
            for (int i = writes.size() - 1; i >= 0; i--) {
                Long index = firstExecution.get(client.getKey() + " " + writes.get(i));
                if (index == null) {
                    continue;
                }
                if (index > earliestLater) {
                    reordered++;
                }
                earliestLater = Math.min(earliestLater, index);
            }
        }
        return reordered;
    }

    /** A client command or scenario input: not a no-op, a configuration entry, a registration, or a keep-alive. */
    private static boolean isCommand(String command, boolean configuration) {
        return !command.equals(RaftNode.NOOP) && !configuration && isClientCommand(command);
    }

    /** Neither a registration nor a keep-alive (ADR-0023): what a client asks to run. */
    private static boolean isClientCommand(String command) {
        return !command.equals(RaftNode.REGISTER) && !command.equals(RaftNode.KEEPALIVE);
    }

    private static String key(long index, LogEntry entry) {
        return index + ":" + entry.term() + ":" + entry.command();
    }
}
