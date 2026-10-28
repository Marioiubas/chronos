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
                new TestCase("SnapshotPartsTest.serversThatAppliedTheSameIndexHoldTheSameState",
                        suite::serversThatAppliedTheSameIndexHoldTheSameState)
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
