package chronos.consensus;

import chronos.core.NodeId;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.SortedMap;
import java.util.SortedSet;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.stream.Collectors;

/**
 * A server's state machine at log index {@code index} (ADR-0020; Ongaro 2014, §5.1): the value of
 * each key, each client's executed sequence numbers (ADR-0016), and how many commands it had
 * executed, together with the term of the entry at {@code index}, which anchors the log after it.
 * It also keeps the membership of the latest configuration entry at or below {@code index}
 * (ADR-0021; §5.1), or null when no such entry exists, and then prints exactly as before.
 * Immutable: the maps are copied.
 */
public record Snapshot(long index, long term, SortedMap<String, String> values,
        SortedMap<NodeId, SortedSet<Long>> sessions, long executed, Membership membership) {
    public Snapshot {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("A snapshot covers at least one entry, of a term >= 1");
        }
        if (executed < 0 || executed > index) {
            throw new IllegalArgumentException("A snapshot executed between 0 and " + index + " commands, not " + executed);
        }
        values = Collections.unmodifiableSortedMap(new TreeMap<>(values));
        var copied = new TreeMap<NodeId, SortedSet<Long>>();
        sessions.forEach((client, sequences) -> copied.put(Objects.requireNonNull(client, "client"),
                Collections.unmodifiableSortedSet(new TreeSet<>(sequences))));
        sessions = Collections.unmodifiableSortedMap(copied);
    }

    /** A snapshot below every configuration entry. */
    public Snapshot(long index, long term, SortedMap<String, String> values, SortedMap<NodeId, SortedSet<Long>> sessions,
            long executed) {
        this(index, term, values, sessions, executed, null);
    }

    /** A snapshot of live state, copied: {@code values} and {@code sessions} may change afterwards. */
    public static Snapshot of(long index, long term, Map<String, String> values, Map<NodeId, ? extends Set<Long>> sessions,
            long executed) {
        return of(index, term, values, sessions, executed, null);
    }

    /** Like {@link #of(long, long, Map, Map, long)}, keeping {@code membership}, null for none (ADR-0021). */
    public static Snapshot of(long index, long term, Map<String, String> values, Map<NodeId, ? extends Set<Long>> sessions,
            long executed, Membership membership) {
        var sortedSessions = new TreeMap<NodeId, SortedSet<Long>>();
        sessions.forEach((client, sequences) -> sortedSessions.put(client, new TreeSet<>(sequences)));
        return new Snapshot(index, term, new TreeMap<>(values), sortedSessions, executed, membership);
    }

    /** Sessions print as ranges of sequence numbers, for example {@code n6:1-12,14}, so a trace line stays short. */
    @Override
    public String toString() {
        return "Snapshot[index=" + index + ", term=" + term + ", values=" + values + ", sessions={"
                + sessions.entrySet().stream().map(session -> session.getKey() + ":" + ranges(session.getValue()))
                        .collect(Collectors.joining(", "))
                + "}, executed=" + executed + (membership == null ? "" : ", membership=" + membership) + "]";
    }

    private static String ranges(SortedSet<Long> sequences) {
        var parts = new ArrayList<String>();
        List<Long> sorted = List.copyOf(sequences);
        int start = 0;
        for (int i = 1; i <= sorted.size(); i++) {
            if (i == sorted.size() || sorted.get(i) != sorted.get(i - 1) + 1) {
                long from = sorted.get(start);
                long to = sorted.get(i - 1);
                parts.add(from == to ? Long.toString(from) : from + "-" + to);
                start = i;
            }
        }
        return String.join(",", parts);
    }
}
