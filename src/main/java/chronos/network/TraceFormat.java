package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.simulation.SplitMix64;

/**
 * Renders traces as stable text (schema {@value #SCHEMA}); presentation stays out of
 * the event records. Schema 2 (ADR-0007) added drop reasons, seeded conditions, and
 * the draw count. Schema 3 (ADR-0008) adds TIMER, NOTE, and CRASH lines and a footer
 * that names its stop rule.
 */
public final class TraceFormat {
    /** Version of the format below; change it whenever the format changes. */
    public static final String SCHEMA = "chronos-trace/3";

    private TraceFormat() {}

    /** For example {@code t=3 DELIVERED #2 n1->n3 Note[text=hi]} or {@code t=9 TIMER n2 election}. */
    public static String line(TraceEvent event) {
        return switch (event) {
            case TraceEvent.Sent(SimTime time, Message message) -> line(time, "SENT", message);
            case TraceEvent.Delivered(SimTime time, Message message) -> line(time, "DELIVERED", message);
            case TraceEvent.Dropped(SimTime time, Message message, DropReason reason) ->
                    line(time, "DROPPED", message) + " " + reason.label();
            case TraceEvent.TimerFired(SimTime time, NodeId node, String timer) ->
                    "t=" + time.ticks() + " TIMER " + node + " " + timer;
            case TraceEvent.Observed(SimTime time, NodeId node, Observation observation) ->
                    "t=" + time.ticks() + " NOTE " + node + " " + observation;
            case TraceEvent.Crashed(SimTime time, NodeId node) -> "t=" + time.ticks() + " CRASH " + node;
        };
    }

    /** First line of a run: schema, scenario, topology size, generator, and conditions. */
    public static String header(String scenario, Topology topology, NetworkConditions conditions) {
        return "# " + SCHEMA + " scenario=" + scenario + " nodes=" + topology.nodes().size()
                + " links=" + topology.links().size() + " rng=" + SplitMix64.IDENTITY
                + " seed=" + conditions.seed() + " jitter=" + conditions.maxJitterTicks()
                + " loss=" + conditions.lossPerMille();
    }

    /**
     * Last line of a run: how it stopped ({@code idle} or {@code horizon}), the time,
     * scheduler events, per-kind counts, and generator draws.
     */
    public static String footer(SimulatedNetwork network, String stop, long events) {
        long sent = 0;
        long delivered = 0;
        long dropped = 0;
        long timers = 0;
        long notes = 0;
        long crashes = 0;
        for (TraceEvent event : network.trace()) {
            switch (event) {
                case TraceEvent.Sent _ -> sent++;
                case TraceEvent.Delivered _ -> delivered++;
                case TraceEvent.Dropped _ -> dropped++;
                case TraceEvent.TimerFired _ -> timers++;
                case TraceEvent.Observed _ -> notes++;
                case TraceEvent.Crashed _ -> crashes++;
            }
        }
        return "# " + stop + " t=" + network.now().ticks() + " events=" + events + " sent=" + sent
                + " delivered=" + delivered + " dropped=" + dropped + " timers=" + timers
                + " notes=" + notes + " crashes=" + crashes + " draws=" + network.draws();
    }

    private static String line(SimTime time, String kind, Message message) {
        return "t=" + time.ticks() + " " + kind + " #" + message.id() + " "
                + message.source() + "->" + message.destination() + " " + message.body();
    }
}
