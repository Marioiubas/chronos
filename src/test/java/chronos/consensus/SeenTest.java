package chronos.consensus;

import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.OptionalLong;
import java.util.TreeMap;
import java.util.TreeSet;
import chronos.testing.TestSupport.TestCase;
import static chronos.consensus.RaftNodeTest.cluster;
import static chronos.consensus.RaftNodeTest.observed;
import static chronos.consensus.RaftNodeTest.receivedOfKind;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0036: a client that tracks the highest index it has seen, and servers that answer its reads only from a state at
 * least that far. One real RaftNode (n1) with scripted peers (n2, n3) and a scripted client (n4), as in
 * {@link RaftNodeTest}, every link latency 1; a real client against scripted servers, as in {@link RaftClientTest};
 * hand-built traces for the monitor; and real clusters under faults.
 */
public final class SeenTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N7 = new NodeId(7);
    private static final NodeId N8 = new NodeId(8);
    private static final List<NodeId> SERVERS = List.of(N1, N2, N3);
    /** n1 times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);
    /** LeaseReadTest's: a lease of 10 × 1000 / 1250 = 8 ticks, under the vote lease. */
    private static final RaftConfig LEASING = new RaftConfig(10, 10, 4).withVoteLease(true).withLeaseBound(1250);

    public static List<TestCase> cases() {
        var suite = new SeenTest();
        return List.of(
                new TestCase("SeenTest.aServerHoldsASerializableReadUntilItHasAppliedWhatItsClientSaw", suite::aServerHoldsASerializableReadUntilItHasAppliedWhatItsClientSaw),
                new TestCase("SeenTest.aRecoveredServerHoldsReadsUntilItCatchesUp", suite::aRecoveredServerHoldsReadsUntilItCatchesUp),
                new TestCase("SeenTest.aReadHeldBeforeACrashIsLostWithIt", suite::aReadHeldBeforeACrashIsLostWithIt),
                new TestCase("SeenTest.aNewLeaderConfirmsALocalReadBeforeAnsweringBelowWhatItsClientSaw", suite::aNewLeaderConfirmsALocalReadBeforeAnsweringBelowWhatItsClientSaw),
                new TestCase("SeenTest.aTransferringLeaderAnswersAHeldReadWithItsTarget", suite::aTransferringLeaderAnswersAHeldReadWithItsTarget),
                new TestCase("SeenTest.aLeaderUnderLeaseServesByReadIndexWhatItHasNotApplied", suite::aLeaderUnderLeaseServesByReadIndexWhatItHasNotApplied),
                new TestCase("SeenTest.aSuccessNamesItsIndexOnlyForARequestThatCarriedSeen", suite::aSuccessNamesItsIndexOnlyForARequestThatCarriedSeen),
                new TestCase("SeenTest.aTrackingClientSendsTheHighestIndexAnyAnswerGaveIt", suite::aTrackingClientSendsTheHighestIndexAnyAnswerGaveIt),
                new TestCase("SeenTest.theMonitorHoldsATrackingClientToWhatItHadSeen", suite::theMonitorHoldsATrackingClientToWhatItHadSeen),
                new TestCase("SeenTest.aHeldReadOutlivesItsLeadersStepDown", suite::aHeldReadOutlivesItsLeadersStepDown),
                new TestCase("SeenTest.aDeposedLeaderServesALocalReadBelowWhatItsClientSawByReadIndex", suite::aDeposedLeaderServesALocalReadBelowWhatItsClientSawByReadIndex),
                new TestCase("SeenTest.aKeepAlivesSuccessNamesItsIndex", suite::aKeepAlivesSuccessNamesItsIndex),
                new TestCase("SeenTest.seenValuesPrintOnlyWhenTracked", suite::seenValuesPrintOnlyWhenTracked),
                new TestCase("SeenTest.trackingClientsNeverMissWhatTheySawUnderFaults", suite::trackingClientsNeverMissWhatTheySawUnderFaults)
        );
    }

    /** A scripted message to n1, sent at tick {@code at}. */
    private static Planned at(long at, MessageBody body) {
        return new Planned(at, N1, body);
    }

    private static ClientQuery query(long sequence, ReadMode mode, long seen) {
        return new ClientQuery(sequence, "x", mode, OptionalLong.of(seen));
    }

    private void aServerHoldsASerializableReadUntilItHasAppliedWhatItsClientSaw() {
        // t=2: n2's AppendEntries of term 1 (sent at 1) gives n1 x=1, x=2, and x=3 with commit 1: n1 applies x=1 only.
        // t=3: a serializable read whose client has seen index 3 is held (QueryHeld), not answered from index 1.
        // t=4: one whose client has seen index 1 is answered at once from index 1, at n4 at t=5.
        // t=6: n2's heartbeat (sent at 5) carries commit 2; n1 applies x=2, still below 3, so the read stays held.
        // t=8: the next (sent at 7) carries commit 3; n1 applies x=3 and answers the held read from index 3, with its
        // leader n2 as hint, at n4 at t=9.
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(1, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "x=1"),
                        new LogEntry(1, "x=2"), new LogEntry(1, "x=3")), 1)),
                        at(5, new RaftMessage.AppendEntries(1, 3, 1, List.of(), 2)),
                        at(7, new RaftMessage.AppendEntries(1, 3, 1, List.of(), 3))),
                N4, List.of(at(2, query(1, ReadMode.SERIALIZABLE, 3)), at(3, query(2, ReadMode.SERIALIZABLE, 1)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=5 QueryReply[sequence=2, answered=true, value=1, index=1, leaderHint=n2]",
                "t=9 QueryReply[sequence=1, answered=true, value=3, index=3, leaderHint=n2]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(List.of("t=3 QueryHeld[client=n4, sequence=1, mode=SERIALIZABLE, seen=3, applied=1]"),
                observed(cluster, QueryHeld.class));
    }

    private void aRecoveredServerHoldsReadsUntilItCatchesUp() {
        // t=2: n1 applies x=1 and x=2 (commit 2 from n2). t=3: a tracking read with nothing seen yet is answered from
        // index 2 (at n4 at t=4). n1 crashes at t=4 and recovers at t=5 with its log but nothing applied (no snapshot).
        // t=6: a read whose client has seen index 2 is held; an untracked one is answered at once from index 0, with no
        // value and no hint: Ongaro's "see only the state as of log index n - 1" (p. 75). t=8: n2's heartbeat (sent at
        // 7) gives n1 commit 2 again; it applies both entries and answers the held read from index 2 (at n4 at t=9).
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(1, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "x=1"),
                        new LogEntry(1, "x=2")), 2)), at(7, new RaftMessage.AppendEntries(1, 2, 1, List.of(), 2))),
                N4, List.of(at(2, query(1, ReadMode.SERIALIZABLE, 0)), at(5, query(2, ReadMode.SERIALIZABLE, 2)),
                        at(5, new ClientQuery(3, "x", ReadMode.SERIALIZABLE)))));
        cluster.network().scheduleCrash(new SimTime(4), N1);
        cluster.network().scheduleRecover(new SimTime(5), N1);
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=4 QueryReply[sequence=1, answered=true, value=2, index=2, leaderHint=n2]",
                "t=7 QueryReply[sequence=3, answered=true, value=null, index=0, leaderHint=null]",
                "t=9 QueryReply[sequence=2, answered=true, value=2, index=2, leaderHint=n2]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(List.of("t=6 QueryHeld[client=n4, sequence=2, mode=SERIALIZABLE, seen=2, applied=0]"),
                observed(cluster, QueryHeld.class));
    }

    private void aReadHeldBeforeACrashIsLostWithIt() {
        // A held query is volatile (ADR-0036 item 4; ADR-0009's crash model). t=2: n1 has x=1 and x=2 from n2 with
        // commit 1 and applies x=1. t=3: a read whose client has seen index 2 is held (applied 1). n1 crashes at t=4 and
        // recovers at t=5 with its log and nothing applied. t=6: the same client's next read, also with seen 2, is held
        // (applied 0). t=8: n2's heartbeat (sent at 7) carries commit 2: n1 applies both entries and answers only the
        // read it held after recovering, from index 2 with n2 as hint (at n4 at t=9). The first was lost in the crash;
        // its client's timeout would send it on.
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(1, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "x=1"),
                        new LogEntry(1, "x=2")), 1)), at(7, new RaftMessage.AppendEntries(1, 2, 1, List.of(), 2))),
                N4, List.of(at(2, query(1, ReadMode.SERIALIZABLE, 2)), at(5, query(2, ReadMode.SERIALIZABLE, 2)))));
        cluster.network().scheduleCrash(new SimTime(4), N1);
        cluster.network().scheduleRecover(new SimTime(5), N1);
        cluster.network().runUntil(new SimTime(12), 1000);
        assertEquals(List.of("t=3 QueryHeld[client=n4, sequence=1, mode=SERIALIZABLE, seen=2, applied=1]",
                "t=6 QueryHeld[client=n4, sequence=2, mode=SERIALIZABLE, seen=2, applied=0]"),
                observed(cluster, QueryHeld.class));
        assertEquals(List.of("t=9 QueryReply[sequence=2, answered=true, value=2, index=2, leaderHint=n2]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    private void aNewLeaderConfirmsALocalReadBeforeAnsweringBelowWhatItsClientSaw() {
        // n2 led term 1 and gave n1 x=1 at index 1 without the commit (which n2 and n3 made). n1 times out at t=8, n3's
        // vote (sent at 9) makes it leader of term 2 at t=10, with its no-op at index 2 and nothing applied. Two local
        // reads arrive at t=11 from a client that has seen index 1: tracked, it is not answered from index 0 (QueryHeld)
        // and waits as a ReadIndex read for the no-op's commit; untracked, it is answered at once from index 0 without
        // x (at n4 at t=12). n3's reply (sent at 12) commits index 2 at t=13: n1 applies x=1 and the no-op and starts
        // round 1 for the read; n3's echo of it (sent at 14) confirms it at t=15: x=1 from index 2, at n4 at t=16.
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(1, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "x=1")), 0))),
                N3, List.of(at(9, new RaftMessage.VoteReply(2, true)), at(12, new RaftMessage.AppendReply(2, true, 2)),
                        at(14, new RaftMessage.AppendReply(2, true, 2, 1))),
                N4, List.of(at(10, query(1, ReadMode.LOCAL, 1)), at(10, new ClientQuery(2, "x", ReadMode.LOCAL)))));
        cluster.network().runUntil(new SimTime(17), 1000);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(List.of("t=12 QueryReply[sequence=2, answered=true, value=null, index=0, leaderHint=n1]",
                "t=16 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(List.of("t=11 QueryHeld[client=n4, sequence=1, mode=LOCAL, seen=1, applied=0]"),
                observed(cluster, QueryHeld.class));
    }

    private void aTransferringLeaderAnswersAHeldReadWithItsTarget() {
        // As above, n1 leads term 2 from t=10 with its no-op at index 2 and nothing applied. A serializable read whose
        // client has seen index 1 reaches it at t=11 and is held. At t=11 n1 is asked to hand over to n3, which it has
        // not heard from in this term: it sends n3 its entries. n3's reply (sent at 12, match 2) commits index 2 at
        // t=13: n1 applies x=1 and the no-op, answers the held read from index 2 with its target n3 as hint (ADR-0035;
        // at n4 at t=14), and hands over (TimeoutNow at n3 at t=14).
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(1, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "x=1")), 0))),
                N3, List.of(at(9, new RaftMessage.VoteReply(2, true)), at(12, new RaftMessage.AppendReply(2, true, 2))),
                N4, List.of(at(10, query(1, ReadMode.SERIALIZABLE, 1)))));
        cluster.network().scheduleInput(new SimTime(11), N1, new TransferLeadership(N3));
        cluster.network().runUntil(new SimTime(15), 1000);
        assertEquals(List.of("t=11 QueryHeld[client=n4, sequence=1, mode=SERIALIZABLE, seen=1, applied=0]"),
                observed(cluster, QueryHeld.class));
        assertEquals(List.of("t=14 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n3]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(List.of("t=14 TimeoutNow[term=2]"), receivedOfKind(cluster, N3, "TimeoutNow"));
    }

    private void aHeldReadOutlivesItsLeadersStepDown() {
        // A held serializable read is not refused when its server steps down (ADR-0036 item 4, "whatever its role"):
        // it is answered once that server has applied the client's seen. As above, n1 leads term 2 from t=10 with its
        // no-op at index 2 and nothing applied; a read whose client has seen index 1 is held at t=11. At t=12 n2's
        // AppendEntries of term 3 (sent at 11: prevLogIndex 1 of term 1, its own no-op at index 2, commit 2) makes n1
        // step down, replace its term-2 no-op, and apply x=1 and n2's no-op: the held read is answered from index 2
        // with x=1 and n1's new leader n2 as hint (at n4 at t=13).
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(1, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "x=1")), 0)),
                        at(11, new RaftMessage.AppendEntries(3, 1, 1, List.of(new LogEntry(3, RaftNode.NOOP)), 2))),
                N3, List.of(at(9, new RaftMessage.VoteReply(2, true))),
                N4, List.of(at(10, query(1, ReadMode.SERIALIZABLE, 1)))));
        cluster.network().runUntil(new SimTime(14), 1000);
        assertEquals(List.of("t=11 QueryHeld[client=n4, sequence=1, mode=SERIALIZABLE, seen=1, applied=0]"),
                observed(cluster, QueryHeld.class));
        assertEquals(List.of("t=13 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n2]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(new RaftState(3, Role.FOLLOWER, null, N2), cluster.subject().state());
    }

    private void aDeposedLeaderServesALocalReadBelowWhatItsClientSawByReadIndex() {
        // A leader that has committed in its term can still have applied less than a client has seen: in a run, an index
        // a newer leader committed. n2's vote (sent at 6) elects n1 at t=7 (no-op at index 1); n2's reply (sent at 8)
        // commits it at t=9. Two local reads arrive at t=11: untracked, answered at once from index 1 (at n4 at t=12);
        // with seen 5, QueryHeld and served by ReadIndex (item 4), whose round nobody echoes here, so it is not
        // answered. Answering it at once because the leader committed in its term would answer below what the client
        // saw.
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(6, new RaftMessage.VoteReply(1, true)), at(8, new RaftMessage.AppendReply(1, true, 1))),
                N4, List.of(at(10, query(1, ReadMode.LOCAL, 5)), at(10, new ClientQuery(2, "x", ReadMode.LOCAL)))));
        cluster.network().runUntil(new SimTime(15), 1000);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(List.of("t=11 QueryHeld[client=n4, sequence=1, mode=LOCAL, seen=5, applied=1]"),
                observed(cluster, QueryHeld.class));
        assertEquals(List.of("t=12 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    private void aKeepAlivesSuccessNamesItsIndex() {
        // ADR-0036 items 2 and 3 at a real leader: a keep-alive that carries seen is answered with its entry's index,
        // one that carries nothing as before. n1 leads from t=7 (no-op at index 1); n4's registration (sent at 7) is
        // appended at index 2 and committed by n2's reply (sent at 9) at t=10: session 2. Two keep-alives of session 2
        // sent at 11, one with seen 0 and one without, are appended at indexes 3 and 4 at t=12; n2's reply (sent at
        // 13) commits them at t=14, and the successes reach n4 at t=15.
        var cluster = cluster(4, new RaftNode(PROMPT.withSessionTimeout(100), SERVERS), Map.of(
                N2, List.of(at(6, new RaftMessage.VoteReply(1, true)), at(9, new RaftMessage.AppendReply(1, true, 2)),
                        at(13, new RaftMessage.AppendReply(1, true, 4))),
                N4, List.of(at(7, new RegisterClient(1)),
                        at(11, new ClientRequest(2, RaftNode.KEEPALIVE, 0, 2, 0, OptionalLong.of(0))),
                        at(11, new ClientRequest(3, RaftNode.KEEPALIVE, 0, 2)))));
        cluster.network().runUntil(new SimTime(16), 1000);
        assertEquals(List.of("t=11 RegisterReply[sequence=1, session=2, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "RegisterReply"));
        assertEquals(List.of("t=15 ClientReply[sequence=2, applied=true, leaderHint=n1, index=3]",
                "t=15 ClientReply[sequence=3, applied=true, leaderHint=n1]"), receivedOfKind(cluster, N4, "ClientReply"));
    }

    private void aLeaderUnderLeaseServesByReadIndexWhatItHasNotApplied() {
        // As in LeaseReadTest: n2's vote makes n1 leader at t=12 (round 1); n2's echo of round 1 (sent at 13) commits the
        // no-op at t=14 and gives a lease from 12 to 20. Two lease reads arrive at t=16, after the heartbeat of round 2:
        // the untracked one is answered at once under the lease (at n4 at t=17); the other's client has seen index 2,
        // which n1 has not applied (in a run, an index a newer leader committed while this one's lease was wrongly
        // believed to hold), so n1 observes QueryHeld and serves it by ReadIndex instead: round 3 for the read and the
        // broadcast round 4, which nobody echoes here, so it is not answered.
        var n2 = List.of(new Planned(11, N1, new RaftMessage.VoteReply(1, true)),
                new Planned(13, N1, new RaftMessage.AppendReply(1, true, 1, 1)));
        var cluster = cluster(4, new RaftNode(LEASING, SERVERS), Map.of(N2, n2,
                N4, List.of(at(15, query(1, ReadMode.LEASE, 2)), at(15, new ClientQuery(2, "x", ReadMode.LEASE)))));
        cluster.network().runUntil(new SimTime(19), 1000);
        assertEquals(List.of("t=17 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1, lease=true]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(List.of("t=16 QueryHeld[client=n4, sequence=1, mode=LEASE, seen=2, applied=1]"),
                observed(cluster, QueryHeld.class));
        assertEquals(List.of("t=13", "t=17", "t=17"), receivedOfKind(cluster, N2, "AppendEntries").stream()
                .map(line -> line.substring(0, line.indexOf(' '))).toList());
        assertTrue(receivedOfKind(cluster, N2, "AppendEntries").getLast().endsWith("probe=4]"));
    }

    private void aSuccessNamesItsIndexOnlyForARequestThatCarriedSeen() {
        // n2's vote (sent at 6) elects n1 at t=7, no-op at index 1. At t=8 n1 appends a=1 (index 2), whose request
        // carries seen=0, b=1 (index 3), whose request carries nothing, and a second copy of a=1 (index 4), with seen=0
        // too. n2's reply (sent at 9) commits index 4 at t=10: n1 applies all four, the copy as a duplicate, and answers
        // a=1 with its index, 2, b=1 as before, and the copy with the copy's index, 4: more than its client needs to
        // wait for, never less (all at n4 at t=11).
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(6, new RaftMessage.VoteReply(1, true)), at(9, new RaftMessage.AppendReply(1, true, 4))),
                N4, List.of(at(7, new ClientRequest(1, "a=1", 0, 0, 0, OptionalLong.of(0))),
                        at(7, new ClientRequest(2, "b=1")),
                        at(7, new ClientRequest(1, "a=1", 0, 0, 0, OptionalLong.of(0))))));
        cluster.network().runUntil(new SimTime(12), 1000);
        assertEquals(List.of("t=11 ClientReply[sequence=1, applied=true, leaderHint=n1, index=2]",
                "t=11 ClientReply[sequence=2, applied=true, leaderHint=n1]",
                "t=11 ClientReply[sequence=1, applied=true, leaderHint=n1, index=4]"),
                receivedOfKind(cluster, N4, "ClientReply"));
        assertEquals(List.of("t=10 EntryApplied[index=1, term=1, command=noop]",
                "t=10 EntryApplied[index=2, term=1, command=a=1, request=n4#1, seen=0, duplicate=false]",
                "t=10 EntryApplied[index=3, term=1, command=b=1, request=n4#2, duplicate=false]",
                "t=10 EntryApplied[index=4, term=1, command=a=1, request=n4#1, seen=0, duplicate=true]"),
                observed(cluster, EntryApplied.class));
    }

    private void aTrackingClientSendsTheHighestIndexAnyAnswerGaveIt() {
        // A client n4 with home n3, timeout 5, tracking what it has seen; operations a=1, ?a, ?a. Its write goes to its
        // guess n1 with seen=0 (t=2); n1's success names index 7 (at t=3), so the read goes home with seen=7 (t=4);
        // its answer from index 9 (at t=5) makes it 9 for the next read (t=6). A late second answer to the first read,
        // from index 12 (at t=8), completes nothing but is seen too; a third, from index 10 (at t=9), lowers nothing:
        // the next read, retried at t=10 at the server after n3, n1, carries seen=12.
        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 5).readingAt(N3, ReadMode.SERIALIZABLE)
                .withSeen(true);
        var client = new RaftClient(SERVERS, List.of("a=1", "?a", "?a"), policy);
        var setup = RaftClientTest.setup(4, client, Map.of(
                N1, List.of(new RaftClientTest.Planned(2, N4, ClientReply.success(1, N1, 7)),
                        new RaftClientTest.Planned(11, N4, QueryReply.answer(4, "1", 12, N1))),
                N3, List.of(new RaftClientTest.Planned(4, N4, QueryReply.answer(2, "1", 9, N1)),
                        new RaftClientTest.Planned(7, N4, QueryReply.answer(2, "1", 12, N1)),
                        new RaftClientTest.Planned(8, N4, QueryReply.answer(2, "1", 10, N1)))));
        setup.network().runUntil(new SimTime(13), 1000);
        assertEquals(List.of("n1 t=2 ClientRequest[sequence=1, command=a=1, seen=0]",
                "n1 t=11 ClientQuery[sequence=4, key=a, mode=SERIALIZABLE, seen=12]",
                "n3 t=4 ClientQuery[sequence=2, key=a, mode=SERIALIZABLE, seen=7]",
                "n3 t=6 ClientQuery[sequence=3, key=a, mode=SERIALIZABLE, seen=9]"), setup.requests());
        assertEquals(List.of("t=3 CommandCompleted[command=a=1, attempts=1]",
                "t=5 QueryAnswered[key=a, value=1, index=9, mode=SERIALIZABLE, invokedAt=3, attempts=1]",
                "t=12 QueryAnswered[key=a, value=1, index=12, mode=SERIALIZABLE, invokedAt=5, attempts=2]"),
                setup.notes());
        assertEquals(12L, client.seen());
        // Keep-alives carry it too (ADR-0036 item 2). A registered client with nothing to do: session 2 opens at t=3,
        // its first keep-alive (t=8) carries seen=0; n1's success names index 5 (at t=10); the next keep-alive (t=13)
        // carries seen=5. The registration carries nothing.
        var idle = new RaftClient(SERVERS, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10)
                .withSession(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP)).withSeen(true));
        var kept = RaftClientTest.setup(4, idle, Map.of(N1, List.of(
                new RaftClientTest.Planned(2, N4, new RegisterReply(1, 2, N1)),
                new RaftClientTest.Planned(9, N4, ClientReply.success(2, N1, 5)))));
        kept.network().runUntil(new SimTime(15), 1000);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2, seen=0]",
                "n1 t=14 ClientRequest[sequence=3, command=keepalive, session=2, seen=5]"), kept.requests());
        assertEquals(5L, idle.seen());
        // With retried keep-alives (ADR-0030) every keep-alive goes out through the retrying path; it carries seen too.
        var retrying = new RaftClient(SERVERS, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 10)
                .withSession(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP, true)).withSeen(true));
        var resent = RaftClientTest.setup(4, retrying, Map.of(N1, List.of(
                new RaftClientTest.Planned(2, N4, new RegisterReply(1, 2, N1)),
                new RaftClientTest.Planned(9, N4, ClientReply.success(2, N1, 5)))));
        resent.network().runUntil(new SimTime(15), 1000);
        assertEquals(List.of("n1 t=2 RegisterClient[sequence=1]",
                "n1 t=9 ClientRequest[sequence=2, command=keepalive, session=2, seen=0]",
                "n1 t=14 ClientRequest[sequence=3, command=keepalive, session=2, seen=5]"), resent.requests());
    }

    private void theMonitorHoldsATrackingClientToWhatItHadSeen() {
        // n7's write x=1 runs at index 1 and n7 hears its success at t=2. A query it sends at t=3 is answered from index 0.
        // Another client, n8, reads first (sequence 9, untracked): its answer is linked to its own query, not n7's.
        var write = List.<TraceEvent>of(
                new TraceEvent.Observed(new SimTime(1), N1, new EntryApplied(1, 1, "x=1", new RequestId(N7, 1), false)),
                new TraceEvent.Observed(new SimTime(2), N7, new CommandCompleted("x=1", 1)));
        var tracked = new ArrayList<>(write);
        tracked.addAll(read(N8, 2, 9, OptionalLong.empty(), "1", 1));
        tracked.addAll(read(3, 2, OptionalLong.of(1), null, 0));
        assertEquals(List.of("t=4 n7: read of x at index 0 missed its own write at index 1, acknowledged before it sent"
                + " the query"), RaftInvariants.violations(tracked, 3));
        Reads.Outcome outcome = Reads.of(tracked).getLast();
        assertEquals(new Reads.Before(1, 0, true), outcome.before());
        assertTrue(outcome.missedOwnWrite());
        // Untracked, the same read is measured, not a violation.
        var untracked = new ArrayList<>(write);
        untracked.addAll(read(3, 2, OptionalLong.empty(), null, 0));
        assertEquals(List.of(), RaftInvariants.violations(untracked, 3));
        assertTrue(Reads.of(untracked).getFirst().missedOwnWrite());
        // A query sent before the success was heard need not see the write: the trace's order decides.
        var early = new ArrayList<TraceEvent>();
        early.add(write.getFirst());
        early.addAll(read(2, 2, OptionalLong.of(0), null, 0).subList(0, 1));
        early.add(write.getLast());
        early.addAll(read(3, 2, OptionalLong.of(0), null, 0).subList(1, 3));
        assertEquals(List.of(), RaftInvariants.violations(early, 3));
        assertEquals(new Reads.Before(0, 0, true), Reads.of(early).getFirst().before());
        // A read is judged by the attempt that was answered: n7 sends a query at t=2 with nothing seen, hears of its
        // write, sends the read again at t=4 (sequence 3, seen 1), and the first attempt's answer, from index 0,
        // completes the read at t=5. That attempt promised nothing about index 1, so this is not a violation.
        var retried = new ArrayList<TraceEvent>();
        retried.add(write.getFirst());
        retried.addAll(read(2, 2, OptionalLong.of(0), null, 0).subList(0, 1));
        retried.add(write.getLast());
        retried.addAll(read(4, 3, OptionalLong.of(1), null, 0).subList(0, 1));
        var late = new SimTime(5);
        retried.add(new TraceEvent.Delivered(late, new Message(5, N2, N7, new SimTime(3), QueryReply.answer(2, null, 0,
                null))));
        retried.add(new TraceEvent.Observed(late, N7, new QueryAnswered("x", null, 0, ReadMode.SERIALIZABLE, 2, 2)));
        assertEquals(List.of(), RaftInvariants.violations(retried, 3));
        assertEquals(new Reads.Before(0, 0, true), Reads.of(retried).getFirst().before());
        // A read answered from index 5, then a query sent after it answered from index 3: the client saw the state go
        // back.
        var back = new ArrayList<>(write);
        back.addAll(read(3, 2, OptionalLong.of(1), "1", 5));
        back.addAll(read(5, 3, OptionalLong.of(5), "1", 3));
        assertEquals(List.of("t=6 n7: read of x at index 3 went back from index 5, read before it sent the query"),
                RaftInvariants.violations(back, 3));
        assertTrue(Reads.of(back).getLast().wentBackward());
        // What a client has read is the highest index of its answers, not the latest: after reads at 5 and then 3, a
        // read at 4 still went back from 5.
        var twice = new ArrayList<>(back);
        twice.addAll(read(7, 4, OptionalLong.of(5), "1", 4));
        assertEquals(List.of("t=6 n7: read of x at index 3 went back from index 5, read before it sent the query",
                "t=8 n7: read of x at index 4 went back from index 5, read before it sent the query"),
                RaftInvariants.violations(twice, 3));
        // Likewise its own writes: with a window, y=2 (index 2) may be acknowledged before x=1 (index 1); a read sent
        // after both is held to index 2, not to the write acknowledged last.
        var outOfOrder = new ArrayList<TraceEvent>(List.of(write.getFirst(),
                new TraceEvent.Observed(new SimTime(1), N1, new EntryApplied(2, 1, "y=2", new RequestId(N7, 5), false)),
                new TraceEvent.Observed(new SimTime(2), N7, new CommandCompleted("y=2", 1)),
                new TraceEvent.Observed(new SimTime(3), N7, new CommandCompleted("x=1", 1))));
        outOfOrder.addAll(read(4, 6, OptionalLong.of(2), "1", 1));
        assertEquals(List.of("t=5 n7: read of x at index 1 missed its own write at index 2, acknowledged before it sent"
                + " the query"), RaftInvariants.violations(outOfOrder, 3));
    }

    /**
     * n7's query {@code sequence} sent to n2 at {@code tick} carrying {@code seen}, answered {@code value} from
     * {@code index} at {@code tick + 1}: the send, the delivery, and the client's observation.
     */
    private static List<TraceEvent> read(long tick, long sequence, OptionalLong seen, String value, long index) {
        return read(N7, tick, sequence, seen, value, index);
    }

    /** The same for {@code client}. */
    private static List<TraceEvent> read(NodeId client, long tick, long sequence, OptionalLong seen, String value,
            long index) {
        var sent = new SimTime(tick);
        var answered = new SimTime(tick + 1);
        return List.of(
                new TraceEvent.Sent(sent, new Message(2 * sequence, client, N2, sent,
                        new ClientQuery(sequence, "x", ReadMode.SERIALIZABLE, seen))),
                new TraceEvent.Delivered(answered, new Message(2 * sequence + 1, N2, client, answered,
                        QueryReply.answer(sequence, value, index, null))),
                new TraceEvent.Observed(answered, client, new QueryAnswered("x", value, index, ReadMode.SERIALIZABLE,
                        tick, 1)));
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

    private void trackingClientsNeverMissWhatTheySawUnderFaults() {
        // Five servers in regions abbaa, near 1 and far 6. Five tracking clients, n6 to n10, one per read mode (local,
        // read-index, follower at n3, serializable at n4 with FIFO order and a window of 3, and serializable at n5),
        // each handed from t=30 ten writes of its own key, each followed by a read of it, and an extra writer n11 that
        // tracks nothing, writing y. n4, the FIFO client's home, is down from t=100 to t=104, then recovers with nothing
        // applied; at t=180 the leader of that tick is cut off with n2 and n7 until t=260. Over seeds, jitter, and loss
        // in the four PreVote/CheckQuorum configurations, and with PreVote, a lease bound, lease reads instead of local
        // ones, and drift: no violation, so no tracking client's read missed its own acknowledged write or went back
        // from an answer it had heard before it sent the query. The FIFO client's reads also see every write it issued
        // before its latest acknowledged one (FIFO order, ADR-0028, and what it had seen, ADR-0036). Some reads were held.
        long held = 0;
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        var configs = List.of(new RaftConfig(20, 40, 8), new RaftConfig(20, 40, 8).withPreVote(true),
                new RaftConfig(20, 40, 8).withCheckQuorum(true),
                new RaftConfig(20, 40, 8).withPreVote(true).withCheckQuorum(true),
                new RaftConfig(20, 40, 8).withPreVote(true).withLeaseBound(1100));
        for (RaftConfig config : configs) {
            for (long seed = 1; seed <= 4; seed++) {
                int loss = seed % 2 == 0 ? 100 : 0;
                int drift = config.leaseBound() > 0 ? 300 : 0;
                var conditions = new NetworkConditions(seed, seed % 3, loss, drift, 0);
                ReadMode first = config.leaseBound() > 0 ? ReadMode.LEASE : ReadMode.LOCAL;
                var base = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 30, 40).withSeen(true);
                var policies = List.of(base.withReads(first), base, base.readingAt(new NodeId(3)),
                        base.readingAt(new NodeId(4), ReadMode.SERIALIZABLE).withWindow(3).withFifo(true),
                        base.readingAt(new NodeId(5), ReadMode.SERIALIZABLE));
                var clients = new TreeMap<NodeId, RaftClient>();
                for (int i = 0; i < policies.size(); i++) {
                    var operations = new ArrayList<String>();
                    for (int write = 1; write <= 10; write++) {
                        operations.add("k" + i + "=" + write);
                        operations.add("?k" + i);
                    }
                    clients.put(new NodeId(6 + i), new RaftClient(servers, operations, policies.get(i)));
                }
                var writes = new ArrayList<String>();
                for (int write = 1; write <= 10; write++) {
                    writes.add("y=" + write);
                }
                clients.put(new NodeId(11), new RaftClient(servers, writes, ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE,
                        30, 40)));
                var cluster = RaftCluster.withClients(Mesh.placed(1, "abbaa", 6).topology(11, 5), config, conditions,
                        clients);
                var network = cluster.network();
                network.scheduleCrash(new SimTime(100), new NodeId(4));
                network.scheduleRecover(new SimTime(104), new NodeId(4));
                network.runUntil(new SimTime(180), 200_000);
                NodeId leader = cluster.currentLeader().orElse(new NodeId(1));
                network.schedulePartition(new SimTime(180), new TreeSet<>(List.of(leader, new NodeId(2), new NodeId(7))));
                network.scheduleHeal(new SimTime(260));
                network.runUntil(new SimTime(700), 200_000);
                // Drift 300 breaks a bound of 1100 at will, so a lease read may be stale (ADR-0024, ADR-0029): the
                // monitor may report that, and only that, for the lease reader n6; never a client that missed what it saw.
                assertEquals(List.of(), cluster.violations().stream()
                        .filter(violation -> !(config.leaseBound() > 0 && violation.contains(" n6: linearizable read of ")))
                        .toList());
                List<Reads.Outcome> reads = Reads.of(network.trace());
                assertTrue(reads.stream().allMatch(Reads.Outcome::valueMatches));
                assertTrue(reads.stream().noneMatch(read -> read.missedOwnWrite() || read.wentBackward()));
                if (loss == 0) {
                    assertEquals(50, reads.size());
                }
                assertFifoReadsSeeEveryEarlierWrite(network.trace(), new NodeId(9), clients.get(new NodeId(9)));
                held += network.trace().stream()
                        .filter(event -> event instanceof TraceEvent.Observed(_, _, QueryHeld _)).count();
            }
        }
        assertTrue(held > 0);
    }

    /**
     * ADR-0036 on top of ADR-0028: with FIFO order, every answered read of {@code client} is served at or above the
     * first execution of every write the client issued before the latest write whose success it had heard when it sent
     * the query that was answered.
     */
    private static void assertFifoReadsSeeEveryEarlierWrite(List<TraceEvent> trace, NodeId id, RaftClient client) {
        List<String> operations = client.operations();
        var firstExecution = new TreeMap<String, Long>();
        int latestAcknowledged = -1;
        var latestWhenSent = new TreeMap<Long, Integer>();
        long answering = 0;
        for (TraceEvent event : trace) {
            switch (event) {
                case TraceEvent.Observed(_, _, EntryApplied applied) when applied.executed() && applied.request() != null
                        && applied.request().client().equals(id) -> firstExecution.merge(applied.command(),
                                applied.index(), Math::min);
                case TraceEvent.Observed(_, NodeId node, CommandCompleted completed) when node.equals(id) ->
                        latestAcknowledged = Math.max(latestAcknowledged, operations.indexOf(completed.command()));
                case TraceEvent.Sent(_, Message(_, NodeId source, _, _, ClientQuery query)) when source.equals(id) ->
                        latestWhenSent.put(query.sequence(), latestAcknowledged);
                case TraceEvent.Delivered(_, Message(_, _, NodeId destination, _, QueryReply reply))
                        when destination.equals(id) && reply.answered() -> answering = reply.sequence();
                case TraceEvent.Observed(_, NodeId node, QueryAnswered read) when node.equals(id) -> {
                    int latest = latestWhenSent.getOrDefault(answering, -1);
                    for (int position = 0; position <= latest; position++) {
                        Long index = firstExecution.get(operations.get(position));
                        if (!RaftClient.isRead(operations.get(position)) && index != null) {
                            assertEquals("read at " + read.index() + " sees " + operations.get(position) + " at "
                                    + index, "read at " + Math.max(read.index(), index) + " sees "
                                    + operations.get(position) + " at " + index);
                        }
                    }
                }
                default -> { }
            }
        }
    }
}
