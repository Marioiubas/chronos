package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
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
 */
public final class Reads {
    /**
     * One answered read: when and by which client it was answered, what it saw, the value the
     * executed log gives the key at its index, and the highest write index acknowledged
     * before it began (0 if none).
     */
    public record Outcome(SimTime answeredAt, NodeId client, QueryAnswered read, String expected,
            long acknowledgedIndex) {
        public Outcome {
            Objects.requireNonNull(answeredAt, "answeredAt");
            Objects.requireNonNull(client, "client");
            Objects.requireNonNull(read, "read");
        }

        /** True when the read missed a write acknowledged before it began. */
        public boolean stale() {
            return read.index() < acknowledgedIndex;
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
                }
            }
            case TraceEvent.Observed(SimTime time, NodeId client, QueryAnswered read) -> {
                String expected = KeyValue.valueOf(List.copyOf(executed.headMap(read.index(), true).values()), read.key());
                return Optional.of(new Outcome(time, client, read, expected, latestAcknowledgedBefore(read.invokedAt())));
            }
            default -> { }
        }
        return Optional.empty();
    }

    /** The highest write index acknowledged at a tick before {@code tick}, or 0. */
    private long latestAcknowledgedBefore(long tick) {
        Map.Entry<Long, Long> entry = acknowledged.lowerEntry(tick);
        return entry == null ? 0 : entry.getValue();
    }
}
