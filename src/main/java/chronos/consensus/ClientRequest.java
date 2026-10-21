package chronos.consensus;

import chronos.network.MessageBody;
import java.util.Objects;

/**
 * A client asks a server to run {@code command} (ADR-0016). The client is the envelope's
 * source; {@code sequence} identifies the request among the client's own. Not a
 * {@link RaftMessage}: it carries no term.
 */
public record ClientRequest(long sequence, String command) implements MessageBody {
    public ClientRequest {
        if (sequence < 1) {
            throw new IllegalArgumentException("Sequence numbers start at 1");
        }
        Objects.requireNonNull(command, "command");
    }
}
