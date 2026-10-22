package chronos.consensus;

import java.util.Locale;

/** How a server serves a client's read-only query (ADR-0018, ADR-0022). */
public enum ReadMode {
    /** At once from the leader's own state machine: fast, and stale if the leader was superseded unknowingly. */
    LOCAL,
    /**
     * Ongaro's ReadIndex (2014, §6.4): after a commit in its own term, the leader confirms by a
     * round of heartbeats that a majority still follows it, then answers. Linearizable.
     */
    READ_INDEX,
    /**
     * A follower read (Ongaro 2014, §6.4; ADR-0022): a follower asks its leader for a read index,
     * which the leader confirms as for {@link #READ_INDEX}, then answers from its own state
     * machine once it has applied that index. A leader serves it as {@link #READ_INDEX}.
     * Linearizable.
     */
    FOLLOWER;

    /** {@code local}, {@code read-index}, or {@code follower}. */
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
        throw new IllegalArgumentException("Expected local, read-index, or follower but got " + label);
    }
}
