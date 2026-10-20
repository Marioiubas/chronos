package chronos.consensus;

import java.util.Objects;

/** One replicated log entry: the term in which a leader created it and an opaque command. */
public record LogEntry(long term, String command) {
    public LogEntry {
        if (term < 1) {
            throw new IllegalArgumentException("Log entries are created in terms >= 1");
        }
        Objects.requireNonNull(command, "command");
    }
}
