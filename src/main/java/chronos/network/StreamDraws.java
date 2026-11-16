package chronos.network;

/**
 * The generator draws of a run by stream domain (ADR-0039): the link streams (loss, then jitter; ADR-0007), the node
 * streams of {@link NodeContext#draw} (election timeouts; ADR-0008), the clock streams of
 * {@link SimulatedNetwork#driftClocks} (ADR-0029), and the disk streams of {@link NodeContext#drawDisk} (torn writes;
 * ADR-0038). Every stream is {@code splitmix64} keyed by the seed, its domain, and its consumer.
 */
public record StreamDraws(long link, long node, long clock, long disk) {
    public StreamDraws {
        if (link < 0 || node < 0 || clock < 0 || disk < 0) {
            throw new IllegalArgumentException("Draws are counted from 0");
        }
    }

    /** Every draw, the trace footer's {@code draws=}. */
    public long total() {
        return Math.addExact(Math.addExact(link, node), Math.addExact(clock, disk));
    }
}
