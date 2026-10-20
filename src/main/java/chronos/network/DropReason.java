package chronos.network;

/** Why a sent message was never delivered. */
public enum DropReason {
    /** No link joins the source to the destination. */
    NO_LINK("no-link"),
    /** The link's seeded loss draw discarded the message (ADR-0007). */
    LOST("lost"),
    /** The destination had crashed by delivery time (ADR-0008). */
    NODE_DOWN("node-down"),
    /** At delivery time a partition separated source and destination (ADR-0009). */
    PARTITIONED("partitioned");

    private final String label;

    DropReason(String label) {
        this.label = label;
    }

    /** Spelling used in trace lines. */
    public String label() {
        return label;
    }
}
