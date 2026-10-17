package chronos.core;

/** Read-only view of logical time; observers cannot set the scheduler's clock. */
public interface SimulationClock {
    SimTime now();
}
