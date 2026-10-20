package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class TraceFormatTest {
    private record Note(String text) implements MessageBody {}

    public static List<TestCase> cases() {
        var suite = new TraceFormatTest();
        return List.of(
                new TestCase("TraceFormatTest.rendersEachEventKindOnOneLine", suite::rendersEachEventKindOnOneLine),
                new TestCase("TraceFormatTest.headerRecordsTopologyGeneratorAndConditions", suite::headerRecordsTopologyGeneratorAndConditions)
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
        assertEquals("chronos-trace/2", TraceFormat.SCHEMA);
    }

    private void headerRecordsTopologyGeneratorAndConditions() {
        var topology = Topology.fullMesh(3, 2);
        assertEquals("# chronos-trace/2 scenario=demo nodes=3 links=6 rng=splitmix64 seed=42 jitter=3 loss=150",
                TraceFormat.header("demo", topology, new NetworkConditions(42, 3, 150)));
    }
}
