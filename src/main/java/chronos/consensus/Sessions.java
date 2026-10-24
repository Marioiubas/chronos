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
 *
 * <p>Since ADR-0023 a client may also register: its session is named by the index of its
 * registration entry, keeps the same numbers and floor, and its last activity, the time of the
 * latest entry applied in it. A registered session can expire; an implicit one, keyed by the
 * client's node, never does. A request in a registered session this server has no record of does
 * not run.
 */
final class Sessions {
    /** What the state machine does with an applied request. */
    enum Verdict {
        /** Runs: its session has no record of it. */
        RUNS,
        /** Ignored: its session executed it already, or it lies below the session's floor. */
        DUPLICATE,
        /** Not run: no record of its registered session (never opened, or expired). */
        EXPIRED
    }

    /** One session's executed numbers and floor. */
    private static final class Numbers {
        private final TreeSet<Long> executed = new TreeSet<>();
        private long floor;

        /**
         * Whether the request runs: not below the floor nor already executed. Then the floor rises
         * to the one the request carried, and smaller numbers are forgotten.
         */
        private boolean execute(RequestId request) {
            boolean runs = request.sequence() >= floor && executed.add(request.sequence());
            if (request.floor() > floor) {
                floor = request.floor();
                executed.headSet(floor).clear();
            }
            return runs;
        }
    }

    /** A registered session: whose it is, its numbers, and the time of its latest applied entry. */
    private static final class Registered {
        private final NodeId client;
        private final Numbers numbers = new Numbers();
        private long lastActive;

        private Registered(NodeId client, long lastActive) {
            this.client = client;
            this.lastActive = lastActive;
        }
    }

    private final TreeMap<NodeId, Numbers> implicit = new TreeMap<>();
    private final TreeMap<Long, Registered> registered = new TreeMap<>();

    /**
     * Records the request of an applied entry of time {@code time}: in its implicit session, which
     * every client has; or in its registered session, if this server has a record of it for that
     * client, which then was active at {@code time}, a duplicate included.
     */
    Verdict execute(RequestId request, long time) {
        if (request.session() == 0) {
            Numbers numbers = implicit.computeIfAbsent(request.client(), client -> new Numbers());
            return numbers.execute(request) ? Verdict.RUNS : Verdict.DUPLICATE;
        }
        Registered session = registered.get(request.session());
        if (session == null || !session.client.equals(request.client())) {
            return Verdict.EXPIRED;
        }
        session.lastActive = time;
        return session.numbers.execute(request) ? Verdict.RUNS : Verdict.DUPLICATE;
    }

    /**
     * Whether this state machine has run the request, or it lies below its session's floor (ADR-0028):
     * in its client's implicit session, or in its registered session while this server has a record of
     * it for that client. False without a record.
     */
    boolean done(RequestId request) {
        Numbers numbers;
        if (request.session() == 0) {
            numbers = implicit.get(request.client());
        } else {
            Registered session = registered.get(request.session());
            numbers = session == null || !session.client.equals(request.client()) ? null : session.numbers;
        }
        return numbers != null && (request.sequence() < numbers.floor || numbers.executed.contains(request.sequence()));
    }

    /** Opens {@code client}'s registered session {@code session}, the index of its registration entry, of time {@code time}. */
    void open(long session, NodeId client, long time) {
        if (registered.containsKey(session)) {
            throw new IllegalStateException("Session " + session + " is already open");
        }
        registered.put(session, new Registered(client, time));
    }

    /**
     * ADR-0023: before applying an entry of time {@code time}, forgets every registered session last
     * active before {@code time - timeout}, and returns them with their clients in session order.
     * A timeout of 0 never expires a session.
     */
    SortedMap<Long, NodeId> expire(long time, long timeout) {
        var expired = new TreeMap<Long, NodeId>();
        if (timeout == 0) {
            return expired;
        }
        for (var session : registered.entrySet()) {
            if (session.getValue().lastActive < time - timeout) {
                expired.put(session.getKey(), session.getValue().client);
            }
        }
        registered.keySet().removeAll(expired.keySet());
        return expired;
    }

    /** Each client's executed numbers at or above its floor in its implicit session, as a snapshot keeps them. */
    SortedMap<NodeId, SortedSet<Long>> executed() {
        var copy = new TreeMap<NodeId, SortedSet<Long>>();
        implicit.forEach((client, numbers) -> copy.put(client, new TreeSet<>(numbers.executed)));
        return copy;
    }

    /** The floor of each implicit session that has one. */
    SortedMap<NodeId, Long> floors() {
        var floors = new TreeMap<NodeId, Long>();
        implicit.forEach((client, numbers) -> {
            if (numbers.floor > 0) {
                floors.put(client, numbers.floor);
            }
        });
        return floors;
    }

    /** The registered sessions open now, by identifier, as a snapshot keeps them. */
    SortedMap<Long, RegisteredSession> registered() {
        var copy = new TreeMap<Long, RegisteredSession>();
        registered.forEach((id, session) -> copy.put(id, new RegisteredSession(session.client,
                session.numbers.executed, session.numbers.floor, session.lastActive)));
        return copy;
    }

    /** How many registered sessions are open. */
    int live() {
        return registered.size();
    }

    /** The most numbers one session keeps, implicit or registered; 0 without sessions. */
    int largest() {
        int implicitLargest = implicit.values().stream().mapToInt(numbers -> numbers.executed.size()).max().orElse(0);
        int registeredLargest = registered.values().stream().mapToInt(session -> session.numbers.executed.size()).max()
                .orElse(0);
        return Math.max(implicitLargest, registeredLargest);
    }

    /** No sessions, as at the start of the log. */
    void clear() {
        implicit.clear();
        registered.clear();
    }

    /** The sessions a snapshot kept. */
    void load(Snapshot snapshot) {
        clear();
        snapshot.sessions().forEach((client, numbers) -> numbersOf(client).executed.addAll(numbers));
        snapshot.floors().forEach((client, floor) -> numbersOf(client).floor = floor);
        snapshot.registered().forEach((id, kept) -> {
            var session = new Registered(kept.client(), kept.lastActive());
            session.numbers.executed.addAll(kept.executed());
            session.numbers.floor = kept.floor();
            registered.put(id, session);
        });
    }

    private Numbers numbersOf(NodeId client) {
        return implicit.computeIfAbsent(client, id -> new Numbers());
    }
}
