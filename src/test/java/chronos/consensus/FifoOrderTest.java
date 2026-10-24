package chronos.consensus;

import chronos.consensus.RaftNodeTest.Cluster;
import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.MessageBody;
import chronos.network.Observation;
import chronos.network.TraceEvent;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.TreeMap;
import java.util.TreeSet;
import chronos.testing.TestSupport.TestCase;
import static chronos.consensus.RaftNodeTest.cluster;
import static chronos.consensus.RaftNodeTest.observed;
import static chronos.consensus.RaftNodeTest.receivedOfKind;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0028: FIFO client order. The values that name a predecessor; and one real RaftNode (n1) holding,
 * releasing, and refusing a client's writes, against scripted servers n2 and n3 and scripted clients
 * n4 and n5. Latency 1.
 */
public final class FifoOrderTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N5 = new NodeId(5);
    private static final NodeId N6 = new NodeId(6);
    private static final List<NodeId> SERVERS = List.of(N1, N2, N3);
    /** n1 times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);
    private static final String NOOP_1 = new LogEntry(1, RaftNode.NOOP).toString();

    public static List<TestCase> cases() {
        var suite = new FifoOrderTest();
        return List.of(
                new TestCase("FifoOrderTest.requestsNameTheWriteBeforeThemOnlyWhenSet", suite::requestsNameTheWriteBeforeThemOnlyWhenSet),
                new TestCase("FifoOrderTest.requestIdsKeepTheirIdentityAndNameTheirPredecessor", suite::requestIdsKeepTheirIdentityAndNameTheirPredecessor),
                new TestCase("FifoOrderTest.aHeldRequestNamesItsPredecessor", suite::aHeldRequestNamesItsPredecessor),
                new TestCase("FifoOrderTest.everyPolicyChangeKeepsFifoOrder", suite::everyPolicyChangeKeepsFifoOrder),
                new TestCase("FifoOrderTest.aWriteWaitsForThePredecessorItNamesAndFollowsIt", suite::aWriteWaitsForThePredecessorItNamesAndFollowsIt),
                new TestCase("FifoOrderTest.aChainArrivingBackwardsJoinsTheLogInOrder", suite::aChainArrivingBackwardsJoinsTheLogInOrder),
                new TestCase("FifoOrderTest.aPredecessorInTheLogRunOrBelowTheFloorReleasesAtOnce", suite::aPredecessorInTheLogRunOrBelowTheFloorReleasesAtOnce),
                new TestCase("FifoOrderTest.aPredecessorCompactedInARegisteredSessionReleasesAtOnce", suite::aPredecessorCompactedInARegisteredSessionReleasesAtOnce),
                new TestCase("FifoOrderTest.aLeaderThatStepsDownRefusesItsHeldWrites", suite::aLeaderThatStepsDownRefusesItsHeldWrites),
                new TestCase("FifoOrderTest.aLeaderElectedAgainReleasesNoWriteItRefused", suite::aLeaderElectedAgainReleasesNoWriteItRefused),
                new TestCase("FifoOrderTest.aTransferRefusesHeldWritesWithItsTarget", suite::aTransferRefusesHeldWritesWithItsTarget),
                new TestCase("FifoOrderTest.aCrashLosesHeldWrites", suite::aCrashLosesHeldWrites),
                new TestCase("FifoOrderTest.aServerThatLeadsAgainAfterACrashHoldsNothingFromBefore", suite::aServerThatLeadsAgainAfterACrashHoldsNothingFromBefore),
                new TestCase("FifoOrderTest.aNewerCopyReplacesTheHeldOne", suite::aNewerCopyReplacesTheHeldOne),
                new TestCase("FifoOrderTest.followersRefuseFifoWritesAndHoldNothing", suite::followersRefuseFifoWritesAndHoldNothing),
                new TestCase("FifoOrderTest.chainsOfTwoClientsAreIndependent", suite::chainsOfTwoClientsAreIndependent),
                new TestCase("FifoOrderTest.monitorCatchesAWriteRunBeforeThePredecessorItNames", suite::monitorCatchesAWriteRunBeforeThePredecessorItNames),
                new TestCase("FifoOrderTest.monitorAcceptsAWriteAfterItsPredecessorRanOrWasInstalled", suite::monitorAcceptsAWriteAfterItsPredecessorRanOrWasInstalled),
                new TestCase("FifoOrderTest.monitorChecksOnlyExecutedCopies", suite::monitorChecksOnlyExecutedCopies),
                new TestCase("FifoOrderTest.copiesThatNameDifferentPredecessorsAreOneRequest", suite::copiesThatNameDifferentPredecessorsAreOneRequest)
        );
    }

    /** Client n4's write {@code sequence} with {@code floor}, naming write {@code after} (0 for none), in the implicit session. */
    private static ClientRequest req(long sequence, String command, long floor, long after) {
        return new ClientRequest(sequence, command, floor, 0, after);
    }

    /** A message to n1 at tick {@code at}. */
    private static Planned toN1(long at, MessageBody body) {
        return new Planned(at, N1, body);
    }

    /** n2's vote at t=6 makes n1 leader of term 1 at t=7: no-op at index 1, heartbeats at t=11, 15, ... */
    private static Planned vote() {
        return toN1(6, new RaftMessage.VoteReply(1, true));
    }

    private static Map<NodeId, List<Planned>> plans(Object... nodesAndPlans) {
        var plans = new TreeMap<NodeId, List<Planned>>();
        for (int i = 0; i < nodesAndPlans.length; i += 2) {
            @SuppressWarnings("unchecked")
            var plan = (List<Planned>) nodesAndPlans[i + 1];
            plans.put((NodeId) nodesAndPlans[i], plan);
        }
        return plans;
    }

    /** n1 as a member of n1 to n3 with {@code config}, on a full mesh of {@code size}, run to {@code until}. */
    private static Cluster run(int size, RaftConfig config, Map<NodeId, List<Planned>> plans, long until) {
        var cluster = cluster(size, new RaftNode(config, SERVERS), plans);
        cluster.network().runUntil(new SimTime(until), 10_000);
        return cluster;
    }

    private static List<String> log(Cluster cluster) {
        return cluster.subject().log().stream().map(LogEntry::toString).toList();
    }

    private static TraceEvent at(long tick, int node, Observation observation) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(node), observation);
    }

    /** n{@code node} applies n6's request {@code request} at {@code index} in term 1, executed or ignored as a duplicate. */
    private static TraceEvent applied(long tick, int node, long index, String command, RequestId request, boolean duplicate) {
        return at(tick, node, new EntryApplied(index, 1, command, request, duplicate));
    }

    /** n6's write {@code sequence} with floor 1, naming write {@code after} (0 for none). */
    private static RequestId n6(long sequence, long after) {
        return new RequestId(N6, sequence, 1, 0, after);
    }

    private static String entry(long term, String command, String request) {
        return "LogEntry[term=" + term + ", command=" + command + ", request=" + request + "]";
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

    /** S1: b names a; it arrives first and is held, then follows a into the log with one broadcast. */
    private void aWriteWaitsForThePredecessorItNamesAndFollowsIt() {
        var cluster = run(4, PROMPT, plans(
                N2, List.of(vote(), toN1(11, new RaftMessage.AppendReply(1, true, 3))),
                N4, List.of(toN1(8, req(2, "b", 1, 1)), toN1(9, req(1, "a", 1, 0)))), 14);
        assertEquals(List.of("t=9 RequestHeld[request=n4#2, floor=1, after=1]"), observed(cluster, RequestHeld.class));
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=10 EntryAppended[index=2, term=1, command=a]", "t=10 EntryAppended[index=3, term=1, command=b]"),
                observed(cluster, EntryAppended.class));
        assertEquals(List.of(NOOP_1, entry(1, "a", "n4#1, floor=1"), entry(1, "b", "n4#2, floor=1, after=1")),
                log(cluster));
        // One broadcast carries both, at t=10: n2 has not answered the no-op yet, so it is sent again with them.
        assertEquals(List.of("t=8 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[" + NOOP_1 + "], leaderCommit=0]",
                "t=11 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[" + NOOP_1 + ", "
                        + entry(1, "a", "n4#1, floor=1") + ", " + entry(1, "b", "n4#2, floor=1, after=1") + "], leaderCommit=0]"),
                receivedOfKind(cluster, N2, "AppendEntries").subList(0, 2));
        assertEquals(List.of("t=13 ClientReply[sequence=1, applied=true, leaderHint=n1]",
                "t=13 ClientReply[sequence=2, applied=true, leaderHint=n1]"), receivedOfKind(cluster, N4, "ClientReply"));
        // A write that names nobody is appended as it arrives: b before a.
        var unordered = run(4, PROMPT, plans(
                N2, List.of(vote(), toN1(11, new RaftMessage.AppendReply(1, true, 3))),
                N4, List.of(toN1(8, req(2, "b", 1, 0)), toN1(9, req(1, "a", 1, 0)))), 14);
        assertEquals(List.of(), observed(unordered, RequestHeld.class));
        assertEquals(List.of(NOOP_1, entry(1, "b", "n4#2, floor=1"), entry(1, "a", "n4#1, floor=1")), log(unordered));
    }

    /** S2: c names b, b names a; they arrive c, b, a, and the cascade appends a, b, c. */
    private void aChainArrivingBackwardsJoinsTheLogInOrder() {
        var cluster = run(4, PROMPT, plans(N2, List.of(vote()),
                N4, List.of(toN1(8, req(3, "c", 1, 2)), toN1(9, req(2, "b", 1, 1)), toN1(10, req(1, "a", 1, 0)))), 12);
        assertEquals(List.of("t=9 RequestHeld[request=n4#3, floor=1, after=2]",
                "t=10 RequestHeld[request=n4#2, floor=1, after=1]"), observed(cluster, RequestHeld.class));
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=11 EntryAppended[index=2, term=1, command=a]", "t=11 EntryAppended[index=3, term=1, command=b]",
                "t=11 EntryAppended[index=4, term=1, command=c]"), observed(cluster, EntryAppended.class));
        assertEquals(List.of(NOOP_1, entry(1, "a", "n4#1, floor=1"), entry(1, "b", "n4#2, floor=1, after=1"),
                entry(1, "c", "n4#3, floor=1, after=2")), log(cluster));
    }

    /** S3: a predecessor in the log (a), compacted after it ran (b), or below the floor (c) is had. */
    private void aPredecessorInTheLogRunOrBelowTheFloorReleasesAtOnce() {
        // (a) In the log, not committed yet.
        var inLog = run(4, PROMPT, plans(N2, List.of(vote()),
                N4, List.of(toN1(8, req(1, "a", 1, 0)), toN1(9, req(2, "b", 1, 1)))), 12);
        assertEquals(List.of(), observed(inLog, RequestHeld.class));
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=9 EntryAppended[index=2, term=1, command=a]", "t=10 EntryAppended[index=3, term=1, command=b]"),
                observed(inLog, EntryAppended.class));
        // (b) Run and compacted: n2's reply commits a at t=10, and n1 snapshots at 2; b arrives at t=11.
        var compacted = run(4, PROMPT.withSnapshotThreshold(2), plans(
                N2, List.of(vote(), toN1(9, new RaftMessage.AppendReply(1, true, 2))),
                N4, List.of(toN1(8, req(1, "a", 1, 0)), toN1(10, req(2, "b", 1, 1)))), 12);
        assertEquals(2L, compacted.subject().snapshot().orElseThrow().index());
        assertEquals(List.of(), observed(compacted, RequestHeld.class));
        assertEquals(List.of(entry(1, "b", "n4#2, floor=1, after=1")), log(compacted));
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=9 EntryAppended[index=2, term=1, command=a]", "t=11 EntryAppended[index=3, term=1, command=b]"),
                observed(compacted, EntryAppended.class));
        assertEquals(List.of("t=11 ClientReply[sequence=1, applied=true, leaderHint=n1]"),
                receivedOfKind(compacted, N4, "ClientReply"));
        // (c) Below the floor: c (3) carried floor 3 and applied at t=10; d names 2, below it, and is appended at once.
        var belowFloor = run(4, PROMPT, plans(
                N2, List.of(vote(), toN1(9, new RaftMessage.AppendReply(1, true, 2))),
                N4, List.of(toN1(8, req(3, "c", 3, 0)), toN1(10, req(4, "d", 2, 2)))), 12);
        assertEquals(List.of(), observed(belowFloor, RequestHeld.class));
        assertEquals(List.of(NOOP_1, entry(1, "c", "n4#3, floor=3"), entry(1, "d", "n4#4, floor=2, after=2")),
                log(belowFloor));
    }

    /**
     * S3(d), from the v1.17 probe: in a registered session, a predecessor that ran and was compacted is had too
     * ({@code Sessions.done} looks in the session the request names). n4 registers (index 2, t=9) and writes a
     * in session 2 (index 3, t=10); n2's reply commits 3 at t=11 and n1 snapshots at 3. b, naming a, arrives at
     * t=12 and is appended at 4. c names b's number in session 5, which n1 has no record of: it is held (t=13).
     */
    private void aPredecessorCompactedInARegisteredSessionReleasesAtOnce() {
        var cluster = run(4, PROMPT.withSnapshotThreshold(3), plans(
                N2, List.of(vote(), toN1(10, new RaftMessage.AppendReply(1, true, 3))),
                N4, List.of(toN1(8, new RegisterClient(1)), toN1(9, new ClientRequest(2, "a", 2, 2, 0)),
                        toN1(11, new ClientRequest(3, "b", 2, 2, 2)), toN1(12, new ClientRequest(4, "c", 3, 5, 3)))), 14);
        assertEquals(3L, cluster.subject().snapshot().orElseThrow().index());
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=9 EntryAppended[index=2, term=1, command=" + RaftNode.REGISTER + "]",
                "t=10 EntryAppended[index=3, term=1, command=a]", "t=12 EntryAppended[index=4, term=1, command=b]"),
                observed(cluster, EntryAppended.class));
        assertEquals(List.of(entry(1, "b", "n4#3, session=2, floor=2, after=2")), log(cluster));
        assertEquals(List.of("t=13 RequestHeld[request=n4#4, session=5, floor=3, after=3]"),
                observed(cluster, RequestHeld.class));
    }

    /** S4: a higher term deposes n1, which refuses the write it holds, with no hint. */
    private void aLeaderThatStepsDownRefusesItsHeldWrites() {
        var cluster = run(4, PROMPT, plans(N2, List.of(vote()),
                N3, List.of(toN1(9, new RaftMessage.AppendEntries(2, 1, 1, List.of(), 0))),
                N4, List.of(toN1(8, req(2, "b", 1, 1)))), 14);
        assertEquals(List.of("t=9 RequestHeld[request=n4#2, floor=1, after=1]"), observed(cluster, RequestHeld.class));
        assertEquals(List.of("t=11 ClientReply[sequence=2, applied=false, leaderHint=null]"),
                receivedOfKind(cluster, N4, "ClientReply"));
        assertEquals(List.of(NOOP_1), log(cluster));
    }

    /**
     * S4b (from the build audit): as S4, n1 holds b (t=9) and steps down for n3's term 2 at t=10, refusing b. Its
     * election timer, reset then, fires at t=16: it stands for term 3, and n2's vote (sent at t=16, its timers having
     * started at t=0) makes it leader at t=17 with its no-op at 2. a arrives at t=19 and is appended at 3; b, refused
     * at the step-down, is not released behind it.
     */
    private void aLeaderElectedAgainReleasesNoWriteItRefused() {
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), plans(
                N2, List.of(vote(), toN1(16, new RaftMessage.VoteReply(3, true))),
                N3, List.of(toN1(9, new RaftMessage.AppendEntries(2, 1, 1, List.of(), 0))),
                N4, List.of(toN1(8, req(2, "b", 1, 1)), toN1(18, req(1, "a", 1, 0)))));
        cluster.network().runUntil(new SimTime(22), 10_000);
        assertEquals(new RaftState(3, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(List.of("t=9 RequestHeld[request=n4#2, floor=1, after=1]"), observed(cluster, RequestHeld.class));
        assertEquals(List.of("t=11 ClientReply[sequence=2, applied=false, leaderHint=null]"),
                receivedOfKind(cluster, N4, "ClientReply"));
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=17 EntryAppended[index=2, term=3, command=noop]", "t=19 EntryAppended[index=3, term=3, command=a]"),
                observed(cluster, EntryAppended.class));
    }

    /** S5: a leader that starts a transfer refuses the write it holds, naming the target. */
    private void aTransferRefusesHeldWritesWithItsTarget() {
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), plans(N2, List.of(vote()),
                N4, List.of(toN1(8, req(2, "b", 1, 1)))));
        cluster.network().scheduleInput(new SimTime(10), N1, new TransferLeadership(N2));
        cluster.network().runUntil(new SimTime(13), 10_000);
        assertEquals(List.of("t=10 TransferStarted[term=1, target=n2]"), observed(cluster, TransferStarted.class));
        assertEquals(List.of("t=11 ClientReply[sequence=2, applied=false, leaderHint=n2]"),
                receivedOfKind(cluster, N4, "ClientReply"));
    }

    /** S6: a crash loses the held write; after recovery n1 follows and refuses a. */
    private void aCrashLosesHeldWrites() {
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), plans(N2, List.of(vote()),
                N4, List.of(toN1(8, req(2, "b", 1, 1)), toN1(11, req(1, "a", 1, 0)))));
        cluster.network().scheduleCrash(new SimTime(10), N1);
        cluster.network().scheduleRecover(new SimTime(11), N1);
        cluster.network().runUntil(new SimTime(14), 10_000);
        assertEquals(List.of("t=13 ClientReply[sequence=1, applied=false, leaderHint=null]"),
                receivedOfKind(cluster, N4, "ClientReply"));
        assertEquals(List.of(NOOP_1), log(cluster));
    }

    /**
     * S6b: n1 holds b (t=9), crashes (t=10), recovers as a follower (t=11), times out at t=17, and leads term 2
     * at t=18 (no-op at 2). a arrives at t=20 and is appended at 3; b, held before the crash, is gone.
     */
    private void aServerThatLeadsAgainAfterACrashHoldsNothingFromBefore() {
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), plans(
                N2, List.of(vote(), toN1(17, new RaftMessage.VoteReply(2, true))),
                N4, List.of(toN1(8, req(2, "b", 1, 1)), toN1(19, req(1, "a", 1, 0)))));
        cluster.network().scheduleCrash(new SimTime(10), N1);
        cluster.network().scheduleRecover(new SimTime(11), N1);
        cluster.network().runUntil(new SimTime(24), 10_000);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(List.of(NOOP_1, new LogEntry(2, RaftNode.NOOP).toString(), entry(2, "a", "n4#1, floor=1")),
                log(cluster));
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=18 EntryAppended[index=2, term=2, command=noop]", "t=20 EntryAppended[index=3, term=2, command=a]"),
                observed(cluster, EntryAppended.class));
        assertEquals(List.of("t=9 RequestHeld[request=n4#2, floor=1, after=1]"), observed(cluster, RequestHeld.class));
    }

    /** S7: a second copy of b replaces the first; a releases b once. */
    private void aNewerCopyReplacesTheHeldOne() {
        var cluster = run(4, PROMPT, plans(N2, List.of(vote()),
                N4, List.of(toN1(8, req(2, "b", 1, 1)), toN1(9, req(2, "b", 1, 1)), toN1(10, req(1, "a", 1, 0)))), 12);
        assertEquals(List.of("t=9 RequestHeld[request=n4#2, floor=1, after=1]",
                "t=10 RequestHeld[request=n4#2, floor=1, after=1]"), observed(cluster, RequestHeld.class));
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=11 EntryAppended[index=2, term=1, command=a]", "t=11 EntryAppended[index=3, term=1, command=b]"),
                observed(cluster, EntryAppended.class));
        assertEquals(List.of(NOOP_1, entry(1, "a", "n4#1, floor=1"), entry(1, "b", "n4#2, floor=1, after=1")),
                log(cluster));
    }

    /** S8: a follower refuses a write that names a predecessor, as any write, and holds nothing. */
    private void followersRefuseFifoWritesAndHoldNothing() {
        var cluster = run(4, PROMPT, plans(N2, List.of(vote()), N4, List.of(toN1(2, req(2, "b", 1, 1)))), 6);
        assertEquals(List.of("t=4 ClientReply[sequence=2, applied=false, leaderHint=null]"),
                receivedOfKind(cluster, N4, "ClientReply"));
        assertEquals(List.of(), observed(cluster, RequestHeld.class));
    }

    /** S9: n4's held b waits for n4's a; n5's write e, of another client, releases nothing. */
    private void chainsOfTwoClientsAreIndependent() {
        var cluster = run(5, PROMPT, plans(N2, List.of(vote()),
                N4, List.of(toN1(8, req(2, "b", 1, 1))), N5, List.of(toN1(9, req(1, "e", 1, 0)))), 12);
        assertEquals(List.of("t=9 RequestHeld[request=n4#2, floor=1, after=1]"), observed(cluster, RequestHeld.class));
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=10 EntryAppended[index=2, term=1, command=e]"), observed(cluster, EntryAppended.class));
        assertEquals(List.of(NOOP_1, entry(1, "e", "n5#1, floor=1")), log(cluster));
    }

    /** M-1: n1 runs n6#2, which names n6#1, without having run n6#1; another node's run does not count. */
    private void monitorCatchesAWriteRunBeforeThePredecessorItNames() {
        assertEquals(List.of("t=1 n1: executed request n6#2 at index 1 before the request it follows, n6#1"),
                RaftInvariants.violations(List.of(applied(1, 1, 1, "y", n6(2, 1), false)), 3));
        // n2 ran n6#1 at index 1; n1 runs n6#2 there (a state-machine violation too) without having run it.
        var elsewhere = RaftInvariants.violations(List.of(applied(1, 2, 1, "x", n6(1, 0), false),
                applied(2, 1, 1, "y", n6(2, 1), false)), 3);
        assertTrue(elsewhere.contains("t=2 n1: executed request n6#2 at index 1 before the request it follows, n6#1"));
    }

    /** M-2, M-3: run after its predecessor, or after a snapshot that covers its predecessor. */
    private void monitorAcceptsAWriteAfterItsPredecessorRanOrWasInstalled() {
        assertEquals(List.of(), RaftInvariants.violations(List.of(applied(1, 1, 1, "x", n6(1, 0), false),
                applied(2, 1, 2, "y", n6(2, 1), false)), 3));
        // n2 applied n6#1 at 1; n1 installs a snapshot at 1, then applies n6#2 at 2.
        assertEquals(List.of(), RaftInvariants.violations(List.of(applied(1, 2, 1, "x", n6(1, 0), false),
                at(2, 1, new SnapshotInstalled(1, 1)), applied(3, 1, 2, "y", n6(2, 1), false)), 3));
        // A restored snapshot counts the same way for the recovered incarnation.
        assertEquals(List.of(), RaftInvariants.violations(List.of(applied(1, 1, 1, "x", n6(1, 0), false),
                at(2, 1, new SnapshotTaken(1, 1)), new TraceEvent.Crashed(new SimTime(3), N1),
                new TraceEvent.Recovered(new SimTime(4), N1), at(4, 1, new SnapshotRestored(1, 1)),
                applied(5, 1, 2, "y", n6(2, 1), false)), 3));
    }

    /** No check for a copy that does not run: a duplicate, or a copy in a session with no record. */
    private void monitorChecksOnlyExecutedCopies() {
        // n6#2 ran first naming nobody (its predecessor had succeeded); a later copy names n6#1 and is a duplicate.
        assertEquals(List.of(), RaftInvariants.violations(List.of(applied(1, 1, 1, "y", n6(2, 0), false),
                applied(2, 1, 2, "y", n6(2, 1), true)), 3));
        // An expired copy in session 5, which no node opened, runs nothing and is not checked.
        var expired = new EntryApplied(1, 1, "y", new RequestId(N6, 2, 1, 5, 1), false, null, true, 0);
        assertEquals(List.of(), RaftInvariants.violations(List.of(at(1, 1, expired)), 3));
    }

    /** M-4: two copies that differ only in what they name are one request: no second execution, no false ignore. */
    private void copiesThatNameDifferentPredecessorsAreOneRequest() {
        assertEquals(List.of(), RaftInvariants.violations(List.of(applied(1, 1, 1, "x", n6(1, 0), false),
                applied(2, 1, 2, "y", n6(2, 1), false), applied(3, 1, 3, "y", n6(2, 0), true)), 3));
        assertEquals(List.of("t=3 n1: executed request n6#2 again at index 3"),
                RaftInvariants.violations(List.of(applied(1, 1, 1, "x", n6(1, 0), false),
                        applied(2, 1, 2, "y", n6(2, 1), false), applied(3, 1, 3, "y", n6(2, 0), false)), 3));
    }
}
