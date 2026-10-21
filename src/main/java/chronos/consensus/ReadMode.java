package chronos.consensus;

import java.util.Locale;

/** How a leader serves a client's read-only query (ADR-0018). */
public enum ReadMode {
    /** At once from the leader's own state machine: fast, and stale if the leader was superseded unknowingly. */
    LOCAL,
    /**
     * Ongaro's ReadIndex (2014, §6.4): after a commit in its own term, the leader confirms by a
     * round of heartbeats that a majority still follows it, then answers. Linearizable.
     */
    READ_INDEX;

    /** {@code local} or {@code read-index}. */
    public String label() {
        return name().toLowerCase(Locale.ROOT).replace('_', '-');
    }

    /** The mode with this label. */
    public static ReadMode parse(String label) {
        for (ReadMode mode : values()) {
            if (mode.label().equals(label)) {
                return mode;
            }
        }
        throw new IllegalArgumentException("Expected local or read-index but got " + label);
    }
}
