package chronos.network;

/**
 * Seeded variability applied to every link (ADR-0007): extra latency drawn from
 * {@code [0, maxJitterTicks]} and loss with probability {@code lossPerMille / 1000}.
 * {@link #FIXED} makes no generator draws, so delivery uses the topology's latency.
 */
public record NetworkConditions(long seed, long maxJitterTicks, int lossPerMille) {
    public static final NetworkConditions FIXED = new NetworkConditions(0, 0, 0);

    public NetworkConditions {
        if (maxJitterTicks < 0 || maxJitterTicks == Long.MAX_VALUE) {
            throw new IllegalArgumentException("Jitter must be within 0..Long.MAX_VALUE - 1 ticks");
        }
        if (lossPerMille < 0 || lossPerMille > 1000) {
            throw new IllegalArgumentException("Loss must be within 0..1000 per mille");
        }
    }

    /** True when no jitter or loss applies, so no draws are needed and the seed is unused. */
    public boolean isFixed() {
        return maxJitterTicks == 0 && lossPerMille == 0;
    }
}
