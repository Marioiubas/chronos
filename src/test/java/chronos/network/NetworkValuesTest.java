package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class NetworkValuesTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);

    private record Note(String text) implements MessageBody {}

    public static List<TestCase> cases() {
        var suite = new NetworkValuesTest();
        return List.of(
                new TestCase("NetworkValuesTest.messageRejectsInvalidFields", suite::messageRejectsInvalidFields),
                new TestCase("NetworkValuesTest.linkRejectsSelfLoopAndNonPositiveLatency", suite::linkRejectsSelfLoopAndNonPositiveLatency),
                new TestCase("NetworkValuesTest.bidirectionalCreatesOneLinkEachWay", suite::bidirectionalCreatesOneLinkEachWay),
                new TestCase("NetworkValuesTest.conditionsValidateRangesAndReportFixed", suite::conditionsValidateRangesAndReportFixed)
        );
    }

    private void conditionsValidateRangesAndReportFixed() {
        assertTrue(NetworkConditions.FIXED.isFixed());
        assertTrue(new NetworkConditions(99, 0, 0).isFixed());
        assertFalse(new NetworkConditions(0, 1, 0).isFixed());
        assertFalse(new NetworkConditions(0, 0, 1).isFixed());
        assertThrows(IllegalArgumentException.class, () -> new NetworkConditions(0, -1, 0));
        assertThrows(IllegalArgumentException.class, () -> new NetworkConditions(0, Long.MAX_VALUE, 0));
        assertThrows(IllegalArgumentException.class, () -> new NetworkConditions(0, 0, -1));
        assertThrows(IllegalArgumentException.class, () -> new NetworkConditions(0, 0, 1001));
    }

    private void messageRejectsInvalidFields() {
        var body = new Note("x");
        assertEquals(1, new Message(1, N1, N2, SimTime.ZERO, body).id());
        assertThrows(IllegalArgumentException.class, () -> new Message(0, N1, N2, SimTime.ZERO, body));
        assertThrows(NullPointerException.class, () -> new Message(1, null, N2, SimTime.ZERO, body));
        assertThrows(NullPointerException.class, () -> new Message(1, N1, null, SimTime.ZERO, body));
        assertThrows(NullPointerException.class, () -> new Message(1, N1, N2, null, body));
        assertThrows(NullPointerException.class, () -> new Message(1, N1, N2, SimTime.ZERO, null));
        assertThrows(IllegalArgumentException.class, () -> new Message(1, N1, N1, SimTime.ZERO, body));
    }

    private void linkRejectsSelfLoopAndNonPositiveLatency() {
        assertEquals(3, new Link(N1, N2, 3).latencyTicks());
        assertThrows(IllegalArgumentException.class, () -> new Link(N1, N1, 1));
        assertThrows(IllegalArgumentException.class, () -> new Link(N1, N2, 0));
        assertThrows(IllegalArgumentException.class, () -> new Link(N1, N2, -1));
        assertThrows(NullPointerException.class, () -> new Link(null, N2, 1));
        assertThrows(NullPointerException.class, () -> new Link(N1, null, 1));
    }

    private void bidirectionalCreatesOneLinkEachWay() {
        assertEquals(List.of(new Link(N1, N2, 4), new Link(N2, N1, 4)), Link.bidirectional(N1, N2, 4));
    }
}
