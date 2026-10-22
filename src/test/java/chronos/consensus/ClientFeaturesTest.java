package chronos.consensus;

import chronos.consensus.RaftNodeTest.Cluster;
import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.consensus.RaftNodeTest.cluster;
import static chronos.consensus.RaftNodeTest.receivedOfKind;
import static chronos.testing.TestSupport.*;

/** ADR-0022: one real RaftNode (n1) serving follower reads, as a follower or as the leader, against scripted peers. */
public final class ClientFeaturesTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N5 = new NodeId(5);
    private static final List<NodeId> THREE = List.of(N1, N2, N3);
    /** n1 times out after 20 to 40 ticks; a follower's read-index request waits 20. */
    private static final RaftConfig FOLLOWING = new RaftConfig(20, 40, 10);
    /** n1 times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);
    private static final LogEntry NOOP_1 = new LogEntry(1, RaftNode.NOOP);

    public static List<TestCase> cases() {
        var suite = new ClientFeaturesTest();
        return List.of(
                new TestCase("ClientFeaturesTest.followerAsksForAReadIndexAndAnswersOnceItHasApplied", suite::followerAsksForAReadIndexAndAnswersOnceItHasApplied),
                new TestCase("ClientFeaturesTest.followerRefusesWithoutALeaderAGrantOrAnAnswer", suite::followerRefusesWithoutALeaderAGrantOrAnAnswer),
                new TestCase("ClientFeaturesTest.leaderHoldsAReadIndexRequestLikeItsOwnQuery", suite::leaderHoldsAReadIndexRequestLikeItsOwnQuery),
                new TestCase("ClientFeaturesTest.leaderRefusesRequestsItCanNoLongerServe", suite::leaderRefusesRequestsItCanNoLongerServe)
        );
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

    private static RaftNode server(RaftConfig config) {
        return new RaftNode(config, THREE);
    }

    private static Planned query(long at, long sequence) {
        return new Planned(at, N1, new ClientQuery(sequence, "x", ReadMode.FOLLOWER));
    }

    private static Planned grant(long at, NodeId client, long sequence, long readIndex) {
        return new Planned(at, N1, new RaftMessage.ReadIndexReply(1, new RequestId(client, sequence), true, readIndex));
    }

    /** n2 leads term 1 from t=2: its no-op at index 1, uncommitted, then heartbeats at t=11, 21, and 31. */
    private static List<Planned> leadingN2(Planned... then) {
        var plan = new ArrayList<Planned>();
        plan.add(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(NOOP_1), 0)));
        for (long at : new long[] {11, 21, 31}) {
            plan.add(new Planned(at, N1, new RaftMessage.AppendEntries(1, 1, 1, List.of(), 0)));
        }
        plan.addAll(List.of(then));
        return plan;
    }

    /** The ticks at which n1's {@code timer} fired. */
    private static List<Long> fired(Cluster cluster, String timer) {
        var ticks = new ArrayList<Long>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.TimerFired(SimTime time, NodeId node, String name)
                    && node.equals(N1) && name.equals(timer)) {
                ticks.add(time.ticks());
            }
        }
        return ticks;
    }

    private static void run(Cluster cluster, long until) {
        cluster.network().runUntil(new SimTime(until), 10_000);
    }

    private void followerAsksForAReadIndexAndAnswersOnceItHasApplied() {
        // n4's query reaches n1 at t=4, so n1 asks its leader n2 for a read index. n5's two queries arrive while
        // that request is out (t=5, t=6): they wait, and go out together, named after the first, once n2 grants
        // the first at t=7. That grant (index 2) is ahead of n1, which answers n4 only after applying index 2 at
        // t=9 (step 4). The second grant arrives at t=10, already applied: both of n5's queries are answered.
        var write = new LogEntry(1, "x=1");
        var cluster = cluster(5, server(FOLLOWING), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(NOOP_1), 0)),
                        grant(6, N4, 1, 2),
                        new Planned(8, N1, new RaftMessage.AppendEntries(1, 1, 1, List.of(write), 2)),
                        grant(9, N5, 1, 2)),
                N4, List.of(query(3, 1)),
                N5, List.of(query(4, 1), query(5, 2))));
        run(cluster, 9);
        assertEquals(List.of("t=5 ReadIndex[term=1, read=n4#1]", "t=8 ReadIndex[term=1, read=n5#1]"),
                receivedOfKind(cluster, N2, "ReadIndex"));
        assertEquals(List.of(), receivedOfKind(cluster, N4, "QueryReply"));
        run(cluster, 12);
        assertEquals(List.of("t=10 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n2]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(List.of("t=11 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n2]",
                "t=11 QueryReply[sequence=2, answered=true, value=1, index=2, leaderHint=n2]"),
                receivedOfKind(cluster, N5, "QueryReply"));
        assertEquals(List.of(), fired(cluster, RaftNode.READ_INDEX_TIMER));
        // A snapshot can reach the read index too: granted index 3 at t=7, installed at t=9, answered then.
        var installed = cluster(5, server(FOLLOWING), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(NOOP_1), 0)),
                        grant(6, N4, 1, 3),
                        new Planned(8, N1, new RaftMessage.InstallSnapshot(1, Snapshot.of(3, 1, Map.of("x", "5"),
                                Map.of(), 2)))),
                N4, List.of(query(3, 1))));
        run(installed, 12);
        assertEquals(List.of("t=10 QueryReply[sequence=1, answered=true, value=5, index=3, leaderHint=n2]"),
                receivedOfKind(installed, N4, "QueryReply"));
        // A grant stays valid after a new leader: n3 leads term 2 from t=6, and n2's grant of term 1 arrives at t=8.
        var moved = cluster(5, server(FOLLOWING), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(NOOP_1), 0)),
                        grant(7, N4, 1, 1)),
                N3, List.of(new Planned(5, N1, new RaftMessage.AppendEntries(2, 1, 1,
                        List.of(new LogEntry(2, RaftNode.NOOP)), 2))),
                N4, List.of(query(3, 1), query(12, 2))));
        run(moved, 10);
        assertEquals(List.of("t=9 QueryReply[sequence=1, answered=true, value=null, index=2, leaderHint=n3]"),
                receivedOfKind(moved, N4, "QueryReply"));
        // The next query goes to the new leader, in the new term.
        run(moved, 15);
        assertEquals(List.of("t=14 ReadIndex[term=2, read=n4#2]"), receivedOfKind(moved, N3, "ReadIndex"));
    }

    private void followerRefusesWithoutALeaderAGrantOrAnAnswer() {
        // Without a leader, at once, and with no hint.
        var alone = cluster(5, server(FOLLOWING), plans(N4, List.of(query(1, 1))));
        run(alone, 4);
        assertEquals(List.of("t=3 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]"),
                receivedOfKind(alone, N4, "QueryReply"));
        assertEquals(List.of(), receivedOfKind(alone, N2, "ReadIndex"));
        // When the leader refuses the read index, with the leader as hint.
        var refused = cluster(5, server(FOLLOWING), plans(
                N2, leadingN2(new Planned(6, N1, new RaftMessage.ReadIndexReply(1, new RequestId(N4, 1), false, 0))),
                N4, List.of(query(3, 1))));
        run(refused, 9);
        assertEquals(List.of("t=8 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=n2]"),
                receivedOfKind(refused, N4, "QueryReply"));
        // Unanswered for 20 ticks (t=4 to t=24): refused, and the query that waited goes out in a new request. The
        // late grant of the first request (t=27) changes nothing.
        var silent = cluster(5, server(FOLLOWING), plans(
                N2, leadingN2(grant(26, N4, 1, 0)),
                N4, List.of(query(3, 1)),
                N5, List.of(query(5, 1))));
        run(silent, 30);
        assertEquals(List.of(24L), fired(silent, RaftNode.READ_INDEX_TIMER));
        assertEquals(List.of("t=25 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=n2]"),
                receivedOfKind(silent, N4, "QueryReply"));
        assertEquals(List.of("t=5 ReadIndex[term=1, read=n4#1]", "t=25 ReadIndex[term=1, read=n5#1]"),
                receivedOfKind(silent, N2, "ReadIndex"));
        assertEquals(List.of(), receivedOfKind(silent, N5, "QueryReply"));
        // A crash loses the request out and the reads waiting (t=6); after the recovery (t=7) and n2's next
        // heartbeat (t=12), a new query gets a request of its own.
        var crashed = cluster(5, server(FOLLOWING), plans(
                N2, leadingN2(),
                N4, List.of(query(3, 1), query(14, 2)),
                N5, List.of(query(5, 1))));
        crashed.network().scheduleCrash(new SimTime(6), N1);
        crashed.network().scheduleRecover(new SimTime(7), N1);
        run(crashed, 17);
        assertEquals(List.of("t=5 ReadIndex[term=1, read=n4#1]", "t=16 ReadIndex[term=1, read=n4#2]"),
                receivedOfKind(crashed, N2, "ReadIndex"));
        assertEquals(List.of(), receivedOfKind(crashed, N5, "QueryReply"));
        // n3's vote request of term 2 (t=7) leaves n1 without a leader while its request is still out: a query
        // arriving then (t=9) is refused at once, not queued behind that request.
        var leaderless = cluster(5, server(FOLLOWING), plans(
                N2, leadingN2(),
                N3, List.of(new Planned(6, N1, new RaftMessage.RequestVote(2, 1, 1))),
                N4, List.of(query(3, 1)),
                N5, List.of(query(8, 1))));
        run(leaderless, 12);
        assertEquals(List.of("t=10 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]"),
                receivedOfKind(leaderless, N5, "QueryReply"));
        // n1 asks n2 for n4's read at t=3, and n5's query waits (t=5). n1 times out at t=8 and n2's vote makes it
        // leader at once. When its read-index timer gives the request up (t=9), the leader refuses both reads,
        // with itself as the hint, instead of asking itself.
        var elected = cluster(5, server(PROMPT), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(NOOP_1), 0)),
                        new Planned(7, N1, new RaftMessage.VoteReply(2, true))),
                N4, List.of(query(2, 1)),
                N5, List.of(query(4, 1))));
        run(elected, 11);
        assertEquals(Role.LEADER, elected.subject().state().role());
        assertEquals(List.of(9L), fired(elected, RaftNode.READ_INDEX_TIMER));
        assertEquals(List.of("t=10 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=n1]"),
                receivedOfKind(elected, N4, "QueryReply"));
        assertEquals(List.of("t=10 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=n1]"),
                receivedOfKind(elected, N5, "QueryReply"));
    }

    private void leaderHoldsAReadIndexRequestLikeItsOwnQuery() {
        // n1 leads term 1 from t=7. n3's read-index request and n4's follower-mode query reach it at t=9, before
        // anything of its term has committed. n2's acknowledgement at t=10 commits the no-op and starts one probe
        // round for both; n2's echo at t=12 makes a majority, so n3 gets the read index 1 and n4 its answer.
        var cluster = cluster(5, server(PROMPT), plans(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(9, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(11, N1, new RaftMessage.AppendReply(1, true, 1, 1))),
                N3, List.of(new Planned(8, N1, new RaftMessage.ReadIndex(1, new RequestId(N5, 4)))),
                N4, List.of(query(8, 1))));
        run(cluster, 11);
        assertEquals(List.of(), receivedOfKind(cluster, N3, "ReadIndexReply"));
        run(cluster, 14);
        assertEquals(List.of("t=13 ReadIndexReply[term=1, read=n5#4, granted=true, readIndex=1]"),
                receivedOfKind(cluster, N3, "ReadIndexReply"));
        assertEquals(List.of("t=13 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertFalse(receivedOfKind(cluster, N2, "AppendEntries").stream().anyMatch(line -> line.contains("probe=2")));
        // The read index is the commit index when the probe round started (1), even if a write appended meanwhile
        // (n4's x=1 at index 2) commits before the round is confirmed: n2 acknowledges it at t=12, and echoes the
        // round at t=13.
        var moving = cluster(5, server(PROMPT), plans(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(9, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(11, N1, new RaftMessage.AppendReply(1, true, 2)),
                        new Planned(12, N1, new RaftMessage.AppendReply(1, true, 2, 1))),
                N3, List.of(new Planned(8, N1, new RaftMessage.ReadIndex(1, new RequestId(N5, 4)))),
                N4, List.of(new Planned(9, N1, new ClientRequest(1, "x=1")))));
        run(moving, 15);
        assertEquals(2L, moving.subject().commitIndex());
        assertEquals(List.of("t=14 ReadIndexReply[term=1, read=n5#4, granted=true, readIndex=1]"),
                receivedOfKind(moving, N3, "ReadIndexReply"));
    }

    private void leaderRefusesRequestsItCanNoLongerServe() {
        // The request waits for a commit when n2's vote request of term 5 deposes n1 at t=11: refused in term 5.
        // A later request from term 1 is refused too, with the newer term.
        var cluster = cluster(5, server(PROMPT), plans(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(10, N1, new RaftMessage.RequestVote(5, 0, 0))),
                N3, List.of(new Planned(8, N1, new RaftMessage.ReadIndex(1, new RequestId(N5, 4))),
                        new Planned(13, N1, new RaftMessage.ReadIndex(1, new RequestId(N5, 6))))));
        run(cluster, 16);
        assertEquals(List.of("t=12 ReadIndexReply[term=5, read=n5#4, granted=false, readIndex=0]",
                "t=15 ReadIndexReply[term=5, read=n5#6, granted=false, readIndex=0]"),
                receivedOfKind(cluster, N3, "ReadIndexReply"));
        // A leader refuses a request from an earlier term: n1's first election (t=6) gets no vote, its second
        // (t=12) makes it leader of term 2 at t=13, and n3's request of term 1 reaches it at t=15.
        var later = cluster(5, server(PROMPT), plans(
                N2, List.of(new Planned(12, N1, new RaftMessage.VoteReply(2, true))),
                N3, List.of(new Planned(14, N1, new RaftMessage.ReadIndex(1, new RequestId(N5, 4))))));
        run(later, 17);
        assertEquals(Role.LEADER, later.subject().state().role());
        assertEquals(List.of("t=16 ReadIndexReply[term=2, read=n5#4, granted=false, readIndex=0]"),
                receivedOfKind(later, N3, "ReadIndexReply"));
        // A transferring leader takes no client operations, and no read-index request either.
        var transferring = cluster(5, server(PROMPT), plans(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true))),
                N3, List.of(new Planned(8, N1, new RaftMessage.ReadIndex(1, new RequestId(N5, 4))))));
        transferring.network().scheduleInput(new SimTime(8), N1, new TransferLeadership(N2));
        run(transferring, 10);
        assertEquals(List.of("t=10 ReadIndexReply[term=1, read=n5#4, granted=false, readIndex=0]"),
                receivedOfKind(transferring, N3, "ReadIndexReply"));
        // Messages that cannot be.
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.ReadIndex(0, new RequestId(N5, 1)));
        assertThrows(NullPointerException.class, () -> new RaftMessage.ReadIndex(1, null));
        assertThrows(NullPointerException.class, () -> new RaftMessage.ReadIndexReply(1, null, false, 0));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.ReadIndexReply(1, new RequestId(N5, 1), false, 3));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.ReadIndexReply(1, new RequestId(N5, 1), true, -1));
    }
}
