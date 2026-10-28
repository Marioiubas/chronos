package chronos.consensus;

import chronos.core.NodeId;
import chronos.testing.TestSupport.TestCase;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;
import static chronos.testing.TestSupport.*;

/** ADR-0034: a snapshot's records, its chunks, the chunk messages, and the monitor's final-state rule. */
public final class SnapshotPartsTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N6 = new NodeId(6);
    private static final NodeId N7 = new NodeId(7);

    public static List<TestCase> cases() {
        var suite = new SnapshotPartsTest();
        return List.of(
                new TestCase("SnapshotPartsTest.recordsCountKeysClientsAndRegisteredSessions",
                        suite::recordsCountKeysClientsAndRegisteredSessions),
                new TestCase("SnapshotPartsTest.slicesFollowTheRecordsOrderAndAppendBackToTheWhole",
                        suite::slicesFollowTheRecordsOrderAndAppendBackToTheWhole),
                new TestCase("SnapshotPartsTest.chunkMessagesPrintTheirPlaceAndCarryTheirRecords",
                        suite::chunkMessagesPrintTheirPlaceAndCarryTheirRecords),
                new TestCase("SnapshotPartsTest.serversThatAppliedTheSameIndexHoldTheSameState",
                        suite::serversThatAppliedTheSameIndexHoldTheSameState),
                new TestCase("SnapshotPartsTest.everyWitherKeepsTheChunkAndTheAnchor", suite::everyWitherKeepsTheChunkAndTheAnchor)
        );
    }

    /**
     * Index 12 of term 2: keys a, b, c; n6 with executed 1-3 and floor 1; n7 with only a floor; one registered session
     * named 9: 3 + 2 + 1 = 6 records.
     */
    private static Snapshot rich() {
        var registered = new TreeMap<Long, RegisteredSession>();
        registered.put(9L, new RegisteredSession(N7, 4, new TreeSet<>(List.of(1L)), 0, 0, 11));
        return Snapshot.of(12, 2, Map.of("a", "1", "b", "2", "c", "3"),
                Map.of(N6, new TreeSet<>(List.of(1L, 2L, 3L))), Map.of(N6, 1L, N7, 2L), registered, 10,
                Membership.of(List.of(N1, N2)), 0);
    }

    private void recordsCountKeysClientsAndRegisteredSessions() {
        // A client is one record whether it has executed numbers, a floor, or both: n6 and n7 are two.
        assertEquals(6, rich().records());
        assertEquals(0, Snapshot.of(1, 1, Map.of(), Map.of(), 0).records());
        // The catch-up demo's snapshot: four keys and n6's session.
        assertEquals(5, Snapshot.of(24, 1, Map.of("a", "21", "b", "22", "c", "23", "d", "20"),
                Map.of(N6, new TreeSet<>(List.of(1L, 2L))), 24).records());
        // A message carries its snapshot's records.
        assertEquals(6L, new RaftMessage.InstallSnapshot(2, rich()).payload());
    }

    private void slicesFollowTheRecordsOrderAndAppendBackToTheWhole() {
        Snapshot whole = rich();
        // Records 0-1: keys a and b.
        Snapshot first = whole.slice(0, 2);
        assertEquals(Map.of("a", "1", "b", "2"), first.values());
        assertTrue(first.sessions().isEmpty() && first.floors().isEmpty() && first.registered().isEmpty());
        // Records 2-4: the last key, then n6's session with its floor, then n7's floor: a client is one record.
        Snapshot middle = whole.slice(2, 5);
        assertEquals(Map.of("c", "3"), middle.values());
        assertEquals(Map.of(N6, new TreeSet<>(List.of(1L, 2L, 3L))), middle.sessions());
        assertEquals(Map.of(N6, 1L, N7, 2L), middle.floors());
        // Record 5: the registered session.
        Snapshot last = whole.slice(5, 6);
        assertEquals(List.of(9L), List.copyOf(last.registered().keySet()));
        // The header stays in every part.
        for (Snapshot part : List.of(first, middle, last)) {
            assertEquals(12L, part.index());
            assertEquals(2L, part.term());
            assertEquals(10L, part.executed());
            assertEquals(Membership.of(List.of(N1, N2)), part.membership());
        }
        assertEquals(List.of(2, 3, 1), List.of(first.records(), middle.records(), last.records()));
        assertEquals(whole, first.append(middle).append(last));
        assertEquals(whole, whole.slice(0, 6));
        assertEquals(0, whole.slice(3, 3).records());
        assertThrows(IllegalArgumentException.class, () -> whole.slice(-1, 2));
        assertThrows(IllegalArgumentException.class, () -> whole.slice(4, 3));
        assertThrows(IllegalArgumentException.class, () -> whole.slice(0, 7));
        // A part of another snapshot, or a record already held, is refused.
        assertThrows(IllegalArgumentException.class, () -> first.append(Snapshot.of(13, 2, Map.of("c", "3"), Map.of(), 10,
                Membership.of(List.of(N1, N2)))));
        assertThrows(IllegalArgumentException.class, () -> first.append(whole.slice(1, 3)));
        // The same index with another term is another snapshot too (Figure 5.3 names one by its last index and term).
        assertThrows(IllegalArgumentException.class, () -> first.append(Snapshot.of(12, 3, Map.of("z", "9"), Map.of(), 10,
                Membership.of(List.of(N1, N2)))));
    }

    private void chunkMessagesPrintTheirPlaceAndCarryTheirRecords() {
        Snapshot whole = Snapshot.of(6, 1, Map.of("a", "1", "b", "2", "c", "3"), Map.of(), 6);
        // A whole snapshot prints as before ADR-0034, and carries all its records.
        var once = new RaftMessage.InstallSnapshot(1, whole);
        assertEquals("InstallSnapshot[term=1, snapshot=Snapshot[index=6, term=1, values={a=1, b=2, c=3}, sessions={}, "
                + "executed=6]]", once.toString());
        assertEquals(new RaftMessage.InstallSnapshot(1, whole, 0, true), once);
        assertEquals(3L, once.payload());
        var chunk = new RaftMessage.InstallSnapshot(1, whole.slice(1, 3), 1, true);
        assertEquals("InstallSnapshot[term=1, snapshot=Snapshot[index=6, term=1, values={b=2, c=3}, sessions={}, "
                + "executed=6], offset=1, done=true]", chunk.toString());
        assertEquals(2L, chunk.payload());
        assertTrue(new RaftMessage.InstallSnapshot(1, whole.slice(0, 2), 0, false).toString()
                .endsWith(", offset=0, done=false]"));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.InstallSnapshot(1, whole, -1, true));
        // Entries are records; replies, votes, and the chunk's answer carry none.
        assertEquals(2L, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "a"), new LogEntry(1, "b")), 0)
                .payload());
        assertEquals(0L, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0).payload());
        assertEquals(0L, new RaftMessage.AppendReply(1, true, 2).payload());
        assertEquals(0L, new RaftMessage.VoteReply(1, true).payload());
        var reply = new RaftMessage.SnapshotReply(1, 6, 2);
        assertEquals("SnapshotReply[term=1, index=6, received=2]", reply.toString());
        assertEquals(0L, reply.payload());
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.SnapshotReply(1, 0, 0));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.SnapshotReply(1, 6, -1));
        assertThrows(IllegalArgumentException.class, () -> new RaftConfig(20, 40, 8).withSnapshotChunk(-1));
    }

    private void everyWitherKeepsTheChunkAndTheAnchor() {
        // A configuration method that rebuilt the record without the new components would silently turn them off.
        RaftConfig set = new RaftConfig(20, 40, 8).withSnapshotChunk(3).withSnapshotAnchor(true);
        assertEquals(0, new RaftConfig(20, 40, 8).snapshotChunk());
        assertFalse(new RaftConfig(20, 40, 8).snapshotAnchor());
        for (RaftConfig changed : List.of(set.withPreVote(true), set.withCheckQuorum(true), set.withSnapshotThreshold(5),
                set.withVoteLease(true), set.withSessionTimeout(60), set.withPreVote(true).withLeaseBound(1100),
                set.withBatchReads(true), set.withMaxSessions(2), set.withSnapshotChunk(3))) {
            assertEquals(3, changed.snapshotChunk());
            assertTrue(changed.snapshotAnchor());
        }
        assertTrue(set.withSnapshotChunk(5).snapshotAnchor());
        assertEquals(3, set.withSnapshotAnchor(false).snapshotChunk());
    }

    private void serversThatAppliedTheSameIndexHoldTheSameState() {
        // n1 and n2 applied through 5, n6 through 3: n6 is compared with nobody.
        var applied = new TreeMap<NodeId, Long>(Map.of(N1, 5L, N2, 5L, N6, 3L));
        var states = new TreeMap<NodeId, Map<String, String>>(Map.of(N1, Map.of("a", "1"), N2, Map.of("a", "1"),
                N6, Map.of()));
        assertEquals(List.of(), RaftInvariants.stateViolations(applied, states));
        states.put(N2, Map.of("a", "2"));
        assertEquals(List.of("n2 applied through index 5 like n1 but holds the state {a=2} where n1 holds {a=1}"),
                RaftInvariants.stateViolations(applied, states));
        assertThrows(IllegalArgumentException.class, () -> RaftInvariants.stateViolations(applied, Map.of(N1, Map.of())));
        // A server's state is its whole state machine: the same keys with a client's session missing are another state.
        var withSession = Snapshot.of(5, 1, Map.of("a", "1"), Map.of(N6, new TreeSet<>(List.of(1L))), 1);
        var without = Snapshot.of(5, 1, Map.of("a", "1"), Map.of(), 1);
        assertEquals(1, RaftInvariants.stateViolations(Map.of(N1, 5L, N2, 5L), Map.of(N1, withSession, N2, without)).size());
    }
}
