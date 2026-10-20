package chronos.experiment;

import java.util.Locale;

/**
 * The whole-number measurements of one run (ADR-0011): counts, or ticks of logical
 * time. Ticks are not seconds, and none of these is a performance benchmark.
 */
public enum Metric {
    /** Scheduler events processed. */
    EVENTS,
    /** Messages handed to the network. */
    SENT,
    /** Messages delivered to a node. */
    DELIVERED,
    /** Messages dropped (no link, lost, node down, or partitioned). */
    DROPPED,
    /** Tick of the first observed leader; missing when no leader was ever observed. */
    FIRST_LEADER_TICK,
    /** Terms in which a leader was observed. */
    LEADER_TERMS,
    /** Highest term any node reached. */
    FINAL_TERM,
    /** Client inputs handed to nodes, including to nodes that were down. */
    COMMANDS,
    /** Commands a non-leader refused. */
    REJECTED,
    /** Client commands a leader appended to its log (no-op entries excluded). */
    ACCEPTED,
    /** Distinct client entries applied by at least one node. */
    APPLIED,
    /** Accepted entries never applied anywhere, for example accepted by a cut-off leader. */
    ACCEPTED_NOT_APPLIED,
    /** 1 when every node ends with the same, fully applied log; otherwise 0. */
    CONVERGED,
    /** Invariant violations reported by both monitors; 0 in a correct run. */
    VIOLATIONS;

    /** The CSV column and plan name, for example {@code first_leader_tick}. */
    public String column() {
        return name().toLowerCase(Locale.ROOT);
    }

    /** The metric with this column name. */
    public static Metric parse(String column) {
        for (Metric metric : values()) {
            if (metric.column().equals(column)) {
                return metric;
            }
        }
        throw new IllegalArgumentException("Unknown metric " + column);
    }
}
