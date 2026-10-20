package chronos.network;

import chronos.core.SimTime;
import chronos.simulation.SplitMix64;

/**
 * Renders traces as stable text (schema {@value #SCHEMA}); presentation stays out of
 * the event records. Schema 2 (ADR-0007) adds drop reasons, seeded conditions in the
 * header, and the draw count in the footer.
 */
public final class TraceFormat {
    /** Version of the format below; change it whenever the format changes. */
    public static final String SCHEMA = "chronos-trace/2";

    private TraceFormat() {}

    /** For example {@code t=3 DELIVERED #2 n1->n3 Note[text=hi]}; drops end in their reason. */
    public static String line(TraceEvent event) {
        return switch (event) {
            case TraceEvent.Sent(SimTime time, Message message) -> line(time, "SENT", message);
            case TraceEvent.Delivered(SimTime time, Message message) -> line(time, "DELIVERED", message);
            case TraceEvent.Dropped(SimTime time, Message message, DropReason reason) ->
                    line(time, "DROPPED", message) + " " + reason.label();
        };
    }

    /** First line of a run: schema, scenario, topology size, generator, and conditions. */
    public static String header(String scenario, Topology topology, NetworkConditions conditions) {
        return "# " + SCHEMA + " scenario=" + scenario + " nodes=" + topology.nodes().size()
                + " links=" + topology.links().size() + " rng=" + SplitMix64.IDENTITY
                + " seed=" + conditions.seed() + " jitter=" + conditions.maxJitterTicks()
                + " loss=" + conditions.lossPerMille();
    }

    /** Last line of a run that went idle: time, scheduler events, outcomes, and draws. */
    public static String footer(SimulatedNetwork network, long events) {
        long sent = 0;
        long delivered = 0;
        long dropped = 0;
        for (TraceEvent event : network.trace()) {
            switch (event) {
                case TraceEvent.Sent _ -> sent++;
                case TraceEvent.Delivered _ -> delivered++;
                case TraceEvent.Dropped _ -> dropped++;
            }
        }
        return "# idle t=" + network.now().ticks() + " events=" + events + " sent=" + sent
                + " delivered=" + delivered + " dropped=" + dropped + " draws=" + network.draws();
    }

    private static String line(SimTime time, String kind, Message message) {
        return "t=" + time.ticks() + " " + kind + " #" + message.id() + " "
                + message.source() + "->" + message.destination() + " " + message.body();
    }
}
