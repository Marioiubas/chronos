package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Optional;
import java.util.TreeMap;

/**
 * Judges every answered read of a trace (ADR-0018), for the monitor and the metrics alike.
 * Feed it the trace's events in order. A read is <em>stale</em> when it was served at an index
 * below the first execution of a write whose client observed its completion at a tick before
 * the read was first sent. Its value is checked against the executed commands up to its index.
 *
 * <p>Since ADR-0036 it also records, for each query a client sends, what that client had seen by then, in trace
 * order: the highest first execution among its own writes whose success it had observed, and the highest index of
 * the answers to its reads it had observed. A read is judged against what its client had seen when it sent the
 * query whose answer completed it: it <em>missed its own write</em> when it was served below the first, and
 * <em>went backward</em> when it was served below the second.
 */
public final class Reads {
    /**
     * ADR-0036: what a client had seen when it sent a query: the highest first execution among its own writes whose
     * success it had observed ({@code ownWrite}), the highest index of its answered reads it had observed
     * ({@code answered}), and whether the query carried the index its client had seen ({@code tracked}). All 0 and
     * false for a read whose query the trace does not show.
     */
    public record Before(long ownWrite, long answered, boolean tracked) {
        /** Nothing seen, untracked: a read whose query the trace does not show. */
        public static final Before NONE = new Before(0, 0, false);

        public Before {
            if (ownWrite < 0 || answered < 0) {
                throw new IllegalArgumentException("Indexes are non-negative");
            }
        }
    }

    /**
     * One answered read: when and by which client it was answered, what it saw, the value the
     * executed log gives the key at its index, the highest write index acknowledged
     * before it began (0 if none), and since ADR-0036 what its client had seen when it sent the query that was
     * answered.
     */
    public record Outcome(SimTime answeredAt, NodeId client, QueryAnswered read, String expected,
            long acknowledgedIndex, Before before) {
        public Outcome {
            Objects.requireNonNull(answeredAt, "answeredAt");
            Objects.requireNonNull(client, "client");
            Objects.requireNonNull(read, "read");
            Objects.requireNonNull(before, "before");
        }

        /** True when the read missed a write acknowledged before it began. */
        public boolean stale() {
            return read.index() < acknowledgedIndex;
        }

        /**
         * ADR-0036: true when the read was served below a write of its own client whose success the client had heard
         * before it sent the query that was answered.
         */
        public boolean missedOwnWrite() {
            return read.index() < before.ownWrite();
        }

        /**
         * ADR-0036: true when the read was served below the index of an answer its client had heard before it sent the
         * query that was answered: the client saw the state go back.
         */
        public boolean wentBackward() {
            return read.index() < before.answered();
        }

        /** True when the value equals the key's value in the executed log at the read's index. */
        public boolean valueMatches() {
            return Objects.equals(read.value(), expected);
        }

        /** Ticks from the first query to the answer. */
        public long ticks() {
            return answeredAt.ticks() - read.invokedAt();
        }
    }

    /** The command executed at each index, as first observed; ignored duplicates are absent. */
    private final TreeMap<Long, String> executed = new TreeMap<>();
    /** The lowest index at which each client's command was executed, keyed {@code "n6 x=1"}. */
    private final TreeMap<String, Long> firstExecution = new TreeMap<>();
    /** For each tick with a write acknowledgement, the highest such write index up to then. */
    private final TreeMap<Long, Long> acknowledged = new TreeMap<>();
    /** ADR-0036: per client, the highest first execution among its writes whose success it observed so far. */
    private final TreeMap<NodeId, Long> ownWrites = new TreeMap<>();
    /** ADR-0036: per client, the highest index of the answers to its reads it observed so far. */
    private final TreeMap<NodeId, Long> ownAnswers = new TreeMap<>();
    /** ADR-0036: per client and query sequence number, what the client had seen when it sent the query. */
    private final TreeMap<NodeId, TreeMap<Long, Before>> queries = new TreeMap<>();
    /** ADR-0036: per client, the sequence number of the latest answered query delivered to it. */
    private final TreeMap<NodeId, Long> delivered = new TreeMap<>();

    /** Every answered read of the trace, in order. */
    public static List<Outcome> of(List<TraceEvent> trace) {
        var reads = new Reads();
        var outcomes = new ArrayList<Outcome>();
        for (TraceEvent event : trace) {
            reads.accept(event).ifPresent(outcomes::add);
        }
        return List.copyOf(outcomes);
    }

    /** Takes the next event; returns the outcome if it is an answered read. */
    public Optional<Outcome> accept(TraceEvent event) {
        switch (event) {
            case TraceEvent.Observed(_, _, EntryApplied applied) when applied.executed() -> {
                executed.putIfAbsent(applied.index(), applied.command());
                if (applied.request() != null) {
                    firstExecution.merge(applied.request().client() + " " + applied.command(), applied.index(), Math::min);
                }
            }
            case TraceEvent.Observed(SimTime time, NodeId client, CommandCompleted completed) -> {
                Long index = firstExecution.get(client + " " + completed.command());
                if (index != null) {
                    long highest = Math.max(index, latestAcknowledgedBefore(time.ticks() + 1));
                    acknowledged.put(time.ticks(), highest);
                    ownWrites.merge(client, index, Math::max);
                }
            }
            case TraceEvent.Sent(_, Message(_, NodeId client, _, _, ClientQuery query)) ->
                    queries.computeIfAbsent(client, any -> new TreeMap<>()).put(query.sequence(),
                            new Before(ownWrites.getOrDefault(client, 0L), ownAnswers.getOrDefault(client, 0L),
                                    query.seen().isPresent()));
            case TraceEvent.Delivered(_, Message(_, _, NodeId client, _, QueryReply reply)) when reply.answered() ->
                    delivered.put(client, reply.sequence());
            case TraceEvent.Observed(SimTime time, NodeId client, QueryAnswered read) -> {
                String expected = KeyValue.valueOf(List.copyOf(executed.headMap(read.index(), true).values()), read.key());
                var outcome = new Outcome(time, client, read, expected, latestAcknowledgedBefore(read.invokedAt()),
                        before(client));
                ownAnswers.merge(client, read.index(), Math::max);
                return Optional.of(outcome);
            }
            default -> { }
        }
        return Optional.empty();
    }

    /** ADR-0036: what {@code client} had seen when it sent the query whose answer was just delivered to it. */
    private Before before(NodeId client) {
        Long sequence = delivered.remove(client);
        Map<Long, Before> sent = queries.get(client);
        if (sequence == null || sent == null || !sent.containsKey(sequence)) {
            return Before.NONE;
        }
        return sent.get(sequence);
    }

    /** The highest write index acknowledged at a tick before {@code tick}, or 0. */
    private long latestAcknowledgedBefore(long tick) {
        Map.Entry<Long, Long> entry = acknowledged.lowerEntry(tick);
        return entry == null ? 0 : entry.getValue();
    }
}
