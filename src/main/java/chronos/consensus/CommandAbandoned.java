package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/** An at-most-once client gave up on its command after a refusal or a timeout (ADR-0016). */
public record CommandAbandoned(String command) implements Observation {
    public CommandAbandoned {
        Objects.requireNonNull(command, "command");
    }
}
