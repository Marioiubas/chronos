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
 */
public record ClientRequest(long sequence, String command, long floor) implements MessageBody {
    public ClientRequest {
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        Objects.requireNonNull(command, "command");
        if (floor < 0 || floor > sequence) {
            throw new IllegalArgumentException("A floor is 0 (none) or between 1 and the sequence number " + sequence
                    + ", not " + floor);
        }
    }

    /** A request without a floor. */
    public ClientRequest(long sequence, String command) {
        this(sequence, command, 0);
    }

    @Override
    public String toString() {
        return "ClientRequest[sequence=" + sequence + ", command=" + command + (floor == 0 ? "" : ", floor=" + floor)
                + "]";
    }
}
