package chronos.simulation;

/**
 * SplitMix64 pseudo-random stream (Steele, Lea, and Flood, 2014), written out here so
 * its output depends only on this source and never on the JDK version (ADR-0007).
 * Not cryptographic and not thread-safe. One instance is one stream; derive
 * independent streams with {@link #stream(long, long...)}.
 */
public final class SplitMix64 {
    /** Generator identity recorded in trace headers. */
    public static final String IDENTITY = "splitmix64";
    private static final long GOLDEN_GAMMA = 0x9E3779B97F4A7C15L;

    private long state;
    private long draws;

    public SplitMix64(long seed) {
        this.state = seed;
    }

    /**
     * The stream for a seed and an ordered list of keys, such as a domain and a link's
     * endpoints. Different keys give unrelated streams, and the result does not depend
     * on which other streams exist or were created first.
     */
    public static SplitMix64 stream(long seed, long... keys) {
        long derived = seed;
        for (long key : keys) {
            derived = mix(derived ^ mix(key + GOLDEN_GAMMA));
        }
        return new SplitMix64(derived);
    }

    /** The next 64 pseudo-random bits. */
    public long nextLong() {
        draws++;
        state += GOLDEN_GAMMA;
        return mix(state);
    }

    /** A uniform value in {@code [0, bound)}; rejection sampling avoids modulo bias. */
    public long nextLong(long bound) {
        if (bound <= 0) {
            throw new IllegalArgumentException("Bound must be positive");
        }
        while (true) {
            long bits = nextLong() >>> 1;
            long value = bits % bound;
            // bits - value starts a block of `bound` consecutive values. If that block runs
            // past Long.MAX_VALUE (the sum overflows) it is incomplete, so draw again.
            if (bits - value + (bound - 1) >= 0) {
                return value;
            }
        }
    }

    /** Number of 64-bit draws taken from this stream so far, including rejected ones. */
    public long draws() {
        return draws;
    }

    private static long mix(long z) {
        z = (z ^ (z >>> 30)) * 0xBF58476D1CE4E5B9L;
        z = (z ^ (z >>> 27)) * 0x94D049BB133111EBL;
        return z ^ (z >>> 31);
    }
}
