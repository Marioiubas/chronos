package chronos.network;

/**
 * Seeded variability (ADR-0007): extra latency drawn from {@code [0, maxJitterTicks]} and loss with
 * probability {@code lossPerMille / 1000} on every link, and since ADR-0029 a clock rate drawn once from
 * {@code [1000 - maxDriftPerMille, 1000 + maxDriftPerMille]} parts per thousand for each node the
 * network's owner names ({@link SimulatedNetwork#driftClocks}). {@link #FIXED} makes no generator draws,
 * so delivery uses the topology's latency and every clock reads true time.
 */
public record NetworkConditions(long seed, long maxJitterTicks, int lossPerMille, int maxDriftPerMille) {
    public static final NetworkConditions FIXED = new NetworkConditions(0, 0, 0);
    /** The largest drift: a clock drawn at 1000 - 999 = 1 per thousand still runs (ADR-0029). */
    public static final int MAX_DRIFT = 999;

    public NetworkConditions {
        if (maxJitterTicks < 0 || maxJitterTicks == Long.MAX_VALUE) {
            throw new IllegalArgumentException("Jitter must be within 0..Long.MAX_VALUE - 1 ticks");
        }
        if (lossPerMille < 0 || lossPerMille > 1000) {
            throw new IllegalArgumentException("Loss must be within 0..1000 per mille");
        }
        if (maxDriftPerMille < 0 || maxDriftPerMille > MAX_DRIFT) {
            throw new IllegalArgumentException("Clock drift must be within 0.." + MAX_DRIFT + " per mille, not "
                    + maxDriftPerMille);
        }
    }

    /** Conditions without clock drift, as before ADR-0029. */
    public NetworkConditions(long seed, long maxJitterTicks, int lossPerMille) {
        this(seed, maxJitterTicks, lossPerMille, 0);
    }

    /** True when no jitter or loss applies, so links make no draws; clock drift is not a link's. */
    public boolean isFixed() {
        return maxJitterTicks == 0 && lossPerMille == 0;
    }
}
