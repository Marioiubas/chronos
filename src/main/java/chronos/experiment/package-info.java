/**
 * Experiments as data (ADR-0011): {@link chronos.experiment.ExperimentPlan}s of scenarios,
 * seeds, and network conditions, run by {@link chronos.experiment.ExperimentRunner} through
 * the {@link chronos.experiment.Scenario} interface, measured as whole-number
 * {@link chronos.experiment.Metric}s, and collected in deterministic
 * {@link chronos.experiment.ResultTable}s. No I/O, threads, wall time, or ambient randomness.
 */
package chronos.experiment;
