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
 * {@code floors} keeps the floor of each session that has one (ADR-0022): every number below it
 * counts as executed, and the session keeps only numbers at or above it. Without floors it prints
 * exactly as before. {@code registered} keeps the registered sessions open at {@code index}
 * (ADR-0023), by identifier; without any it prints exactly as before. {@code time} is the time
 * of the entry at {@code index} (ADR-0024), so that the log's time can carry on from it once the
 * entries are gone; 0 when entries carry no time, and then it prints exactly as before.
 * Immutable: the maps are copied.
 */
public record Snapshot(long index, long term, SortedMap<String, String> values,
        SortedMap<NodeId, SortedSet<Long>> sessions, SortedMap<NodeId, Long> floors,
        SortedMap<Long, RegisteredSession> registered, long executed, Membership membership, long time) {
    public Snapshot {
        if (index < 1 || term < 1) {
            throw new IllegalArgumentException("A snapshot covers at least one entry, of a term >= 1");
        }
        if (time < 0) {
            throw new IllegalArgumentException("A snapshot's time is non-negative");
        }
        if (executed < 0 || executed > index) {
            throw new IllegalArgumentException("A snapshot executed between 0 and " + index + " commands, not " + executed);
        }
        values = Collections.unmodifiableSortedMap(new TreeMap<>(values));
        var copied = new TreeMap<NodeId, SortedSet<Long>>();
        sessions.forEach((client, sequences) -> copied.put(Objects.requireNonNull(client, "client"),
                Collections.unmodifiableSortedSet(new TreeSet<>(sequences))));
        sessions = Collections.unmodifiableSortedMap(copied);
        floors = Collections.unmodifiableSortedMap(new TreeMap<>(floors));
        for (var floor : floors.entrySet()) {
            SortedSet<Long> kept = sessions.get(floor.getKey());
            if (floor.getValue() < 1 || (kept != null && !kept.isEmpty() && kept.first() < floor.getValue())) {
                throw new IllegalArgumentException("A floor is at least 1, and a session keeps no number below it: "
                        + floor.getKey() + " has floor " + floor.getValue() + " and " + kept);
            }
        }
        registered = Collections.unmodifiableSortedMap(new TreeMap<>(registered));
        for (var session : registered.entrySet()) {
            Objects.requireNonNull(session.getValue(), "session");
            if (session.getKey() < 1 || session.getKey() > index) {
                throw new IllegalArgumentException("A registered session is named by an index the snapshot covers, not "
                        + session.getKey());
            }
            long latest = session.getValue().lastIndex();
            if (latest < session.getKey() || latest > index) {
                throw new IllegalArgumentException("A session's latest entry lies between its registration and the "
                        + "snapshot's index (ADR-0030), not at " + latest);
            }
        }
    }

    /** A snapshot of entries without times. */
    public Snapshot(long index, long term, SortedMap<String, String> values, SortedMap<NodeId, SortedSet<Long>> sessions,
            SortedMap<NodeId, Long> floors, SortedMap<Long, RegisteredSession> registered, long executed,
            Membership membership) {
        this(index, term, values, sessions, floors, registered, executed, membership, 0);
    }

    /** A snapshot without registered sessions. */
    public Snapshot(long index, long term, SortedMap<String, String> values, SortedMap<NodeId, SortedSet<Long>> sessions,
            SortedMap<NodeId, Long> floors, long executed, Membership membership) {
        this(index, term, values, sessions, floors, new TreeMap<>(), executed, membership);
    }

    /** A snapshot below every configuration entry, without floors. */
    public Snapshot(long index, long term, SortedMap<String, String> values, SortedMap<NodeId, SortedSet<Long>> sessions,
            long executed) {
        this(index, term, values, sessions, executed, null);
    }

    /** A snapshot without floors. */
    public Snapshot(long index, long term, SortedMap<String, String> values, SortedMap<NodeId, SortedSet<Long>> sessions,
            long executed, Membership membership) {
        this(index, term, values, sessions, new TreeMap<>(), executed, membership);
    }

    /** A snapshot of live state, copied: {@code values} and {@code sessions} may change afterwards. */
    public static Snapshot of(long index, long term, Map<String, String> values, Map<NodeId, ? extends Set<Long>> sessions,
            long executed) {
        return of(index, term, values, sessions, executed, null);
    }

    /** Like {@link #of(long, long, Map, Map, long)}, keeping {@code membership}, null for none (ADR-0021). */
    public static Snapshot of(long index, long term, Map<String, String> values, Map<NodeId, ? extends Set<Long>> sessions,
            long executed, Membership membership) {
        return of(index, term, values, sessions, Map.of(), executed, membership);
    }

    /** Like {@link #of(long, long, Map, Map, long, Membership)}, keeping the sessions' floors (ADR-0022). */
    public static Snapshot of(long index, long term, Map<String, String> values, Map<NodeId, ? extends Set<Long>> sessions,
            Map<NodeId, Long> floors, long executed, Membership membership) {
        return of(index, term, values, sessions, floors, Map.of(), executed, membership);
    }

    /** Like {@link #of(long, long, Map, Map, Map, long, Membership)}, keeping registered sessions (ADR-0023). */
    public static Snapshot of(long index, long term, Map<String, String> values, Map<NodeId, ? extends Set<Long>> sessions,
            Map<NodeId, Long> floors, Map<Long, RegisteredSession> registered, long executed, Membership membership) {
        return of(index, term, values, sessions, floors, registered, executed, membership, 0);
    }

    /** Like the above, keeping the time of the entry at {@code index} (ADR-0024). */
    public static Snapshot of(long index, long term, Map<String, String> values, Map<NodeId, ? extends Set<Long>> sessions,
            Map<NodeId, Long> floors, Map<Long, RegisteredSession> registered, long executed, Membership membership,
            long time) {
        var sortedSessions = new TreeMap<NodeId, SortedSet<Long>>();
        sessions.forEach((client, sequences) -> sortedSessions.put(client, new TreeSet<>(sequences)));
        return new Snapshot(index, term, new TreeMap<>(values), sortedSessions, new TreeMap<>(floors),
                new TreeMap<>(registered), executed, membership, time);
    }

    /**
     * ADR-0034: how many records this snapshot carries, which a link's bandwidth limits: each key's value, each
     * client's session (its numbers and floor), and each registered session. The header (index, term, executed
     * count, membership, time) is not a record.
     */
    public int records() {
        return values.size() + clients().size() + registered.size();
    }

    /**
     * ADR-0034 (Ongaro 2014, Figure 5.3, chunks): this snapshot with only its records from {@code from}
     * (inclusive) to {@code to} (exclusive), counted in the order of {@link #records()}: the keys in order, then
     * the clients' sessions by client (a client's numbers and floor together), then the registered sessions by
     * identifier. The header stays.
     */
    public Snapshot slice(int from, int to) {
        if (from < 0 || to < from || to > records()) {
            throw new IllegalArgumentException("A slice of records " + from + ".." + to + " of a snapshot of "
                    + records());
        }
        var keptValues = new TreeMap<String, String>();
        var keptSessions = new TreeMap<NodeId, SortedSet<Long>>();
        var keptFloors = new TreeMap<NodeId, Long>();
        var keptRegistered = new TreeMap<Long, RegisteredSession>();
        int position = 0;
        for (var value : values.entrySet()) {
            if (position >= from && position < to) {
                keptValues.put(value.getKey(), value.getValue());
            }
            position++;
        }
        for (NodeId client : clients()) {
            if (position >= from && position < to) {
                if (sessions.containsKey(client)) {
                    keptSessions.put(client, sessions.get(client));
                }
                if (floors.containsKey(client)) {
                    keptFloors.put(client, floors.get(client));
                }
            }
            position++;
        }
        for (var session : registered.entrySet()) {
            if (position >= from && position < to) {
                keptRegistered.put(session.getKey(), session.getValue());
            }
            position++;
        }
        return new Snapshot(index, term, keptValues, keptSessions, keptFloors, keptRegistered, executed, membership,
                time);
    }

    /**
     * ADR-0034: this part of a snapshot followed by {@code next}, a part of the same snapshot (the same header: index,
     * term, executed count, membership, time) whose records are all new to this one; the follower assembles a chunked
     * snapshot this way. Another header, or a record already held, is refused.
     */
    public Snapshot append(Snapshot next) {
        if (next.index != index || next.term != term || next.executed != executed
                || !Objects.equals(next.membership, membership) || next.time != time) {
            throw new IllegalArgumentException("A part of another snapshot: " + next + " after " + this);
        }
        var joinedValues = new TreeMap<String, String>(values);
        var joinedSessions = new TreeMap<NodeId, SortedSet<Long>>(sessions);
        var joinedFloors = new TreeMap<NodeId, Long>(floors);
        var joinedRegistered = new TreeMap<Long, RegisteredSession>(registered);
        boolean overlaps = next.values.keySet().stream().anyMatch(joinedValues::containsKey)
                || next.clients().stream().anyMatch(client -> joinedSessions.containsKey(client)
                        || joinedFloors.containsKey(client))
                || next.registered.keySet().stream().anyMatch(joinedRegistered::containsKey);
        if (overlaps) {
            throw new IllegalArgumentException("Parts of a snapshot share no record: " + next + " after " + this);
        }
        joinedValues.putAll(next.values);
        joinedSessions.putAll(next.sessions);
        joinedFloors.putAll(next.floors);
        joinedRegistered.putAll(next.registered);
        return new Snapshot(index, term, joinedValues, joinedSessions, joinedFloors, joinedRegistered, executed,
                membership, time);
    }

    /** Every client with a session record: those with executed numbers, and those with only a floor. */
    private TreeSet<NodeId> clients() {
        var clients = new TreeSet<NodeId>(sessions.keySet());
        clients.addAll(floors.keySet());
        return clients;
    }

    /**
     * Sessions print as ranges of sequence numbers, for example {@code n6:1-12,14}, so a trace line stays short;
     * a floor comes first, as in {@code n6:<5,5-7} (ADR-0022). Registered sessions follow, by identifier, as
     * in {@code registered={6=n7:1-5@119}} (ADR-0023), and the time last, when set (ADR-0024).
     */
    @Override
    public String toString() {
        var clients = new TreeSet<NodeId>(sessions.keySet());
        clients.addAll(floors.keySet());
        return "Snapshot[index=" + index + ", term=" + term + ", values=" + values + ", sessions={"
                + clients.stream().map(client -> client + ":" + session(client)).collect(Collectors.joining(", "))
                + "}" + (registered.isEmpty() ? "" : ", registered=" + registered) + ", executed=" + executed
                + (membership == null ? "" : ", membership=" + membership) + (time == 0 ? "" : ", time=" + time) + "]";
    }

    private String session(NodeId client) {
        var parts = new ArrayList<String>();
        if (floors.containsKey(client)) {
            parts.add("<" + floors.get(client));
        }
        SortedSet<Long> kept = sessions.get(client);
        if (kept != null && !kept.isEmpty()) {
            parts.add(ranges(kept));
        }
        return String.join(",", parts);
    }

    /** Sequence numbers as ranges, for example {@code 1-12,14}. */
    static String ranges(SortedSet<Long> sequences) {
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
