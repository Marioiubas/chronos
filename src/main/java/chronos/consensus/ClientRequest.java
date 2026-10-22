package chronos.consensus;

import chronos.network.MessageBody;
import java.util.Objects;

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
 */
public record ClientRequest(long sequence, String command, long floor, long session) implements MessageBody {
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
                + (session == 0 ? "" : ", session=" + session) + (floor == 0 ? "" : ", floor=" + floor) + "]";
    }
}
