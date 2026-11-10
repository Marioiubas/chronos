package chronos.consensus;

import chronos.core.NodeId;
import chronos.testing.TestSupport.TestCase;
import java.util.List;
import java.util.Map;
import java.util.function.UnaryOperator;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0038: a disk whose writes take a few ticks to sync, a crash that loses (or tears) the writes not yet synced, the
 * rule that a server persists before it answers, and what breaks without it. The {@link Disk} itself, and the
 * configuration that asks for one.
 */
public final class DiskTest {
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);

    public static List<TestCase> cases() {
        var suite = new DiskTest();
        return List.of(
                new TestCase("DiskTest.theDiskReplaysItsWritesAndRefusesAnUnwrittenChange", suite::theDiskReplaysItsWritesAndRefusesAnUnwrittenChange),
                new TestCase("DiskTest.aDiskNeedsADelayForItsOptions", suite::aDiskNeedsADelayForItsOptions)
        );
    }

    private void theDiskReplaysItsWritesAndRefusesAnUnwrittenChange() {
        var a = new LogEntry(1, "a");
        var b = new LogEntry(1, "b");
        var c = new LogEntry(2, "c");
        var disk = new Disk(new Disk.Image(0, null, null, List.of()));
        assertTrue(disk.write(new Disk.TermAndVote(1, N2)));
        assertFalse(disk.write(new Disk.Append(a))); // only the first write since a sync starts one
        disk.write(new Disk.Append(b));
        disk.write(new Disk.Truncate(2));
        disk.write(new Disk.TermAndVote(2, null));
        disk.write(new Disk.Append(c));
        assertEquals(6, disk.pending());
        // A change made without a write fails the sync, explicitly.
        var wrong = new Disk.Image(2, null, null, List.of(a, b));
        assertThrows(IllegalStateException.class, () -> disk.sync(wrong));
        var right = new Disk.Image(2, null, null, List.of(a, c));
        disk.sync(right);
        assertFalse(disk.dirty());
        assertEquals(right, disk.synced());
        // A snapshot of a prefix the log holds keeps the entries after it; one the log contradicts drops the log.
        var snapshotA = Snapshot.of(1, 1, Map.of("a", "1"), Map.of(), 1);
        disk.write(new Disk.Install(snapshotA));
        assertEquals(new Disk.Image(2, null, snapshotA, List.of(c)), disk.synced().after(List.of(new Disk.Install(snapshotA))));
        var snapshotOther = Snapshot.of(2, 3, Map.of(), Map.of(), 0);
        assertEquals(new Disk.Image(2, null, snapshotOther, List.of()),
                disk.synced().after(List.of(new Disk.Install(snapshotOther))));
        // A crash keeping no unsynced write leaves the synced state; keeping one leaves that write applied.
        assertEquals(right, disk.restore(0));
        disk.write(new Disk.Append(new LogEntry(2, "d")));
        disk.write(new Disk.TermAndVote(3, N3));
        assertEquals(new Disk.Image(2, null, null, List.of(a, c, new LogEntry(2, "d"))), disk.restore(1));
        assertThrows(IllegalArgumentException.class, () -> disk.restore(1));
    }

    private void aDiskNeedsADelayForItsOptions() {
        var plain = new RaftConfig(20, 40, 8);
        assertThrows(IllegalArgumentException.class, () -> plain.withPersistLater(true));
        assertThrows(IllegalArgumentException.class, () -> plain.withTornWrites(true));
        assertThrows(IllegalArgumentException.class, () -> plain.withDiskDelay(-1));
        var disk = plain.withDiskDelay(4).withPersistLater(true).withTornWrites(true);
        assertEquals(4, disk.diskDelay());
        assertThrows(IllegalArgumentException.class, () -> disk.withDiskDelay(0));
        assertEquals(plain, plain.withDiskDelay(0));
        // Every one of the thirteen withers keeps the disk, its rule, and its tears (plan audit M3), and given a
        // field's own value returns the same configuration, so no wither drops any other field either.
        var full = disk.withPreVote(true);
        var withers = List.<UnaryOperator<RaftConfig>>of(
                config -> config.withPreVote(false), config -> config.withCheckQuorum(true),
                config -> config.withSnapshotThreshold(5), config -> config.withVoteLease(true),
                config -> config.withSessionTimeout(60), config -> config.withLeaseBound(1100),
                config -> config.withBatchReads(true), config -> config.withMaxSessions(2),
                config -> config.withSnapshotChunk(3), config -> config.withSnapshotAnchor(true));
        for (UnaryOperator<RaftConfig> wither : withers) {
            RaftConfig changed = wither.apply(full);
            assertEquals(List.of(4, true, true), disk(changed));
        }
        assertEquals(List.of(5, true, true), disk(full.withDiskDelay(5)));
        assertEquals(List.of(4, false, true), disk(full.withPersistLater(false)));
        assertEquals(List.of(4, true, false), disk(full.withTornWrites(false)));
        var identities = List.<UnaryOperator<RaftConfig>>of(
                config -> config.withPreVote(config.preVote()), config -> config.withCheckQuorum(config.checkQuorum()),
                config -> config.withSnapshotThreshold(config.snapshotThreshold()),
                config -> config.withVoteLease(config.voteLease()),
                config -> config.withSessionTimeout(config.sessionTimeout()),
                config -> config.withLeaseBound(config.leaseBound()), config -> config.withBatchReads(config.batchReads()),
                config -> config.withMaxSessions(config.maxSessions()),
                config -> config.withSnapshotChunk(config.snapshotChunk()),
                config -> config.withSnapshotAnchor(config.snapshotAnchor()),
                config -> config.withDiskDelay(config.diskDelay()),
                config -> config.withPersistLater(config.persistLater()),
                config -> config.withTornWrites(config.tornWrites()));
        assertEquals(13, identities.size());
        var every = full.withCheckQuorum(true).withSnapshotThreshold(5).withVoteLease(true).withSessionTimeout(60)
                .withLeaseBound(1100).withBatchReads(true).withMaxSessions(2).withSnapshotChunk(3).withSnapshotAnchor(true);
        for (RaftConfig config : List.of(full, every)) {
            for (UnaryOperator<RaftConfig> identity : identities) {
                assertEquals(config, identity.apply(config));
            }
        }
    }

    /** The disk's three fields of {@code config}: its delay, whether it answers early, and whether crashes tear. */
    private static List<Object> disk(RaftConfig config) {
        return List.of(config.diskDelay(), config.persistLater(), config.tornWrites());
    }
}
