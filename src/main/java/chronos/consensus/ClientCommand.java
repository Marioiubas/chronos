package chronos.consensus;

import chronos.network.MessageBody;
import java.util.Objects;

/** A client's command, handed to a node as scenario input (ADR-0009); only a leader accepts it. */
public record ClientCommand(String command) implements MessageBody {
    public ClientCommand {
        Objects.requireNonNull(command, "command");
    }
}
