package chronos.simulation;

import chronos.core.SimulationClock;

/** An action executed synchronously by the scheduler. Keep it deterministic. */
@FunctionalInterface
public interface SimulationAction {
    void execute(SimulationClock clock);
}
