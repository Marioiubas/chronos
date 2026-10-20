package chronos.core;

import java.util.ArrayList;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class NodeIdTest {
    public static List<TestCase> cases() {
        var suite = new NodeIdTest();
        return List.of(
                new TestCase("NodeIdTest.rejectsNumbersBelowOne", suite::rejectsNumbersBelowOne),
                new TestCase("NodeIdTest.ordersNumericallyAndRendersShortName", suite::ordersNumericallyAndRendersShortName)
        );
    }

    private void rejectsNumbersBelowOne() {
        assertThrows(IllegalArgumentException.class, () -> new NodeId(0));
        assertThrows(IllegalArgumentException.class, () -> new NodeId(-1));
    }

    private void ordersNumericallyAndRendersShortName() {
        // Text order would put n10 before n2; node order must be numeric.
        var ids = new ArrayList<>(List.of(new NodeId(10), new NodeId(2), new NodeId(1)));
        ids.sort(null);
        assertEquals(List.of(new NodeId(1), new NodeId(2), new NodeId(10)), ids);
        assertEquals("n10", new NodeId(10).toString());
        assertEquals(new NodeId(3), new NodeId(3));
    }
}
