package chronos.consensus;

import chronos.core.NodeId;
import java.util.SortedMap;
import java.util.SortedSet;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * The client sessions of one server's state machine (ADR-0016, ADR-0022; Ongaro 2014, §6.3):
 * for each client, the sequence numbers it has executed, and the floor its requests have
 * acknowledged, if any. Every number below the floor counts as executed, so the session forgets
 * those. Volatile like the rest of the state machine: rebuilt from the snapshot and the log.
 */
final class Sessions {
    private final TreeMap<NodeId, TreeSet<Long>> executed = new TreeMap<>();
    private final TreeMap<NodeId, Long> floors = new TreeMap<>();

    /**
     * Records the request of an applied entry and returns whether it runs: false for a duplicate,
     * a number below its client's floor or already executed. Then the floor rises to the one the
     * request carried, and smaller numbers are forgotten.
     */
    boolean execute(RequestId request) {
        NodeId client = request.client();
        TreeSet<Long> numbers = executed.computeIfAbsent(client, id -> new TreeSet<>());
        boolean runs = request.sequence() >= floors.getOrDefault(client, 0L) && numbers.add(request.sequence());
        if (request.floor() > floors.getOrDefault(client, 0L)) {
            floors.put(client, request.floor());
            numbers.headSet(request.floor()).clear();
        }
        return runs;
    }

    /** Each client's executed numbers at or above its floor, as a snapshot keeps them. */
    SortedMap<NodeId, SortedSet<Long>> executed() {
        var copy = new TreeMap<NodeId, SortedSet<Long>>();
        executed.forEach((client, numbers) -> copy.put(client, new TreeSet<>(numbers)));
        return copy;
    }

    /** The floor of each client that has one. */
    SortedMap<NodeId, Long> floors() {
        return new TreeMap<>(floors);
    }

    /** The most numbers one client's session keeps; 0 without sessions. */
    int largest() {
        return executed.values().stream().mapToInt(TreeSet::size).max().orElse(0);
    }

    /** No sessions, as at the start of the log. */
    void clear() {
        executed.clear();
        floors.clear();
    }

    /** The sessions a snapshot kept. */
    void load(Snapshot snapshot) {
        clear();
        snapshot.sessions().forEach((client, numbers) -> executed.put(client, new TreeSet<>(numbers)));
        floors.putAll(snapshot.floors());
    }
}
