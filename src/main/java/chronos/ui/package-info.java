/**
 * The Swing/AWT laboratory shell (ADR-0010). It sees only {@code chronos.core} values and
 * the {@code chronos.visualization} read model, reaches the session only through
 * {@link chronos.ui.LabController}, runs on the Event Dispatch Thread, and paces play
 * with a Swing timer. No threads, I/O, wall-clock reads, or randomness.
 */
package chronos.ui;
