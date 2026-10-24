package chronos.consensus;

import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0027: one probe round for many reads. The flag on {@link RaftConfig}, which every change of the
 * configuration keeps.
 */
public final class ReadBatchTest {
    public static List<TestCase> cases() {
        var suite = new ReadBatchTest();
        return List.of(
                new TestCase("ReadBatchTest.batchingIsAConfigurationFlagEveryChangeKeeps", suite::batchingIsAConfigurationFlagEveryChangeKeeps)
        );
    }

    /** T11: switching batching on keeps every other field, and every other change keeps batching. */
    private void batchingIsAConfigurationFlagEveryChangeKeeps() {
        var full = new RaftConfig(20, 40, 8, true, true, 16, true, 60, 1100);
        assertFalse(full.batchReads());
        var batching = full.withBatchReads(true);
        assertTrue(batching.batchReads());
        assertEquals(new RaftConfig(20, 40, 8, true, true, 16, true, 60, 1100, true), batching);
        assertEquals(full, batching.withBatchReads(false));
        assertEquals(20L, batching.electionTimeoutMin());
        assertEquals(40L, batching.electionTimeoutMax());
        assertEquals(8L, batching.heartbeatInterval());
        assertTrue(batching.preVote());
        assertTrue(batching.checkQuorum());
        assertEquals(16L, batching.snapshotThreshold());
        assertTrue(batching.voteLease());
        assertEquals(60L, batching.sessionTimeout());
        assertEquals(1100L, batching.leaseBound());

        // Every other change keeps it, on or off.
        for (boolean on : List.of(true, false)) {
            var config = new RaftConfig(20, 40, 8).withBatchReads(on);
            assertEquals(on, config.withPreVote(true).batchReads());
            assertEquals(on, config.withCheckQuorum(true).batchReads());
            assertEquals(on, config.withSnapshotThreshold(8).batchReads());
            assertEquals(on, config.withVoteLease(true).batchReads());
            assertEquals(on, config.withSessionTimeout(40).batchReads());
            assertEquals(on, config.withVoteLease(true).withLeaseBound(1000).batchReads());
        }

        // Every older constructor leaves it off.
        for (RaftConfig older : List.of(new RaftConfig(20, 40, 8), new RaftConfig(20, 40, 8, true, true),
                new RaftConfig(20, 40, 8, true, true, 16), new RaftConfig(20, 40, 8, true, true, 16, true),
                new RaftConfig(20, 40, 8, true, true, 16, true, 60), full)) {
            assertFalse(older.batchReads());
            assertTrue(older.withBatchReads(true).batchReads());
        }
    }
}
