package chronos.consensus;

import java.util.Objects;

/**
 * One replicated log entry: the term in which a leader created it, an opaque command,
 * and the client request it came from, or null for scenario input and no-ops (ADR-0016).
 * An entry without a request prints exactly as before ADR-0016.
 */
public record LogEntry(long term, String command, RequestId request) {
    public LogEntry {
        if (term < 1) {
            throw new IllegalArgumentException("Log entries are created in terms >= 1");
        }
        Objects.requireNonNull(command, "command");
    }

    /** An entry without a client request. */
    public LogEntry(long term, String command) {
        this(term, command, null);
    }

    @Override
    public String toString() {
        return "LogEntry[term=" + term + ", command=" + command + (request == null ? "" : ", request=" + request) + "]";
    }
}
