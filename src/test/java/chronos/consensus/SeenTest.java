package chronos.consensus;

import chronos.core.NodeId;
import java.util.List;
import java.util.OptionalLong;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0036: a client that tracks the highest index it has seen, and servers that answer its reads only from a state at
 * least that far.
 */
public final class SeenTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N7 = new NodeId(7);

    public static List<TestCase> cases() {
        var suite = new SeenTest();
        return List.of(
                new TestCase("SeenTest.seenValuesPrintOnlyWhenTracked", suite::seenValuesPrintOnlyWhenTracked)
        );
    }

    private static ClientQuery query(long sequence, ReadMode mode, long seen) {
        return new ClientQuery(sequence, "x", mode, OptionalLong.of(seen));
    }

    private void seenValuesPrintOnlyWhenTracked() {
        // Without seen every value prints as before ADR-0036; with it, seen (and a success's index) prints last.
        assertEquals("ClientQuery[sequence=1, key=x, mode=LOCAL]", new ClientQuery(1, "x", ReadMode.LOCAL).toString());
        assertEquals("ClientQuery[sequence=1, key=x, mode=LOCAL, seen=0]", query(1, ReadMode.LOCAL, 0).toString());
        assertEquals(0L, new ClientQuery(1, "x", ReadMode.LOCAL).seenIndex());
        assertEquals(4L, query(1, ReadMode.LOCAL, 4).seenIndex());
        assertEquals("ClientRequest[sequence=5, command=a=1, session=3, floor=4, after=4]",
                new ClientRequest(5, "a=1", 4, 3, 4).toString());
        assertEquals("ClientRequest[sequence=5, command=a=1, session=3, floor=4, after=4, seen=9]",
                new ClientRequest(5, "a=1", 4, 3, 4, OptionalLong.of(9)).toString());
        assertEquals("n7#5, floor=4, after=4, seen=9", new RequestId(N7, 5, 4, 0, 4, OptionalLong.of(9)).toString());
        // The request itself drops seen, as it drops the floor and the predecessor; an empty seen orders first.
        assertEquals(new RequestId(N7, 5), new RequestId(N7, 5, 4, 0, 4, OptionalLong.of(9)).identity());
        assertEquals(new RequestId(N7, 5), new RequestId(N7, 5, 0, 0, 0, OptionalLong.of(0)).identity());
        assertTrue(new RequestId(N7, 5, 0, 0, 0).compareTo(new RequestId(N7, 5, 0, 0, 0, OptionalLong.of(0))) < 0);
        assertTrue(new RequestId(N7, 5, 0, 0, 0, OptionalLong.of(3))
                .compareTo(new RequestId(N7, 5, 0, 0, 0, OptionalLong.of(4))) < 0);
        assertEquals("ClientReply[sequence=2, applied=true, leaderHint=n1, index=7]", ClientReply.success(2, N1, 7)
                .toString());
        assertEquals("ClientReply[sequence=2, applied=true, leaderHint=n1]", ClientReply.success(2, N1, 0).toString());
        assertEquals(new ClientReply(2, true, N1), ClientReply.success(2, N1, 0));
        assertEquals("QueryHeld[client=n7, sequence=1, mode=SERIALIZABLE, seen=3, applied=2]",
                new QueryHeld(N7, 1, ReadMode.SERIALIZABLE, 3, 2).toString());
        // Only a success names an index; an index seen is never negative; a query is held only below what its client
        // saw, and only in a mode answered at once from a server's own state.
        assertThrows(IllegalArgumentException.class, () -> new ClientReply(2, false, N1, false, 7));
        assertThrows(IllegalArgumentException.class, () -> new ClientReply(2, true, N1, false, -1));
        assertThrows(IllegalArgumentException.class, () -> query(1, ReadMode.LOCAL, -1));
        assertThrows(IllegalArgumentException.class, () -> new ClientRequest(5, "a=1", 0, 0, 0, OptionalLong.of(-1)));
        assertThrows(IllegalArgumentException.class, () -> new RequestId(N7, 5, 0, 0, 0, OptionalLong.of(-1)));
        assertThrows(NullPointerException.class, () -> new ClientQuery(1, "x", ReadMode.LOCAL, null));
        assertThrows(IllegalArgumentException.class, () -> new QueryHeld(N7, 1, ReadMode.SERIALIZABLE, 3, 3));
        assertThrows(IllegalArgumentException.class, () -> new QueryHeld(N7, 1, ReadMode.READ_INDEX, 3, 2));
        assertThrows(IllegalArgumentException.class, () -> new QueryHeld(N7, 1, ReadMode.FOLLOWER, 3, 2));
        var policy = ClientPolicy.of(RaftClient.Mode.AT_MOST_ONCE, 1, 5);
        assertFalse(policy.seen());
        assertFalse(policy.withFifo(false).seen());
        // Every way of deriving a policy keeps what it tracks (ADR-0035's lesson about withers).
        var tracking = policy.withSeen(true);
        for (ClientPolicy derived : List.of(tracking.withReads(ReadMode.LOCAL), tracking.readingAt(N2),
                tracking.readingAt(N2, ReadMode.SERIALIZABLE), tracking.withWindow(3), tracking.withSession(null),
                tracking.withFifo(false))) {
            assertTrue(derived.seen());
        }
        assertFalse(tracking.withSeen(false).seen());
    }
}
