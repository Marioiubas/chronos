package chronos.network;

/**
 * A typed fact a node reports about its own state through {@link NodeContext#observe}.
 * Implement it with records of immutable values whose {@code toString} is
 * deterministic; monitors pattern-match on the record type instead of parsing text.
 * Open, like {@link MessageBody}: consensus code adds its own observations.
 */
public interface Observation {}
