/**
 * Headless Java2D bar charts (ADR-0011). Self-contained: it knows nothing about Raft or
 * experiments, only {@link chronos.chart.ChartData}. No threads, I/O, wall time, or
 * randomness; the application writes the images to files.
 */
package chronos.chart;
