package chronos.consensus;

import java.util.Locale;

/** How a server serves a client's read-only query (ADR-0018, ADR-0022, ADR-0024, ADR-0035). */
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
    FOLLOWER,
    /**
     * A lease read (Ongaro 2014, §6.4.1; ADR-0024): a leader that holds a lease and has committed an
     * entry of its term answers at once, without a round of heartbeats; otherwise it serves the query
     * as {@link #READ_INDEX}. Linearizable while no server's clock outruns the leader's by more than
     * the configured bound; arbitrarily stale if one does.
     */
    LEASE,
    /**
     * A serializable read (ADR-0035): the client's home server answers at once from its own state machine, whatever
     * its role, without asking anyone. Fast where the home is near and the leader far, and stale whenever the home has
     * not yet applied a write acknowledged before the read began. Ongaro (2014, p. 72): "A system that allowed stale
     * reads would only provide serializability, which is a weaker form of consistency."
     */
    SERIALIZABLE;

    /** {@code local}, {@code read-index}, {@code follower}, {@code lease}, or {@code serializable}. */
    public String label() {
        return name().toLowerCase(Locale.ROOT).replace('_', '-');
    }

    /**
     * True for the modes the monitor holds to linearizability, whose reads must never be stale: {@link #READ_INDEX},
     * {@link #FOLLOWER}, and {@link #LEASE} (a stale lease read is a violation whatever broke the bound, ADR-0024).
     * {@link #LOCAL} and {@link #SERIALIZABLE} reads may be stale by design.
     */
    public boolean linearizable() {
        return this != LOCAL && this != SERIALIZABLE;
    }

    /** True for the modes in which a client sends each read first to its home server (ADR-0022, ADR-0035). */
    public boolean readsAtHome() {
        return this == FOLLOWER || this == SERIALIZABLE;
    }

    /** The mode with this label. */
    public static ReadMode parse(String label) {
        for (ReadMode mode : values()) {
            if (mode.label().equals(label)) {
                return mode;
            }
        }
        throw new IllegalArgumentException("Expected local, read-index, follower, lease, or serializable but got "
                + label);
    }
}
