package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.simulation.SplitMix64;
import java.util.List;
import java.util.stream.Collectors;

/**
 * Renders traces as stable text (schema {@value #SCHEMA}); presentation stays out of
 * the event records. Schema 2 (ADR-0007) added drop reasons, seeded conditions, and
 * the draw count. Schema 3 (ADR-0008) adds TIMER, NOTE, and CRASH lines and a footer
 * that names its stop rule. Schema 4 (ADR-0009) adds RECOVER, PARTITION, HEAL, and
 * INPUT lines, the {@code partitioned} drop reason, and input/fault footer counts.
 * Since ADR-0024 a CLOCK line, since ADR-0029 a header field {@code drift=D}, and since
 * ADR-0034 a header field {@code bandwidth=B}, appear only in runs that use them, so the
 * schema stays 4.
 */
public final class TraceFormat {
    /** Version of the format below; change it whenever the format changes. */
    public static final String SCHEMA = "chronos-trace/4";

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
            case TraceEvent.Recovered(SimTime time, NodeId node) -> "t=" + time.ticks() + " RECOVER " + node;
            case TraceEvent.Partitioned(SimTime time, List<NodeId> side, List<NodeId> rest) ->
                    "t=" + time.ticks() + " PARTITION " + names(side) + " | " + names(rest);
            case TraceEvent.Healed(SimTime time) -> "t=" + time.ticks() + " HEAL";
            case TraceEvent.ClockChanged(SimTime time, NodeId node, int rate) ->
                    "t=" + time.ticks() + " CLOCK " + node + " rate=" + rate;
            case TraceEvent.Input(SimTime time, NodeId node, MessageBody input, boolean delivered) ->
                    "t=" + time.ticks() + " INPUT " + node + " " + input + (delivered ? "" : " node-down");
        };
    }

    private static String names(List<NodeId> nodes) {
        return nodes.stream().map(NodeId::toString).collect(Collectors.joining(","));
    }

    /** First line of a run: schema, scenario, topology size, generator, and conditions. */
    public static String header(String scenario, Topology topology, NetworkConditions conditions) {
        return "# " + SCHEMA + " scenario=" + scenario + " nodes=" + topology.nodes().size()
                + " links=" + topology.links().size() + " rng=" + SplitMix64.IDENTITY
                + " seed=" + conditions.seed() + " jitter=" + conditions.maxJitterTicks()
                + " loss=" + conditions.lossPerMille()
                + (conditions.maxDriftPerMille() > 0 ? " drift=" + conditions.maxDriftPerMille() : "")
                + (conditions.bandwidth() > 0 ? " bandwidth=" + conditions.bandwidth() : "");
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
        long inputs = 0;
        long faults = 0;
        for (TraceEvent event : network.trace()) {
            switch (event) {
                case TraceEvent.Sent _ -> sent++;
                case TraceEvent.Delivered _ -> delivered++;
                case TraceEvent.Dropped _ -> dropped++;
                case TraceEvent.TimerFired _ -> timers++;
                case TraceEvent.Observed _ -> notes++;
                case TraceEvent.Input _ -> inputs++;
                case TraceEvent.FaultEvent _ -> faults++;
            }
        }
        return "# " + stop + " t=" + network.now().ticks() + " events=" + events + " sent=" + sent
                + " delivered=" + delivered + " dropped=" + dropped + " timers=" + timers
                + " notes=" + notes + " inputs=" + inputs + " faults=" + faults + " draws=" + network.draws();
    }

    private static String line(SimTime time, String kind, Message message) {
        return "t=" + time.ticks() + " " + kind + " #" + message.id() + " "
                + message.source() + "->" + message.destination() + " " + message.body();
    }
}
