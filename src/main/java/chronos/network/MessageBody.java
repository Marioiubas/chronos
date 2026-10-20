package chronos.network;

/**
 * Payload carried by a {@link Message}. Implement it with records of immutable
 * values: bodies are shared between sender, trace, and receiver, and their
 * {@code toString} appears in traces, so it must be deterministic.
 *
 * <p>Deliberately open (not sealed): tests and later consensus code add payloads.
 */
public interface MessageBody {}
