package chronos.network;

import chronos.core.SimTime;

/** Renders trace events as stable one-line text; presentation stays out of the event records. */
public final class TraceFormat {
    /** Version of the line format below; change it whenever the format changes. */
    public static final String SCHEMA = "chronos-trace/1";

    private TraceFormat() {}

    /** For example {@code t=3 DELIVERED #2 n1->n3 Note[text=hi]}; drops end in {@code no-link}. */
    public static String line(TraceEvent event) {
        return switch (event) {
            case TraceEvent.Sent(SimTime time, Message message) -> line(time, "SENT", message);
            case TraceEvent.Delivered(SimTime time, Message message) -> line(time, "DELIVERED", message);
            case TraceEvent.Dropped(SimTime time, Message message) -> line(time, "DROPPED", message) + " no-link";
        };
    }

    private static String line(SimTime time, String kind, Message message) {
        return "t=" + time.ticks() + " " + kind + " #" + message.id() + " "
                + message.source() + "->" + message.destination() + " " + message.body();
    }
}
