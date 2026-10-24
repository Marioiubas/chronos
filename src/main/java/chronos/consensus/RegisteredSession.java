package chronos.consensus;

import chronos.core.NodeId;
import java.util.Collections;
import java.util.Objects;
import java.util.SortedSet;
import java.util.TreeSet;

/**
 * A registered client's session as a snapshot keeps it (ADR-0023): its client, the sequence numbers
 * it executed at or above its {@code floor} (0 for none, ADR-0022), and its last activity, the time
 * of the latest entry applied in it (0 without a session timeout). Since ADR-0030 it also keeps the
 * number its {@code registration} carried, so that a later copy of that registration is told from a
 * new one, and {@code lastIndex}, the index of the latest entry applied in it, which orders sessions
 * from least to most recently used. Printed as {@code n7#4:<3,3-5@119 last=12}: the registration's
 * request, then the floor and the time only when set, and the latest index last. Immutable: the
 * numbers are copied.
 */
public record RegisteredSession(NodeId client, long registration, SortedSet<Long> executed, long floor,
        long lastActive, long lastIndex) {
    public RegisteredSession {
        Objects.requireNonNull(client, "client");
        executed = Collections.unmodifiableSortedSet(new TreeSet<>(executed));
        if (registration < 1) {
            throw new IllegalArgumentException("A registration's number is at least 1, not " + registration);
        }
        if (floor < 0 || lastActive < 0) {
            throw new IllegalArgumentException("A floor and a last activity are 0 (none) or positive");
        }
        if (lastIndex < 1) {
            throw new IllegalArgumentException("A session's latest entry has an index of at least 1, not " + lastIndex);
        }
        if (!executed.isEmpty() && (executed.first() < Math.max(floor, 1))) {
            throw new IllegalArgumentException("A session keeps numbers from 1, and none below its floor " + floor
                    + ": " + executed);
        }
    }

    @Override
    public String toString() {
        var parts = new java.util.ArrayList<String>();
        if (floor > 0) {
            parts.add("<" + floor);
        }
        if (!executed.isEmpty()) {
            parts.add(Snapshot.ranges(executed));
        }
        return client + "#" + registration + ":" + String.join(",", parts) + (lastActive == 0 ? "" : "@" + lastActive)
                + " last=" + lastIndex;
    }
}
