package chronos.experiment;

import chronos.consensus.ClientRequest;
import chronos.consensus.CommandCompleted;
import chronos.consensus.CommandRejected;
import chronos.consensus.EntryAppended;
import chronos.consensus.EntryApplied;
import chronos.consensus.LogEntry;
import chronos.consensus.MembershipChangeAborted;
import chronos.consensus.MembershipChangeCommitted;
import chronos.consensus.MembershipChangeStarted;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftInvariants;
import chronos.consensus.RaftMessage;
import chronos.consensus.RaftNode;
import chronos.consensus.RaftState;
import chronos.consensus.Reads;
import chronos.consensus.Role;
import chronos.consensus.SnapshotInstalled;
import chronos.consensus.SnapshotTaken;
import chronos.consensus.Transfers;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.TraceEvent;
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
 * transfer, snapshot, and membership metrics (ADR-0016, ADR-0018, ADR-0019, ADR-0020, ADR-0021)
 * are 0 in a run without them; {@link Metric#ENTRIES_SENT} and {@link Metric#MAX_LOG} are measured
 * in every run. No-op and configuration entries are not client commands, so the accepted and
 * applied counts leave them out.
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
        for (TraceEvent event : cluster.network().trace()) {
            switch (event) {
                case TraceEvent.Sent(_, Message message) -> {
                    sent++;
                    switch (message.body()) {
                        case ClientRequest _ -> requests++;
                        case RaftMessage.InstallSnapshot _ -> snapshotsSent++;
                        case RaftMessage.AppendEntries append -> entriesSent += append.entries().size();
                        default -> { }
                    }
                }
                case TraceEvent.Delivered _ -> delivered++;
                case TraceEvent.Dropped _ -> dropped++;
                case TraceEvent.Input _ -> commands++;
                case TraceEvent.Observed(SimTime time, _, RaftState state) -> {
                    finalTerm = Math.max(finalTerm, state.term());
                    if (state.role() == Role.LEADER && firstLeader == null) {
                        firstLeader = time;
                    }
                }
                case TraceEvent.Observed(_, _, CommandRejected _) -> rejected++;
                case TraceEvent.Observed(_, _, CommandCompleted _) -> completed++;
                case TraceEvent.Observed(_, _, SnapshotTaken _) -> snapshotsTaken++;
                case TraceEvent.Observed(_, _, SnapshotInstalled _) -> snapshotsInstalled++;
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
                    if (entry.request() != null) {
                        clientEntries.putIfAbsent(entry.index(), entry);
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
        return new RunMetrics(values);
    }

    /** A client command or scenario input: neither a no-op nor a configuration entry. */
    private static boolean isCommand(String command, boolean configuration) {
        return !command.equals(RaftNode.NOOP) && !configuration;
    }

    private static String key(long index, LogEntry entry) {
        return index + ":" + entry.term() + ":" + entry.command();
    }
}
