package chronos.core;

import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class SimTimeTest {
    public static List<TestCase> cases() {
        var suite = new SimTimeTest();
        return List.of(
                new TestCase("SimTimeTest.rejectsNegativeTime", suite::rejectsNegativeTime),
                new TestCase("SimTimeTest.comparesFullRangeWithoutOverflow", suite::comparesFullRangeWithoutOverflow),
                new TestCase("SimTimeTest.plusAddsNonNegativeDeltas", suite::plusAddsNonNegativeDeltas),
                new TestCase("SimTimeTest.plusRejectsNegativeDeltaAndOverflow", suite::plusRejectsNegativeDeltaAndOverflow)
        );
    }

    private void plusAddsNonNegativeDeltas() {
        assertEquals(new SimTime(7), new SimTime(3).plus(4));
        assertEquals(new SimTime(3), new SimTime(3).plus(0));
    }

    private void plusRejectsNegativeDeltaAndOverflow() {
        assertThrows(IllegalArgumentException.class, () -> new SimTime(3).plus(-1));
        assertThrows(ArithmeticException.class, () -> new SimTime(Long.MAX_VALUE).plus(1));
    }

    private void rejectsNegativeTime() {
        assertThrows(IllegalArgumentException.class, () -> new SimTime(-1));
    }

    private void comparesFullRangeWithoutOverflow() {
        assertTrue(SimTime.ZERO.compareTo(new SimTime(Long.MAX_VALUE)) < 0);
        assertTrue(new SimTime(Long.MAX_VALUE).compareTo(SimTime.ZERO) > 0);
        assertEquals(0, new SimTime(4).compareTo(new SimTime(4)));
    }
}
