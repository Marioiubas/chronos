/**
 * Headless laboratory model (ADR-0010): a single-writer {@link chronos.visualization.LabSession}
 * over a Raft cluster, replayable {@link chronos.visualization.LabScript}s, and the immutable
 * {@link chronos.visualization.ClusterView} read model. No UI toolkit, threads, or I/O;
 * the Swing shell in {@code chronos.ui} sees only these types.
 */
package chronos.visualization;
