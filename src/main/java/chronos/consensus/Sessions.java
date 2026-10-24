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
 *
 * <p>Since ADR-0030 a registered session also keeps the number its registration carried and the
 * index of the latest entry applied in it. A registration whose client and number match an open
 * session's opens nothing: it is a copy of the one that opened that session, and counts as activity
 * there. With a bound, a registration that would open one session too many first evicts the least
 * recently used: the open session whose latest entry has the lowest index.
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

    /**
     * A registered session: whose it is, the number its registration carried (ADR-0030), its numbers, and
     * the time and index of its latest applied entry.
     */
    private static final class Registered {
        private final NodeId client;
        private final long registration;
        private final Numbers numbers = new Numbers();
        private long lastActive;
        private long lastIndex;

        private Registered(NodeId client, long registration, long lastActive, long lastIndex) {
            this.client = client;
            this.registration = registration;
            this.lastActive = lastActive;
            this.lastIndex = lastIndex;
        }

        /** An entry of time {@code time} at {@code index} was applied in this session. */
        private void touch(long time, long index) {
            lastActive = time;
            lastIndex = index;
        }
    }

    /**
     * What applying a registration did (ADR-0030): the {@code session} it names, its own index when it
     * opened one and an earlier copy's otherwise, and the sessions it evicted first, with their clients.
     */
    record Registration(long session, SortedMap<Long, NodeId> evicted) {}

    private final TreeMap<NodeId, Numbers> implicit = new TreeMap<>();
    private final TreeMap<Long, Registered> registered = new TreeMap<>();

    /**
     * Records the request of an applied entry at {@code index}, of time {@code time}: in its implicit
     * session, which every client has; or in its registered session, if this server has a record of it
     * for that client, which then was active at {@code time} and {@code index}, a duplicate included.
     */
    Verdict execute(RequestId request, long time, long index) {
        if (request.session() == 0) {
            Numbers numbers = implicit.computeIfAbsent(request.client(), client -> new Numbers());
            return numbers.execute(request) ? Verdict.RUNS : Verdict.DUPLICATE;
        }
        Registered session = registered.get(request.session());
        if (session == null || !session.client.equals(request.client())) {
            return Verdict.EXPIRED;
        }
        session.touch(time, index);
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

    /**
     * ADR-0030: applies the registration entry at {@code index}, of time {@code time}. If an open session
     * of the same client was opened by a registration with the same number, this is a copy of it: it opens
     * nothing and is activity in that session. Otherwise, while {@code bound} sessions or more are open (0
     * sets no bound), the least recently used is evicted, and then the registration opens session
     * {@code index}.
     */
    Registration register(long index, RequestId registration, long time, int bound) {
        for (var open : registered.entrySet()) {
            Registered session = open.getValue();
            if (session.client.equals(registration.client()) && session.registration == registration.sequence()) {
                session.touch(time, index);
                return new Registration(open.getKey(), new TreeMap<>());
            }
        }
        var evicted = new TreeMap<Long, NodeId>();
        while (bound > 0 && registered.size() >= bound) {
            long leastRecent = registered.firstKey();
            for (var open : registered.entrySet()) {
                if (open.getValue().lastIndex < registered.get(leastRecent).lastIndex) {
                    leastRecent = open.getKey();
                }
            }
            evicted.put(leastRecent, registered.remove(leastRecent).client);
        }
        open(index, registration, time);
        return new Registration(index, evicted);
    }

    /**
     * Opens session {@code session}, the index of {@code registration}'s entry, of time {@code time}, for
     * the registration's client; that entry is its latest.
     */
    void open(long session, RequestId registration, long time) {
        if (registered.containsKey(session)) {
            throw new IllegalStateException("Session " + session + " is already open");
        }
        registered.put(session, new Registered(registration.client(), registration.sequence(), time, session));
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
        registered.forEach((id, session) -> copy.put(id, new RegisteredSession(session.client, session.registration,
                session.numbers.executed, session.numbers.floor, session.lastActive, session.lastIndex)));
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
            var session = new Registered(kept.client(), kept.registration(), kept.lastActive(), kept.lastIndex());
            session.numbers.executed.addAll(kept.executed());
            session.numbers.floor = kept.floor();
            registered.put(id, session);
        });
    }

    private Numbers numbersOf(NodeId client) {
        return implicit.computeIfAbsent(client, id -> new Numbers());
    }
}
