package chronos.app;

import chronos.core.NodeId;
import chronos.network.Link;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.NodeBehavior;
import chronos.network.NodeContext;
import chronos.network.SimulatedNetwork;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import chronos.network.TraceFormat;
import java.util.ArrayList;
import java.util.List;

/** v0.2 demonstration: n1 floods one rumor across a fixed five-node topology. */
public final class FloodScenario {
    public static final String NAME = "flood-once";
    static final NodeId ORIGIN = new NodeId(1);
    private static final long EVENT_BUDGET = 100;

    private FloodScenario() {}

    /** Five nodes and twelve directed links; n1-n4, n1-n5, n2-n5, and n3-n4 are not linked. */
    public static Topology topology() {
        var n1 = new NodeId(1);
        var n2 = new NodeId(2);
        var n3 = new NodeId(3);
        var n4 = new NodeId(4);
        var n5 = new NodeId(5);
        var links = new ArrayList<Link>();
        links.addAll(Link.bidirectional(n1, n2, 1));
        links.addAll(Link.bidirectional(n1, n3, 4));
        links.addAll(Link.bidirectional(n2, n3, 2));
        links.addAll(Link.bidirectional(n2, n4, 3));
        links.addAll(Link.bidirectional(n3, n5, 1));
        links.addAll(Link.bidirectional(n4, n5, 2));
        return Topology.of(List.of(n1, n2, n3, n4, n5), links);
    }

    /** A network that has run the scenario until idle. */
    static SimulatedNetwork run() {
        var network = create();
        network.start();
        network.runUntilIdle(EVENT_BUDGET);
        return network;
    }

    /** Schema header, one line per trace event, and a summary footer. */
    public static List<String> render() {
        var network = create();
        network.start();
        long events = network.runUntilIdle(EVENT_BUDGET);
        var topology = network.topology();
        var lines = new ArrayList<String>();
        lines.add("# " + TraceFormat.SCHEMA + " scenario=" + NAME + " nodes=" + topology.nodes().size()
                + " links=" + topology.links().size());
        long sent = 0;
        long delivered = 0;
        long dropped = 0;
        for (TraceEvent event : network.trace()) {
            lines.add(TraceFormat.line(event));
            switch (event) {
                case TraceEvent.Sent _ -> sent++;
                case TraceEvent.Delivered _ -> delivered++;
                case TraceEvent.Dropped _ -> dropped++;
            }
        }
        lines.add("# idle t=" + network.now().ticks() + " events=" + events + " sent=" + sent
                + " delivered=" + delivered + " dropped=" + dropped);
        return List.copyOf(lines);
    }

    private static SimulatedNetwork create() {
        return new SimulatedNetwork(topology(), id -> new FloodOnce(id.equals(ORIGIN)));
    }

    /** Rumor payload; {@code hops} counts the links it has crossed. */
    record Rumor(String text, int hops) implements MessageBody {}

    /** Forwards the first rumor it hears to every neighbor except the sender; ignores repeats. */
    private static final class FloodOnce implements NodeBehavior {
        private final boolean origin;
        private boolean seen;

        private FloodOnce(boolean origin) {
            this.origin = origin;
        }

        @Override
        public void onStart(NodeContext context) {
            if (origin) {
                seen = true;
                for (NodeId neighbor : context.neighbors()) {
                    context.send(neighbor, new Rumor("hello", 1));
                }
            }
        }

        @Override
        public void onMessage(NodeContext context, Message message) {
            if (seen) {
                return;
            }
            if (!(message.body() instanceof Rumor rumor)) {
                throw new IllegalArgumentException("Unexpected message body " + message.body());
            }
            seen = true;
            for (NodeId neighbor : context.neighbors()) {
                if (!neighbor.equals(message.source())) {
                    context.send(neighbor, new Rumor(rumor.text(), rumor.hops() + 1));
                }
            }
        }
    }
}
