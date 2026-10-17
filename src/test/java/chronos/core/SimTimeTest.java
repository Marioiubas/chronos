package chronos.core;

import org.junit.jupiter.api.Test;
import static org.junit.jupiter.api.Assertions.*;

class SimTimeTest {
    @Test
    void rejectsNegativeTime() {
        assertThrows(IllegalArgumentException.class, () -> new SimTime(-1));
    }

    @Test
    void comparesFullRangeWithoutOverflow() {
        assertTrue(SimTime.ZERO.compareTo(new SimTime(Long.MAX_VALUE)) < 0);
        assertTrue(new SimTime(Long.MAX_VALUE).compareTo(SimTime.ZERO) > 0);
        assertEquals(0, new SimTime(4).compareTo(new SimTime(4)));
    }
}
