package chronos.simulation;

import java.util.ArrayList;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class SplitMix64Test {
    public static List<TestCase> cases() {
        var suite = new SplitMix64Test();
        return List.of(
                new TestCase("SplitMix64Test.matchesPublishedReferenceOutputs", suite::matchesPublishedReferenceOutputs),
                new TestCase("SplitMix64Test.boundedDrawsStayInRangeAndAreRoughlyUniform", suite::boundedDrawsStayInRangeAndAreRoughlyUniform),
                new TestCase("SplitMix64Test.rejectionSamplingRedrawsIncompleteBlocks", suite::rejectionSamplingRedrawsIncompleteBlocks),
                new TestCase("SplitMix64Test.keyedStreamsDependOnlyOnSeedAndKeys", suite::keyedStreamsDependOnlyOnSeedAndKeys),
                new TestCase("SplitMix64Test.countsEveryDraw", suite::countsEveryDraw)
        );
    }

    private void matchesPublishedReferenceOutputs() {
        // Reference SplitMix64 outputs (unsigned) for seed 1234567, and the first output for seed 0.
        var generator = new SplitMix64(1234567);
        for (String expected : List.of("6457827717110365317", "3203168211198807973",
                "9817491932198370423", "4593380528125082431", "16408922859458223821")) {
            assertEquals(Long.parseUnsignedLong(expected), generator.nextLong());
        }
        assertEquals(0xE220A8397B1DCDAFL, new SplitMix64(0).nextLong());
    }

    private void boundedDrawsStayInRangeAndAreRoughlyUniform() {
        var generator = new SplitMix64(7);
        long[] counts = new long[3];
        for (int i = 0; i < 30_000; i++) {
            long value = generator.nextLong(3);
            assertTrue(value >= 0 && value < 3);
            counts[(int) value]++;
        }
        for (long count : counts) {
            assertTrue(count > 9_500 && count < 10_500);
        }
        assertEquals(0, generator.nextLong(1));
        assertThrows(IllegalArgumentException.class, () -> generator.nextLong(0));
        assertThrows(IllegalArgumentException.class, () -> generator.nextLong(-5));
    }

    private void rejectionSamplingRedrawsIncompleteBlocks() {
        // For bound 2^62 + 1, the 63-bit range holds one complete block and one block that is
        // two values short, so about half of all raw draws must be rejected and redrawn.
        long bound = (1L << 62) + 1;
        var generator = new SplitMix64(99);
        for (int i = 0; i < 1_000; i++) {
            long value = generator.nextLong(bound);
            assertTrue(value >= 0 && value < bound);
        }
        assertTrue(generator.draws() > 1_500 && generator.draws() < 2_500);
    }

    private void keyedStreamsDependOnlyOnSeedAndKeys() {
        var first = firstDraws(SplitMix64.stream(42, 1, 2, 3));
        SplitMix64.stream(42, 9, 9).nextLong();
        assertEquals(first, firstDraws(SplitMix64.stream(42, 1, 2, 3)));
        assertFalse(first.equals(firstDraws(SplitMix64.stream(42, 1, 3, 2))));
        assertFalse(first.equals(firstDraws(SplitMix64.stream(43, 1, 2, 3))));
        assertEquals(firstDraws(new SplitMix64(42)), firstDraws(SplitMix64.stream(42)));
    }

    private void countsEveryDraw() {
        var generator = new SplitMix64(1);
        assertEquals(0, generator.draws());
        generator.nextLong();
        generator.nextLong(10);
        assertEquals(2, generator.draws());
    }

    private static List<Long> firstDraws(SplitMix64 generator) {
        var draws = new ArrayList<Long>();
        for (int i = 0; i < 4; i++) {
            draws.add(generator.nextLong());
        }
        return draws;
    }
}
