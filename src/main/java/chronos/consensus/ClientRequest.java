package chronos.consensus;

import chronos.network.MessageBody;
import java.util.Objects;
import java.util.OptionalLong;

/**
 * A client asks a server to run {@code command} (ADR-0016). The client is the envelope's
 * source; {@code sequence} identifies the request among the client's own. Not a
 * {@link RaftMessage}: it carries no term.
 *
 * <p>A client with several operations in flight (ADR-0022) also sends its acknowledged
 * {@code floor}: the lowest number among its writes still without a success reply. 0 means
 * none, and then the request prints exactly as before.
 *
 * <p>A registered client (ADR-0023) names its {@code session}, 0 for none, printed only when set.
 * Only a registered client sends the reserved {@link RaftNode#KEEPALIVE}; no client sends the
 * commands of the entries servers make themselves: {@link RaftNode#NOOP}, {@link RaftNode#CONFIG},
 * and {@link RaftNode#REGISTER}.
 *
 * <p>With FIFO order (ADR-0028) a write also names, in {@code after}, the number of the client's
 * previous write while that has no success; 0 means none, printed only when set. A request that
 * names one carries a floor at or below it, and the number it names is below its own.
 *
 * <p>Since ADR-0036 a client that tracks what it has seen sends, with every request, {@code seen}: the highest log
 * index it has seen in an answer (Ongaro 2014, §6.4.1, p. 75: clients "would provide this information to servers on
 * each request"). A leader appends the request whatever its value, and answers its success with the index the entry
 * ran at, which the client then has seen. Empty for a client that does not track, printed last and only when present.
 */
public record ClientRequest(long sequence, String command, long floor, long session, long after, OptionalLong seen)
        implements MessageBody {
    public ClientRequest {
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        Objects.requireNonNull(command, "command");
        if (floor < 0 || floor > sequence) {
            throw new IllegalArgumentException("A floor is 0 (none) or between 1 and the sequence number " + sequence
                    + ", not " + floor);
        }
        if (session < 0) {
            throw new IllegalArgumentException("A session is 0 (none) or the index that registered it, not " + session);
        }
        if (RaftNode.serverMade(command)) {
            throw new IllegalArgumentException("Only servers make " + command + " entries");
        }
        if (command.equals(RaftNode.KEEPALIVE) && session == 0) {
            throw new IllegalArgumentException("Only a registered client keeps its session alive");
        }
        if (after < 0) {
            throw new IllegalArgumentException("A request names no earlier write (0) or its number, not " + after
                    + " (ADR-0028)");
        }
        if (after > 0 && (after >= sequence || floor < 1 || floor > after)) {
            throw new IllegalArgumentException("A request that names write " + after + " needs a lower number than its "
                    + sequence + " and a floor from 1 to " + after + ", not " + floor + " (ADR-0028)");
        }
        if (after > 0 && command.equals(RaftNode.KEEPALIVE)) {
            throw new IllegalArgumentException("A keep-alive names no earlier write (ADR-0028)");
        }
        ClientQuery.requireSeen(seen);
    }

    /** A request from a client that does not track what it has seen. */
    public ClientRequest(long sequence, String command, long floor, long session, long after) {
        this(sequence, command, floor, session, after, OptionalLong.empty());
    }

    /** A request that names no earlier write. */
    public ClientRequest(long sequence, String command, long floor, long session) {
        this(sequence, command, floor, session, 0);
    }

    /** A request without a session. */
    public ClientRequest(long sequence, String command, long floor) {
        this(sequence, command, floor, 0);
    }

    /** A request without a floor or a session. */
    public ClientRequest(long sequence, String command) {
        this(sequence, command, 0);
    }

    @Override
    public String toString() {
        return "ClientRequest[sequence=" + sequence + ", command=" + command
                + (session == 0 ? "" : ", session=" + session) + (floor == 0 ? "" : ", floor=" + floor)
                + (after == 0 ? "" : ", after=" + after) + (seen.isPresent() ? ", seen=" + seen.getAsLong() : "") + "]";
    }
}
