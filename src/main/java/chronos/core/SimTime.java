package chronos.core;

/** Immutable non-negative logical time. One tick has no physical duration yet. */
public record SimTime(long ticks) implements Comparable<SimTime> {
    public static final SimTime ZERO = new SimTime(0);

    public SimTime {
        if (ticks < 0) {
            throw new IllegalArgumentException("Simulation time must be non-negative");
        }
    }

    /** This time advanced by a non-negative tick delta; overflow throws instead of wrapping. */
    public SimTime plus(long deltaTicks) {
        if (deltaTicks < 0) {
            throw new IllegalArgumentException("Tick delta must be non-negative");
        }
        return new SimTime(Math.addExact(ticks, deltaTicks));
    }

    @Override
    public int compareTo(SimTime other) {
        return Long.compare(ticks, other.ticks);
    }
}
