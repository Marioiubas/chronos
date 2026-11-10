package chronos.consensus;

import chronos.network.Observation;
import java.util.Objects;

/**
 * A server that answers before its writes are synced (ADR-0038, item 6) met a state Raft rules out and stopped for the
 * rest of the run, as a real server stops on a failed assertion. Two checks name such states: a server asked to
 * truncate an entry it knows to be committed ("Refusing to truncate committed entry") and a server that hears from a
 * second leader of its term ("Two leaders in term"); {@code reason} is the check's own message. Never observed under
 * the rule that a server persists before it answers, nor without a disk: there such a state is a bug, and the run
 * fails instead; so does every other failure, in every mode.
 */
public record Halted(String reason) implements Observation {
    public Halted {
        Objects.requireNonNull(reason, "reason");
    }
}
