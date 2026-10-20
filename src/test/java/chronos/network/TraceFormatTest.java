package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class TraceFormatTest {
    private record Note(String text) implements MessageBody {}

    private record Mood(String value) implements Observation {}

    public static List<TestCase> cases() {
        var suite = new TraceFormatTest();
        return List.of(
                new TestCase("TraceFormatTest.rendersEachEventKindOnOneLine", suite::rendersEachEventKindOnOneLine),
                new TestCase("TraceFormatTest.headerRecordsTopologyGeneratorAndConditions", suite::headerRecordsTopologyGeneratorAndConditions),
                new TestCase("TraceFormatTest.footerNamesStopRuleAndCountsEachKind", suite::footerNamesStopRuleAndCountsEachKind)
        );
    }

    private void rendersEachEventKindOnOneLine() {
        var message = new Message(7, new NodeId(3), new NodeId(5), new SimTime(4), new Note("hi"));
        assertEquals("t=4 SENT #7 n3->n5 Note[text=hi]",
                TraceFormat.line(new TraceEvent.Sent(new SimTime(4), message)));
        assertEquals("t=6 DELIVERED #7 n3->n5 Note[text=hi]",
                TraceFormat.line(new TraceEvent.Delivered(new SimTime(6), message)));
        assertEquals("t=4 DROPPED #7 n3->n5 Note[text=hi] no-link",
                TraceFormat.line(new TraceEvent.Dropped(new SimTime(4), message, DropReason.NO_LINK)));
        assertEquals("t=4 DROPPED #7 n3->n5 Note[text=hi] lost",
                TraceFormat.line(new TraceEvent.Dropped(new SimTime(4), message, DropReason.LOST)));
        assertEquals("t=6 DROPPED #7 n3->n5 Note[text=hi] node-down",
                TraceFormat.line(new TraceEvent.Dropped(new SimTime(6), message, DropReason.NODE_DOWN)));
        assertEquals("t=9 TIMER n2 election",
                TraceFormat.line(new TraceEvent.TimerFired(new SimTime(9), new NodeId(2), "election")));
        assertEquals("t=9 NOTE n2 Mood[value=calm]",
                TraceFormat.line(new TraceEvent.Observed(new SimTime(9), new NodeId(2), new Mood("calm"))));
        assertEquals("t=11 CRASH n4", TraceFormat.line(new TraceEvent.Crashed(new SimTime(11), new NodeId(4))));
        assertEquals("chronos-trace/3", TraceFormat.SCHEMA);
    }

    private void headerRecordsTopologyGeneratorAndConditions() {
        var topology = Topology.fullMesh(3, 2);
        assertEquals("# chronos-trace/3 scenario=demo nodes=3 links=6 rng=splitmix64 seed=42 jitter=3 loss=150",
                TraceFormat.header("demo", topology, new NetworkConditions(42, 3, 150)));
    }

    private void footerNamesStopRuleAndCountsEachKind() {
        var topology = Topology.of(List.of(new NodeId(1), new NodeId(2)), List.of());
        var network = new SimulatedNetwork(topology, id -> new NodeBehavior() {
            @Override
            public void onStart(NodeContext context) {
                if (context.self().number() == 1) {
                    context.send(new NodeId(2), new Note("x"));
                    context.observe(new Mood("started"));
                    context.startTimer("tick", 2);
                }
            }

            @Override
            public void onMessage(NodeContext context, Message message) {}
        });
        network.start();
        network.scheduleCrash(new SimTime(5), new NodeId(2));
        long events = network.runUntil(new SimTime(10), 100);
        assertEquals("# horizon t=10 events=4 sent=1 delivered=0 dropped=1 timers=1 notes=1 crashes=1 draws=0",
                TraceFormat.footer(network, "horizon", events));
    }
}
