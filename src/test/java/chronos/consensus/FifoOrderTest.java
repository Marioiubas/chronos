package chronos.consensus;

import chronos.core.NodeId;
import java.util.List;
import java.util.Optional;
import java.util.TreeSet;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** ADR-0028: FIFO client order. The values that name a predecessor. */
public final class FifoOrderTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N6 = new NodeId(6);

    public static List<TestCase> cases() {
        var suite = new FifoOrderTest();
        return List.of(
                new TestCase("FifoOrderTest.requestsNameTheWriteBeforeThemOnlyWhenSet", suite::requestsNameTheWriteBeforeThemOnlyWhenSet),
                new TestCase("FifoOrderTest.requestIdsKeepTheirIdentityAndNameTheirPredecessor", suite::requestIdsKeepTheirIdentityAndNameTheirPredecessor),
                new TestCase("FifoOrderTest.aHeldRequestNamesItsPredecessor", suite::aHeldRequestNamesItsPredecessor),
                new TestCase("FifoOrderTest.everyPolicyChangeKeepsFifoOrder", suite::everyPolicyChangeKeepsFifoOrder)
        );
    }

    /** V1: {@code after} prints last and only when set; a request names only a lower number, under a floor at or below it. */
    private void requestsNameTheWriteBeforeThemOnlyWhenSet() {
        assertEquals("ClientRequest[sequence=5, command=x=2, floor=3, after=4]",
                new ClientRequest(5, "x=2", 3, 0, 4).toString());
        assertEquals("ClientRequest[sequence=8, command=c, session=9, floor=7, after=7]",
                new ClientRequest(8, "c", 7, 9, 7).toString());
        assertEquals("ClientRequest[sequence=5, command=x=2, floor=3]", new ClientRequest(5, "x=2", 3, 0, 0).toString());
        // The older constructors name no predecessor.
        assertEquals(0, new ClientRequest(5, "x=2", 3, 2).after());
        assertEquals(0, new ClientRequest(5, "x=2", 3).after());
        assertEquals(0, new ClientRequest(5, "x=2").after());
        assertEquals(new ClientRequest(5, "x=2", 3, 2, 0), new ClientRequest(5, "x=2", 3, 2));
        // Bounds: a floor from 1 to the predecessor's number, which is below the request's own.
        new ClientRequest(5, "x=2", 1, 0, 1);
        new ClientRequest(5, "x=2", 4, 0, 4);
        assertThrows(IllegalArgumentException.class, () -> new ClientRequest(5, "x=2", 3, 0, -1));
        assertThrows(IllegalArgumentException.class, () -> new ClientRequest(5, "x=2", 0, 0, 4));
        assertThrows(IllegalArgumentException.class, () -> new ClientRequest(5, "x=2", 4, 0, 3));
        assertThrows(IllegalArgumentException.class, () -> new ClientRequest(5, "x=2", 5, 0, 5));
        assertThrows(IllegalArgumentException.class, () -> new ClientRequest(5, "x=2", 3, 0, 6));
        // A keep-alive never names a write.
        new ClientRequest(5, RaftNode.KEEPALIVE, 3, 2, 0);
        assertThrows(IllegalArgumentException.class, () -> new ClientRequest(5, RaftNode.KEEPALIVE, 3, 2, 4));
    }

    /** V2: identity drops floor and predecessor; the predecessor is an identity in the same session. */
    private void requestIdsKeepTheirIdentityAndNameTheirPredecessor() {
        var named = new RequestId(N6, 5, 3, 0, 4);
        assertEquals("n6#5, floor=3, after=4", named.toString());
        assertEquals("n6#5, session=9, floor=3, after=4", new RequestId(N6, 5, 3, 9, 4).toString());
        assertEquals("n6#5, floor=3", new RequestId(N6, 5, 3, 0, 0).toString());
        assertEquals(0, new RequestId(N6, 5, 3, 2).after());
        assertEquals(0, new RequestId(N6, 5, 3).after());
        assertEquals(0, new RequestId(N6, 5).after());
        new RequestId(N6, 5, 1, 0, 1);
        new RequestId(N6, 5, 4, 0, 4);
        assertThrows(IllegalArgumentException.class, () -> new RequestId(N6, 5, 3, 0, -1));
        assertThrows(IllegalArgumentException.class, () -> new RequestId(N6, 5, 0, 0, 4));
        assertThrows(IllegalArgumentException.class, () -> new RequestId(N6, 5, 4, 0, 3));
        assertThrows(IllegalArgumentException.class, () -> new RequestId(N6, 5, 5, 0, 5));
        assertThrows(IllegalArgumentException.class, () -> new RequestId(N6, 5, 3, 0, 6));
        // The request itself: its client, session, and number.
        assertEquals(new RequestId(N6, 5), named.identity());
        assertEquals(new RequestId(N6, 5, 0, 9, 0), new RequestId(N6, 5, 3, 9, 4).identity());
        var plain = new RequestId(N6, 5, 0, 9);
        assertSame(plain, plain.identity());
        assertEquals(new RequestId(N6, 5, 3, 0, 4).identity(), new RequestId(N6, 5, 2, 0, 0).identity());
        // Two copies that name different predecessors are different values, ordered by after last.
        assertFalse(new RequestId(N6, 5, 3, 0, 4).equals(new RequestId(N6, 5, 3, 0, 0)));
        assertTrue(new RequestId(N6, 5, 3, 0, 4).compareTo(new RequestId(N6, 5, 3, 0, 0)) > 0);
        assertTrue(new RequestId(N6, 5, 3, 0, 3).compareTo(new RequestId(N6, 5, 3, 0, 4)) < 0);
        assertTrue(new RequestId(N6, 5, 3, 0, 4).compareTo(new RequestId(N6, 6, 1, 0, 0)) < 0);
        assertEquals(2, new TreeSet<>(List.of(new RequestId(N6, 5, 3, 0, 4), new RequestId(N6, 5, 3, 0, 0))).size());
        // The predecessor names the write before, as its identity, in the same session.
        assertEquals(Optional.empty(), new RequestId(N6, 5, 3, 0, 0).predecessor());
        assertEquals(Optional.of(new RequestId(N6, 4)), named.predecessor());
        assertEquals(Optional.of(new RequestId(N6, 7, 0, 9, 0)), new RequestId(N6, 8, 7, 9, 7).predecessor());
        assertEquals("n6#7, session=9", new RequestId(N6, 8, 7, 9, 7).predecessor().orElseThrow().toString());
    }

    /** V3: only a write that names its predecessor is held. */
    private void aHeldRequestNamesItsPredecessor() {
        assertEquals("RequestHeld[request=n6#5, floor=3, after=4]", new RequestHeld(new RequestId(N6, 5, 3, 0, 4)).toString());
        assertThrows(IllegalArgumentException.class, () -> new RequestHeld(new RequestId(N6, 5, 3)));
        assertThrows(NullPointerException.class, () -> new RequestHeld(null));
    }

    /** V4: FIFO order survives every change of the policy; the older constructors leave it off; only exactly once. */
    private void everyPolicyChangeKeepsFifoOrder() {
        var plain = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 5);
        assertFalse(plain.fifo());
        assertFalse(new ClientPolicy(RaftClient.Mode.EXACTLY_ONCE, ReadMode.LOCAL, null, 2, 1, 5).fifo());
        assertFalse(new ClientPolicy(RaftClient.Mode.EXACTLY_ONCE, ReadMode.LOCAL, null, 2, 1, 5,
                new SessionPolicy(0, SessionPolicy.AfterExpiry.STOP)).fifo());
        var ordered = plain.withFifo(true);
        assertTrue(ordered.fifo());
        assertFalse(ordered.withFifo(false).fifo());
        assertTrue(ordered.withWindow(4).fifo());
        assertTrue(ordered.withReads(ReadMode.LOCAL).fifo());
        assertTrue(ordered.readingAt(N1).fifo());
        assertTrue(ordered.withSession(new SessionPolicy(0, SessionPolicy.AfterExpiry.REREGISTER)).fifo());
        assertTrue(ordered.withWindow(4).withSession(null).withReads(ReadMode.READ_INDEX).fifo());
        assertFalse(plain.withWindow(4).withReads(ReadMode.LOCAL).readingAt(N1).fifo());
        assertEquals(4, ordered.withWindow(4).window());
        for (RaftClient.Mode mode : List.of(RaftClient.Mode.AT_LEAST_ONCE, RaftClient.Mode.AT_MOST_ONCE)) {
            assertThrows(IllegalArgumentException.class, () -> ClientPolicy.of(mode, 1, 5).withFifo(true));
            assertFalse(ClientPolicy.of(mode, 1, 5).withFifo(false).fifo());
        }
    }
}
