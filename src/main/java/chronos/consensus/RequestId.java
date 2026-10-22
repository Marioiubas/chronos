package chronos.consensus;

import chronos.core.NodeId;
import java.util.Objects;

/**
 * Which client request a log entry came from (ADR-0016): the client's node and the
 * sequence number it gave the request. Printed as {@code n6#3}.
 *
 * <p>Since ADR-0022 it also carries the client's acknowledged {@code floor} when it sent the
 * request: the lowest number among its writes still without a success reply, or 0 for none.
 * It prints as {@code n6#3, floor=2}, and only when set. Two copies of one request may carry
 * different floors; {@link #withoutFloor()} names the request itself.
 *
 * <p>Since ADR-0023 a registered client's request names its {@code session}: the index of the
 * entry that registered it. 0 is the implicit session of a client that never registered. It
 * prints as {@code n7#9, session=6}, and only when set. A request is its client, session, and
 * sequence number.
 */
public record RequestId(NodeId client, long sequence, long floor, long session) implements Comparable<RequestId> {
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
    }

    /** A request in the implicit session. */
    public RequestId(NodeId client, long sequence, long floor) {
        this(client, sequence, floor, 0);
    }

    /** A request without a floor, in the implicit session. */
    public RequestId(NodeId client, long sequence) {
        this(client, sequence, 0);
    }

    /** The request itself, whatever floor this copy carried. */
    public RequestId withoutFloor() {
        return floor == 0 ? this : new RequestId(client, sequence, 0, session);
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
        return bySequence != 0 ? bySequence : Long.compare(floor, other.floor);
    }

    @Override
    public String toString() {
        return client + "#" + sequence + (session == 0 ? "" : ", session=" + session)
                + (floor == 0 ? "" : ", floor=" + floor);
    }
}
