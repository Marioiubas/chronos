package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/** A client heard that its command was applied, after {@code attempts} requests (ADR-0016). */
public record CommandCompleted(String command, int attempts) implements Observation {
    public CommandCompleted {
        Objects.requireNonNull(command, "command");
        if (attempts < 1) {
            throw new IllegalArgumentException("A completed command took at least one request");
        }
    }
}
