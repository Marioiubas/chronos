package chronos.consensus;

import chronos.core.NodeId;
import java.util.Objects;

/**
 * How a {@link RaftClient} works (ADR-0022): its retry {@code mode} (ADR-0016), its
 * {@code readMode} (ADR-0018), the {@code home} server it sends each read to first, only for
 * {@link ReadMode#FOLLOWER} and, since ADR-0035, {@link ReadMode#SERIALIZABLE} reads, how many operations it keeps
 * outstanding ({@code window}), the
 * tick it starts at, and its retry {@code timeout} in ticks. With a {@code session} policy it
 * registers first and works in a registered session (ADR-0023); null keeps the implicit session of
 * a client that never registers.
 *
 * <p>With {@code fifo} (ADR-0028) its writes keep the order it issued them: each names the one
 * before it while that has no success, and a leader holds it back until it has that one. Only an
 * exactly-once client may ask for it, because only its retries keep their numbers.
 */
public record ClientPolicy(RaftClient.Mode mode, ReadMode readMode, NodeId home, int window, long start,
        long timeout, SessionPolicy session, boolean fifo) {
    public ClientPolicy {
        Objects.requireNonNull(mode, "mode");
        Objects.requireNonNull(readMode, "readMode");
        if (readMode.readsAtHome() != (home != null)) {
            throw new IllegalArgumentException("A client has a home server exactly when it reads at followers or"
                    + " serializably");
        }
        if (window < 1) {
            throw new IllegalArgumentException("A client keeps at least one operation outstanding, not " + window);
        }
        if (start < 1 || timeout < 1) {
            throw new IllegalArgumentException("Start and timeout are at least one tick");
        }
        if (fifo && mode != RaftClient.Mode.EXACTLY_ONCE) {
            throw new IllegalArgumentException("FIFO order needs retries that keep their numbers (ADR-0028), not "
                    + mode.label());
        }
    }

    /** A policy without FIFO order. */
    public ClientPolicy(RaftClient.Mode mode, ReadMode readMode, NodeId home, int window, long start, long timeout,
            SessionPolicy session) {
        this(mode, readMode, home, window, start, timeout, session, false);
    }

    /** A policy without registration. */
    public ClientPolicy(RaftClient.Mode mode, ReadMode readMode, NodeId home, int window, long start, long timeout) {
        this(mode, readMode, home, window, start, timeout, null);
    }

    /** One operation at a time, linearizable reads at the leader: a v1.5 client (ADR-0016). */
    public static ClientPolicy of(RaftClient.Mode mode, long start, long timeout) {
        return new ClientPolicy(mode, ReadMode.READ_INDEX, null, 1, start, timeout);
    }

    /**
     * The same policy reading at the leader in {@code mode}: {@link ReadMode#LOCAL}, {@link ReadMode#READ_INDEX}, or
     * {@link ReadMode#LEASE}.
     */
    public ClientPolicy withReads(ReadMode mode) {
        return new ClientPolicy(this.mode, mode, null, window, start, timeout, session, fifo);
    }

    /** The same policy with follower reads, each sent first to {@code server}. */
    public ClientPolicy readingAt(NodeId server) {
        return readingAt(server, ReadMode.FOLLOWER);
    }

    /**
     * The same policy reading in {@code reads}, a mode that reads at a home ({@link ReadMode#FOLLOWER} or
     * {@link ReadMode#SERIALIZABLE}), with each read sent first to {@code server} (ADR-0035).
     */
    public ClientPolicy readingAt(NodeId server, ReadMode reads) {
        return new ClientPolicy(mode, reads, Objects.requireNonNull(server, "server"), window, start, timeout, session,
                fifo);
    }

    /** The same policy with up to {@code operations} outstanding at once. */
    public ClientPolicy withWindow(int operations) {
        return new ClientPolicy(mode, readMode, home, operations, start, timeout, session, fifo);
    }

    /** The same policy registering and keeping its session as {@code policy} says; null never registers. */
    public ClientPolicy withSession(SessionPolicy policy) {
        return new ClientPolicy(mode, readMode, home, window, start, timeout, policy, fifo);
    }

    /** The same policy with FIFO order for its writes (ADR-0028), or without it. */
    public ClientPolicy withFifo(boolean ordered) {
        return new ClientPolicy(mode, readMode, home, window, start, timeout, session, ordered);
    }
}
