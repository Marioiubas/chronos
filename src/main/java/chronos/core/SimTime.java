package chronos.core;

/** Immutable non-negative logical time. One tick has no physical duration yet. */
public record SimTime(long ticks) implements Comparable<SimTime> {
    public static final SimTime ZERO = new SimTime(0);

    public SimTime {
        if (ticks < 0) {
            throw new IllegalArgumentException("Simulation time must be non-negative");
        }
    }

    @Override
    public int compareTo(SimTime other) {
        return Long.compare(ticks, other.ticks);
    }
}
