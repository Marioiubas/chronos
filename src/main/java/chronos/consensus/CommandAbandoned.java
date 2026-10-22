package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/**
 * A client gave up on an operation: an at-most-once client on its command after a refusal or a
 * timeout (ADR-0016), or a client that stops after its session expired on any operation it had not
 * finished (ADR-0023).
 */
public record CommandAbandoned(String command) implements Observation {
    public CommandAbandoned {
        Objects.requireNonNull(command, "command");
    }
}
