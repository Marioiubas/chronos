package chronos.network;

/**
 * Payload carried by a {@link Message}. Implement it with records of immutable
 * values: bodies are shared between sender, trace, and receiver, and their
 * {@code toString} appears in traces, so it must be deterministic.
 *
 * <p>Deliberately open (not sealed): tests and later consensus code add payloads.
 */
public interface MessageBody {
    /**
     * The records of replicated state this message carries, which a link's bandwidth limits (ADR-0034): for
     * example a log entry, or a key of a snapshot's state. A message of headers alone carries none, the default.
     */
    default long payload() {
        return 0;
    }
}
