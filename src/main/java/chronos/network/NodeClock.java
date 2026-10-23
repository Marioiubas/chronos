package chronos.network;

/**
 * One node's clock (ADR-0024): a reading in the node's own ticks that advances at a rate in
 * parts per thousand of true time. At 1000 the reading is true time. A change of rate takes
 * effect from the tick it happens at; the reading never jumps.
 */
final class NodeClock {
    /** The exact rate: one of the node's ticks per true tick. */
    static final int EXACT = 1000;
    /** The fastest rate a clock may run at, four times true time. */
    static final int MAX_RATE = 4000;

    private long anchorTick;
    private long anchorReading;
    private int rate = EXACT;

    /** The reading at true tick {@code tick}, which must not precede the last change of rate. */
    long reading(long tick) {
        requireNotBefore(tick);
        return anchorReading + Math.multiplyExact(tick - anchorTick, (long) rate) / EXACT;
    }

    /** The first true tick, not before {@code now}, at which the reading has reached {@code due}. */
    long tickAt(long due, long now) {
        requireNotBefore(now);
        long ahead = Math.max(0, due - anchorReading);
        long ticks = Math.ceilDiv(Math.multiplyExact(ahead, (long) EXACT), rate);
        return Math.max(now, Math.addExact(anchorTick, ticks));
    }

    int rate() {
        return rate;
    }

    /** From true tick {@code tick} on, the clock runs at {@code newRate}; the reading carries on from where it is. */
    void setRate(long tick, int newRate) {
        requireRate(newRate);
        anchorReading = reading(tick);
        anchorTick = tick;
        rate = newRate;
    }

    static void requireRate(int rate) {
        if (rate < 1 || rate > MAX_RATE) {
            throw new IllegalArgumentException("A clock rate must be 1 to " + MAX_RATE + " per thousand, not " + rate);
        }
    }

    private void requireNotBefore(long tick) {
        if (tick < anchorTick) {
            throw new IllegalArgumentException("Tick " + tick + " precedes the clock's last change at " + anchorTick);
        }
    }
}
