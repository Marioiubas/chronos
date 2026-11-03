package chronos.consensus;

import chronos.consensus.RaftNodeTest.Cluster;
import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Mesh;
import chronos.network.MessageBody;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.consensus.RaftNodeTest.cluster;
import static chronos.consensus.RaftNodeTest.receivedOfKind;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0035: serializable reads, answered at once by the client's home server from its own state machine, whatever
 * its role. One real RaftNode (n1) with scripted peers (n2, n3) and a scripted client (n4), as in
 * {@link RaftNodeTest}, every link latency 1; a real client against scripted servers, as in {@link RaftClientTest};
 * hand-built traces for the monitor; and real clusters on a mesh with regions under faults.
 */
public final class SerializableReadTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final List<NodeId> SERVERS = List.of(N1, N2, N3);
    /** n1 times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);

    public static List<TestCase> cases() {
        var suite = new SerializableReadTest();
        return List.of(
                new TestCase("SerializableReadTest.anyServerAnswersAtOnceFromItsOwnState", suite::anyServerAnswersAtOnceFromItsOwnState),
                new TestCase("SerializableReadTest.aNewLeaderAnswersBeforeItsNoOpCommits", suite::aNewLeaderAnswersBeforeItsNoOpCommits),
                new TestCase("SerializableReadTest.aTransferringLeaderAnswersWithItsTargetAsHint", suite::aTransferringLeaderAnswersWithItsTargetAsHint),
                new TestCase("SerializableReadTest.aFollowerWithoutALeaderOrHalfwayThroughASnapshotAnswersToo", suite::aFollowerWithoutALeaderOrHalfwayThroughASnapshotAnswersToo),
                new TestCase("SerializableReadTest.serversOutsideTheirMembershipAnswerToo", suite::serversOutsideTheirMembershipAnswerToo),
                new TestCase("SerializableReadTest.aClientReadsAtItsHomeAndRetriesAtTheNextServer", suite::aClientReadsAtItsHomeAndRetriesAtTheNextServer),
                new TestCase("SerializableReadTest.theModeReadsAtAHomeAndIsNotLinearizable", suite::theModeReadsAtAHomeAndIsNotLinearizable),
                new TestCase("SerializableReadTest.staleSerializableReadsAreMeasuredNotViolations", suite::staleSerializableReadsAreMeasuredNotViolations),
                new TestCase("SerializableReadTest.serializableReadersKeepEveryInvariantUnderFaults", suite::serializableReadersKeepEveryInvariantUnderFaults)
        );
    }

    private static Planned at(long at, MessageBody body) {
        return new Planned(at, N1, body);
    }

    private void anyServerAnswersAtOnceFromItsOwnState() {
        // t=2: n2's AppendEntries of term 1 (sent at 1) gives n1 x=1 at index 1 with commit 1; n1 follows n2 and
        // applies it, its election timer due at t=8. t=3: a serializable read of x is answered at once, with n2 as
        // hint. t=4: a ReadIndex read is refused, as a follower refuses one. t=5: a read of y finds no value. t=8: n1
        // times out and stands for term 2 with no leader; t=9: it still answers, with no hint.
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(1, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "x=1")), 1))),
                N4, List.of(at(2, new ClientQuery(1, "x", ReadMode.SERIALIZABLE)),
                        at(3, new ClientQuery(2, "x", ReadMode.READ_INDEX)),
                        at(4, new ClientQuery(3, "y", ReadMode.SERIALIZABLE)),
                        at(8, new ClientQuery(4, "x", ReadMode.SERIALIZABLE)))));
        cluster.network().runUntil(new SimTime(12), 1000);
        assertEquals(List.of("t=4 QueryReply[sequence=1, answered=true, value=1, index=1, leaderHint=n2]",
                "t=5 QueryReply[sequence=2, answered=false, value=null, index=0, leaderHint=n2]",
                "t=6 QueryReply[sequence=3, answered=true, value=null, index=1, leaderHint=n2]",
                "t=10 QueryReply[sequence=4, answered=true, value=1, index=1, leaderHint=null]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(Role.CANDIDATE, cluster.subject().state().role());
        assertEquals(2L, cluster.subject().state().term());
    }

    private void aNewLeaderAnswersBeforeItsNoOpCommits() {
        // t=6: n1 stands for term 1; n2's vote (sent at 6) elects it at t=7 with its no-op at index 1, which nobody
        // acknowledges. t=8: a serializable read is answered at once from index 0; a ReadIndex read waits for the
        // no-op's commit (Ongaro's step 1), which never comes.
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(6, new RaftMessage.VoteReply(1, true))),
                N4, List.of(at(7, new ClientQuery(1, "x", ReadMode.SERIALIZABLE)),
                        at(7, new ClientQuery(2, "x", ReadMode.READ_INDEX)))));
        cluster.network().runUntil(new SimTime(12), 1000);
        assertEquals(Role.LEADER, cluster.subject().state().role());
        assertEquals(List.of("t=9 QueryReply[sequence=1, answered=true, value=null, index=0, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    private void aTransferringLeaderAnswersWithItsTargetAsHint() {
        // n2's vote (sent at 6) elects n1 at t=7; n2's reply (sent at 8, at t=9) shows it stores the no-op, so n1
        // commits and applies it at index 1, and n2 is caught up. At t=10 n1 is asked to hand over to n2: it sends
        // TimeoutNow at once (at n2 at t=11) and, until the transfer ends, refuses clients with n2 as its hint
        // (ADR-0019). The queries n4 sends at 11 reach n1 at 12: the serializable one is answered at once from index 1
        // with the target n2 as hint, the ReadIndex one refused with n2 (both at n4 at t=13). n2 never stands, so the
        // transfer aborts after the minimum timeout, at t=16, and n1 still leads term 1.
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(6, new RaftMessage.VoteReply(1, true)), at(8, new RaftMessage.AppendReply(1, true, 1))),
                N4, List.of(at(11, new ClientQuery(1, "x", ReadMode.SERIALIZABLE)),
                        at(11, new ClientQuery(2, "x", ReadMode.READ_INDEX)))));
        cluster.network().scheduleInput(new SimTime(10), N1, new TransferLeadership(N2));
        cluster.network().runUntil(new SimTime(18), 1000);
        assertEquals(List.of("t=11 TimeoutNow[term=1]"), receivedOfKind(cluster, N2, "TimeoutNow"));
        assertEquals(List.of("t=13 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n2]",
                "t=13 QueryReply[sequence=2, answered=false, value=null, index=0, leaderHint=n2]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
    }

    private void aFollowerWithoutALeaderOrHalfwayThroughASnapshotAnswersToo() {
        // ADR-0035 item 7, "whatever its role": t=2, n1 has just started, follows nobody, and has applied nothing; a
        // serializable read is answered at once from index 0 with no hint (at n4 at t=3). t=3: the first chunk of n2's
        // snapshot at 6 (records 0-1 of five; ADR-0034) makes n1 follow n2 and hold part of the snapshot, which it does
        // not apply until the last chunk; a read at t=4 is answered from index 0 again, now with n2 as hint (at n4 at
        // t=5). t=6: the last chunk (records 2-4) completes and installs the snapshot; a read at t=7 sees a=1 at index 6
        // (at n4 at t=8).
        Snapshot five = Snapshot.of(6, 1, Map.of("a", "1", "b", "2", "c", "3", "d", "4", "e", "5"), Map.of(), 6);
        var cluster = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(2, new RaftMessage.InstallSnapshot(1, five.slice(0, 2), 0, false)),
                        at(5, new RaftMessage.InstallSnapshot(1, five.slice(2, 5), 2, true))),
                N4, List.of(at(1, new ClientQuery(1, "a", ReadMode.SERIALIZABLE)),
                        at(3, new ClientQuery(2, "a", ReadMode.SERIALIZABLE)),
                        at(6, new ClientQuery(3, "a", ReadMode.SERIALIZABLE)))));
        cluster.network().runUntil(new SimTime(9), 1000);
        assertEquals(List.of("t=3 QueryReply[sequence=1, answered=true, value=null, index=0, leaderHint=null]",
                "t=5 QueryReply[sequence=2, answered=true, value=null, index=0, leaderHint=n2]",
                "t=8 QueryReply[sequence=3, answered=true, value=1, index=6, leaderHint=n2]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(6L, cluster.subject().appliedIndex());
    }

    private void serversOutsideTheirMembershipAnswerToo() {
        // ADR-0035 item 7 and the plan's b.4: a spare never added (its bootstrap membership is empty) answers a
        // serializable read at once from its state at index 0, with no hint (sent at 1, at n4 at t=3). A server removed
        // by a committed configuration entry, still running, answers from what it applied: n2, leading term 1, sends n1
        // x=1 and a configuration of n2 and n3 with commit 2 (sent at 1, applied at t=2); a read sent at 3 sees x=1 at
        // index 2, with n2 as hint (at n4 at t=5).
        var spare = cluster(4, new RaftNode(PROMPT, SERVERS, Membership.EMPTY, List.of()), Map.of(
                N4, List.of(at(1, new ClientQuery(1, "x", ReadMode.SERIALIZABLE)))));
        spare.network().runUntil(new SimTime(4), 1000);
        assertEquals(List.of("t=3 QueryReply[sequence=1, answered=true, value=null, index=0, leaderHint=null]"),
                receivedOfKind(spare, N4, "QueryReply"));
        var removed = cluster(4, new RaftNode(PROMPT, SERVERS), Map.of(
                N2, List.of(at(1, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "x=1"),
                        LogEntry.configuration(1, Membership.of(List.of(N2, N3)))), 2))),
                N4, List.of(at(3, new ClientQuery(1, "x", ReadMode.SERIALIZABLE)))));
        removed.network().runUntil(new SimTime(6), 1000);
        assertEquals(Membership.of(List.of(N2, N3)), removed.subject().membership());
        assertEquals(List.of("t=5 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n2]"),
                receivedOfKind(removed, N4, "QueryReply"));
    }

    private void aClientReadsAtItsHomeAndRetriesAtTheNextServer() {
        // The client n4 starts at t=1 with home n3 and a timeout of 5. Its first read goes to n3, which answers at t=2
        // with n2 as hint: the client's guess for writes. The write w goes to n2 (t=3) and succeeds (t=5). The second
        // read goes home again (t=5) and is not answered; at t=10 the client sends it, with a new number, to the server
        // after n3, n1, which answers without a hint. A client that sent its reads to its guess would ask n1 first.
        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 5).readingAt(N3, ReadMode.SERIALIZABLE);
        var setup = RaftClientTest.setup(4, new RaftClient(SERVERS, List.of("?x", "w", "?x"), policy), Map.of(
                N3, List.of(new RaftClientTest.Planned(2, N4, QueryReply.answer(1, "1", 4, N2))),
                N2, List.of(new RaftClientTest.Planned(4, N4, new ClientReply(2, true, N2))),
                N1, List.of(new RaftClientTest.Planned(11, N4, QueryReply.answer(4, "2", 6, null)))));
        setup.network().runUntil(new SimTime(13), 1000);
        assertEquals(List.of("n1 t=11 ClientQuery[sequence=4, key=x, mode=SERIALIZABLE]",
                "n2 t=4 ClientRequest[sequence=2, command=w]",
                "n3 t=2 ClientQuery[sequence=1, key=x, mode=SERIALIZABLE]",
                "n3 t=6 ClientQuery[sequence=3, key=x, mode=SERIALIZABLE]"), setup.requests());
        assertEquals(List.of("t=3 QueryAnswered[key=x, value=1, index=4, mode=SERIALIZABLE, invokedAt=1, attempts=1]",
                "t=5 CommandCompleted[command=w, attempts=1]",
                "t=12 QueryAnswered[key=x, value=2, index=6, mode=SERIALIZABLE, invokedAt=5, attempts=2]"), setup.notes());
    }

    private void theModeReadsAtAHomeAndIsNotLinearizable() {
        assertEquals("serializable", ReadMode.SERIALIZABLE.label());
        assertEquals(ReadMode.SERIALIZABLE, ReadMode.parse("serializable"));
        assertEquals(List.of(false, true, true, true, false),
                List.of(ReadMode.values()).stream().map(ReadMode::linearizable).toList());
        assertEquals(List.of(false, false, true, false, true),
                List.of(ReadMode.values()).stream().map(ReadMode::readsAtHome).toList());
        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 5);
        assertThrows(IllegalArgumentException.class, () -> policy.withReads(ReadMode.SERIALIZABLE));
        assertThrows(IllegalArgumentException.class,
                () -> new ClientPolicy(RaftClient.Mode.EXACTLY_ONCE, ReadMode.SERIALIZABLE, null, 1, 1, 5));
        assertThrows(IllegalArgumentException.class, () -> policy.readingAt(N2, ReadMode.LOCAL));
        assertEquals(N2, policy.readingAt(N2, ReadMode.SERIALIZABLE).home());
        assertEquals(ReadMode.SERIALIZABLE, policy.readingAt(N2, ReadMode.SERIALIZABLE).withWindow(4).readMode());
        assertEquals(ReadMode.FOLLOWER, policy.readingAt(N2).readMode());
    }

    private void staleSerializableReadsAreMeasuredNotViolations() {
        // x=1 by n9 at index 1, acknowledged at t=2. A read invoked at t=5 and served at index 0 missed it: stale, a
        // violation for a linearizable mode, measured for a serializable one; a wrong value is a violation for all.
        var writes = List.<TraceEvent>of(
                new TraceEvent.Observed(new SimTime(1), N1, new EntryApplied(1, 1, "x=1", new RequestId(new NodeId(9), 1), false)),
                new TraceEvent.Observed(new SimTime(2), new NodeId(9), new CommandCompleted("x=1", 1)));
        var serializable = read(6, null, 0, ReadMode.SERIALIZABLE);
        assertTrue(Reads.of(append(writes, serializable)).getFirst().stale());
        assertEquals(List.of(), RaftInvariants.violations(append(writes, serializable), 3));
        assertEquals(List.of("t=6 n7: linearizable read of x at index 0 missed a write acknowledged at index 1 before"
                + " it began"), RaftInvariants.violations(append(writes, read(6, null, 0, ReadMode.FOLLOWER)), 3));
        assertEquals(List.of("t=6 n7: read x=9 at index 1 where the log gives 1"),
                RaftInvariants.violations(append(writes, read(6, "9", 1, ReadMode.SERIALIZABLE)), 3));
    }

    /** Reader n7 hears x={@code value} at {@code index}, read in {@code mode} from t=5. */
    private static TraceEvent read(long tick, String value, long index, ReadMode mode) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(7), new QueryAnswered("x", value, index, mode, 5, 1));
    }

    private static List<TraceEvent> append(List<TraceEvent> trace, TraceEvent extra) {
        var copy = new ArrayList<>(trace);
        copy.add(extra);
        return copy;
    }

    private void serializableReadersKeepEveryInvariantUnderFaults() {
        // Five servers in regions abbaa, near 1 and far 6; a writer (with n1) is handed x=1..15, one every 25 ticks from
        // t=30, and three serializable readers (with n2, n3, n4) each a read of x every 15 ticks from t=40 to t=385.
        // n3, the second reader's home, is down from t=50 to t=90; at t=150 the leader of that tick is cut off with n2
        // and the first reader until t=230. Over seeds, jitter, and loss in the four PreVote/CheckQuorum
        // configurations: no violation (a stale answer is measured, not a violation), every answer matches the log at
        // its index, and without loss every read is answered. Some answers are stale.
        long stale = 0;
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        for (RaftConfig config : List.of(new RaftConfig(20, 40, 8), new RaftConfig(20, 40, 8).withPreVote(true),
                new RaftConfig(20, 40, 8).withCheckQuorum(true),
                new RaftConfig(20, 40, 8).withPreVote(true).withCheckQuorum(true))) {
            for (long seed = 1; seed <= 4; seed++) {
                int loss = seed % 2 == 0 ? 100 : 0;
                var conditions = new NetworkConditions(seed, seed % 3, loss);
                var clients = new TreeMap<NodeId, RaftClient>();
                clients.put(new NodeId(6), new RaftClient(servers, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE,
                        1, 40)));
                for (int reader = 1; reader <= 3; reader++) {
                    clients.put(new NodeId(6 + reader), new RaftClient(servers, List.of(),
                            ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 40).readingAt(servers.get(reader),
                                    ReadMode.SERIALIZABLE)));
                }
                var cluster = RaftCluster.withClients(Mesh.placed(1, "abbaa", 6).topology(9, 5), config, conditions,
                        clients);
                var network = cluster.network();
                for (int i = 1; i <= 15; i++) {
                    network.scheduleInput(new SimTime(5 + 25L * i), new NodeId(6), new ClientCommand("x=" + i));
                }
                for (long tick = 40; tick <= 385; tick += 15) {
                    for (int reader = 7; reader <= 9; reader++) {
                        network.scheduleInput(new SimTime(tick), new NodeId(reader), new ClientCommand("?x"));
                    }
                }
                network.scheduleCrash(new SimTime(50), new NodeId(3));
                network.scheduleRecover(new SimTime(90), new NodeId(3));
                network.runUntil(new SimTime(150), 100_000);
                NodeId leader = cluster.currentLeader().orElse(new NodeId(1));
                var side = new java.util.TreeSet<>(List.of(leader, new NodeId(2), new NodeId(7)));
                network.schedulePartition(new SimTime(150), side);
                network.scheduleHeal(new SimTime(230));
                network.runUntil(new SimTime(500), 100_000);
                assertEquals(List.of(), cluster.violations());
                List<Reads.Outcome> reads = Reads.of(network.trace());
                assertTrue(reads.stream().allMatch(Reads.Outcome::valueMatches));
                assertTrue(reads.stream().allMatch(read -> read.read().mode() == ReadMode.SERIALIZABLE));
                if (loss == 0) {
                    assertEquals(72, reads.size());
                }
                stale += reads.stream().filter(Reads.Outcome::stale).count();
            }
        }
        assertTrue(stale > 0);
    }
}
