package chronos.consensus;

import chronos.core.NodeId;
import java.util.Objects;
import java.util.Optional;
import java.util.OptionalLong;

/**
 * Which client request a log entry came from (ADR-0016): the client's node and the
 * sequence number it gave the request. Printed as {@code n6#3}.
 *
 * <p>Since ADR-0022 it also carries the client's acknowledged {@code floor} when it sent the
 * request: the lowest number among its writes still without a success reply, or 0 for none.
 * It prints as {@code n6#3, floor=2}, and only when set. Two copies of one request may carry
 * different floors; {@link #identity()} names the request itself.
 *
 * <p>Since ADR-0023 a registered client's request names its {@code session}: the index of the
 * entry that registered it. 0 is the implicit session of a client that never registered. It
 * prints as {@code n7#9, session=6}, and only when set. A request is its client, session, and
 * sequence number.
 *
 * <p>Since ADR-0028 a request from a client with FIFO order may name, in {@code after}, the number of
 * the client's write just before it, in the same session: its {@link #predecessor()}. It prints as
 * {@code n6#5, floor=3, after=4}, last and only when set; two copies of one request may name
 * different predecessors, or none.
 *
 * <p>Since ADR-0036 a request from a client that tracks what it has seen carries {@code seen}, the highest log index
 * the client had seen when it sent this copy: the leader that applies the entry then answers with the entry's index. It
 * prints as {@code n6#5, seen=12}, last and only when present; two copies of one request may carry different values.
 * Only its presence decides whether a success names an index. The log keeps the value rather than a flag so that every
 * applied entry shows, in the trace, that the write landed above what its client had seen when it sent this copy.
 * Two copies with different values are different {@code RequestId}s. Deduplication goes by client, session, and
 * number, and {@link #identity()}, which held writes and the monitor use, drops it, as it drops the floor and the
 * predecessor.
 */
public record RequestId(NodeId client, long sequence, long floor, long session, long after, OptionalLong seen)
        implements Comparable<RequestId> {
    public RequestId {
        Objects.requireNonNull(client, "client");
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        if (floor < 0 || floor > sequence) {
            throw new IllegalArgumentException("A floor is 0 (none) or between 1 and the sequence number " + sequence
                    + ", not " + floor);
        }
        if (session < 0) {
            throw new IllegalArgumentException("A session is 0 (implicit) or the index that registered it, not "
                    + session);
        }
        if (after < 0) {
            throw new IllegalArgumentException("A request names no earlier write (0) or its number, not " + after
                    + " (ADR-0028)");
        }
        if (after > 0 && (after >= sequence || floor < 1 || floor > after)) {
            throw new IllegalArgumentException("A request that names write " + after + " needs a lower number than its "
                    + sequence + " and a floor from 1 to " + after + ", not " + floor + " (ADR-0028)");
        }
        ClientQuery.requireSeen(seen);
    }

    /** A request from a client that does not track what it has seen. */
    public RequestId(NodeId client, long sequence, long floor, long session, long after) {
        this(client, sequence, floor, session, after, OptionalLong.empty());
    }

    /** A request that names no earlier write. */
    public RequestId(NodeId client, long sequence, long floor, long session) {
        this(client, sequence, floor, session, 0);
    }

    /** A request in the implicit session. */
    public RequestId(NodeId client, long sequence, long floor) {
        this(client, sequence, floor, 0);
    }

    /** A request without a floor, in the implicit session. */
    public RequestId(NodeId client, long sequence) {
        this(client, sequence, 0);
    }

    /** The request itself, whatever floor, predecessor, and seen index this copy carried: client, session, number. */
    public RequestId identity() {
        return floor == 0 && after == 0 && seen.isEmpty() ? this : new RequestId(client, sequence, 0, session, 0);
    }

    /** ADR-0028: the write this copy names as the one before it, as its identity; empty when it names none. */
    public Optional<RequestId> predecessor() {
        return after == 0 ? Optional.empty() : Optional.of(new RequestId(client, after, 0, session, 0));
    }

    @Override
    public int compareTo(RequestId other) {
        int byClient = client.compareTo(other.client);
        if (byClient != 0) {
            return byClient;
        }
        int bySession = Long.compare(session, other.session);
        if (bySession != 0) {
            return bySession;
        }
        int bySequence = Long.compare(sequence, other.sequence);
        if (bySequence != 0) {
            return bySequence;
        }
        int byFloor = Long.compare(floor, other.floor);
        if (byFloor != 0) {
            return byFloor;
        }
        int byAfter = Long.compare(after, other.after);
        return byAfter != 0 ? byAfter : Long.compare(seen.orElse(-1), other.seen.orElse(-1)); // absent first
    }

    @Override
    public String toString() {
        return client + "#" + sequence + (session == 0 ? "" : ", session=" + session)
                + (floor == 0 ? "" : ", floor=" + floor) + (after == 0 ? "" : ", after=" + after)
                + (seen.isPresent() ? ", seen=" + seen.getAsLong() : "");
    }
}
