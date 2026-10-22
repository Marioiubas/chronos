package chronos.consensus;

import chronos.core.NodeId;
import java.util.Collections;
import java.util.Objects;
import java.util.SortedSet;
import java.util.TreeSet;

/**
 * A registered client's session as a snapshot keeps it (ADR-0023): its client, the sequence numbers
 * it executed at or above its {@code floor} (0 for none, ADR-0022), and its last activity, the time
 * of the latest entry applied in it (0 without a session timeout). Printed as {@code n7:<3,3-5@119},
 * the floor and the time only when set. Immutable: the numbers are copied.
 */
public record RegisteredSession(NodeId client, SortedSet<Long> executed, long floor, long lastActive) {
    public RegisteredSession {
        Objects.requireNonNull(client, "client");
        executed = Collections.unmodifiableSortedSet(new TreeSet<>(executed));
        if (floor < 0 || lastActive < 0) {
            throw new IllegalArgumentException("A floor and a last activity are 0 (none) or positive");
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
        return client + ":" + String.join(",", parts) + (lastActive == 0 ? "" : "@" + lastActive);
    }
}
