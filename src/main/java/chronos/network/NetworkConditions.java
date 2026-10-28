package chronos.network;

/**
 * Seeded variability (ADR-0007): extra latency drawn from {@code [0, maxJitterTicks]} and loss with
 * probability {@code lossPerMille / 1000} on every link, and since ADR-0029 a clock rate drawn once from
 * {@code [1000 - maxDriftPerMille, 1000 + maxDriftPerMille]} parts per thousand for each node the
 * network's owner names ({@link SimulatedNetwork#driftClocks}). {@link #FIXED} makes no generator draws,
 * so delivery uses the topology's latency and every clock reads true time.
 *
 * <p>Since ADR-0034 also a {@code bandwidth}, the same on every link and with no draws: a link carries that many
 * records per tick, so a message carrying {@code p} records ({@link MessageBody#payload()}) arrives
 * {@code floor(p / bandwidth)} ticks later than its latency and jitter alone would bring it; one carrying fewer
 * records than the bandwidth takes no extra tick. Links are not queues: each message's transmission starts when it
 * is sent. 0, the default, sets no limit.
 */
public record NetworkConditions(long seed, long maxJitterTicks, int lossPerMille, int maxDriftPerMille, int bandwidth) {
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
        if (bandwidth < 0) {
            throw new IllegalArgumentException("Bandwidth is 0 (no limit) or a number of records per tick, not "
                    + bandwidth);
        }
    }

    /** Conditions without a bandwidth, as before ADR-0034. */
    public NetworkConditions(long seed, long maxJitterTicks, int lossPerMille, int maxDriftPerMille) {
        this(seed, maxJitterTicks, lossPerMille, maxDriftPerMille, 0);
    }

    /** Conditions without clock drift, as before ADR-0029. */
    public NetworkConditions(long seed, long maxJitterTicks, int lossPerMille) {
        this(seed, maxJitterTicks, lossPerMille, 0);
    }

    /** The same conditions with every link carrying at most {@code records} per tick; 0 sets no limit (ADR-0034). */
    public NetworkConditions withBandwidth(int records) {
        return new NetworkConditions(seed, maxJitterTicks, lossPerMille, maxDriftPerMille, records);
    }

    /** True when no jitter or loss applies, so links make no draws; clock drift and bandwidth are not draws. */
    public boolean isFixed() {
        return maxJitterTicks == 0 && lossPerMille == 0;
    }

    /**
     * The ticks a message carrying {@code payload} records spends crossing a link beyond its latency (ADR-0034): one
     * for every full {@code bandwidth} records, so a message carrying fewer takes none; 0 without a bandwidth.
     */
    public long transmissionTicks(long payload) {
        if (payload < 0) {
            throw new IllegalArgumentException("A payload is a number of records, not " + payload);
        }
        return bandwidth == 0 ? 0 : payload / bandwidth;
    }
}
