package chronos.core;

import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class SimTimeTest {
    public static List<TestCase> cases() {
        var suite = new SimTimeTest();
        return List.of(
                new TestCase("SimTimeTest.rejectsNegativeTime", suite::rejectsNegativeTime),
                new TestCase("SimTimeTest.comparesFullRangeWithoutOverflow", suite::comparesFullRangeWithoutOverflow)
        );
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
