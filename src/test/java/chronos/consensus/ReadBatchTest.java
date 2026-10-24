package chronos.consensus;

import chronos.consensus.RaftNodeTest.Cluster;
import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.MessageBody;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.consensus.RaftNodeTest.cluster;
import static chronos.consensus.RaftNodeTest.receivedOfKind;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0027: one probe round for many reads. One real RaftNode (n1) with scripted peers (n2, n3) and a
 * scripted client (n4), as in {@link RaftNodeTest}; the flag on {@link RaftConfig}; and five real
 * servers with clients under faults.
 *
 * <p>Common setup unless a case says otherwise: latency 1, so a message planned at {@code at} arrives at
 * {@code at + 1}. n1 times out at t=6; n2's vote planned at 6 makes it leader at t=7, with its no-op at
 * index 1 and heartbeats at t=7, 11, 15, 19, ...; n2's acknowledgement planned at 8 commits the no-op at
 * t=9. In one tick, n1's heartbeat timer (scheduled at t=7, then every 4 ticks) fires before deliveries
 * scheduled later for the same tick.
 */
public final class ReadBatchTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final List<NodeId> SERVERS = List.of(N1, N2, N3);
    /** n1 times out at exactly t=6 after any reset and heartbeats every 4 ticks as leader. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);
    private static final RaftConfig BATCHING = PROMPT.withBatchReads(true);

    public static List<TestCase> cases() {
        var suite = new ReadBatchTest();
        return List.of(
                new TestCase("ReadBatchTest.oneRoundServesTheReadsThatWaited", suite::oneRoundServesTheReadsThatWaited),
                new TestCase("ReadBatchTest.aWaitingFollowerRequestKeepsTheIndexItWasServedWith", suite::aWaitingFollowerRequestKeepsTheIndexItWasServedWith),
                new TestCase("ReadBatchTest.aLeaderThatStepsDownRefusesTheReadsWaitingForARound", suite::aLeaderThatStepsDownRefusesTheReadsWaitingForARound),
                new TestCase("ReadBatchTest.aCrashLosesTheReadsWaitingForARound", suite::aCrashLosesTheReadsWaitingForARound),
                new TestCase("ReadBatchTest.aTransferringLeaderServesTheReadsItAccepted", suite::aTransferringLeaderServesTheReadsItAccepted),
                new TestCase("ReadBatchTest.aLeaseReadDoesNotWaitButAFallbackDoes", suite::aLeaseReadDoesNotWaitButAFallbackDoes),
                new TestCase("ReadBatchTest.twoFollowersAndAQueryShareARound", suite::twoFollowersAndAQueryShareARound),
                new TestCase("ReadBatchTest.aSingleServerNeverWaits", suite::aSingleServerNeverWaits),
                new TestCase("ReadBatchTest.batchingOffChangesNothing", suite::batchingOffChangesNothing),
                new TestCase("ReadBatchTest.aLeaderAloneAnswersTheReadsThatWaitedForARound", suite::aLeaderAloneAnswersTheReadsThatWaitedForARound),
                new TestCase("ReadBatchTest.batchingIsAConfigurationFlagEveryChangeKeeps", suite::batchingIsAConfigurationFlagEveryChangeKeeps),
                new TestCase("ReadBatchTest.batchedReadsAreNeverStaleUnderFaults", suite::batchedReadsAreNeverStaleUnderFaults),
                new TestCase("ReadBatchTest.aLeaderAloneAnswersAReadQueuedBeforeTheShrinkOnce", suite::aLeaderAloneAnswersAReadQueuedBeforeTheShrinkOnce),
                new TestCase("ReadBatchTest.aLeaderElectedAgainServesNoReadItRefused", suite::aLeaderElectedAgainServesNoReadItRefused),
                new TestCase("ReadBatchTest.aReadInTheTickItsRoundWentOutWaitsForTheNext", suite::aReadInTheTickItsRoundWentOutWaitsForTheNext)
        );
    }

    private static ClientQuery query(long sequence) {
        return new ClientQuery(sequence, "x", ReadMode.READ_INDEX);
    }

    private static Planned at(long at, MessageBody body) {
        return new Planned(at, N1, body);
    }

    /** n2's vote at 6 and its acknowledgement of the no-op at 8, then {@code more}. */
    private static List<Planned> voteAndAcknowledge(Planned... more) {
        var plan = new ArrayList<Planned>();
        plan.add(at(6, new RaftMessage.VoteReply(1, true)));
        plan.add(at(8, new RaftMessage.AppendReply(1, true, 1)));
        plan.addAll(List.of(more));
        return plan;
    }

    /** The distinct probe rounds in the AppendEntries a peer received, in order. */
    private static List<Long> probes(Cluster cluster, NodeId peer) {
        return receivedOfKind(cluster, peer, "AppendEntries").stream().filter(line -> line.contains("probe="))
                .map(line -> Long.parseLong(line.substring(line.indexOf("probe=") + 6, line.length() - 1))).distinct()
                .toList();
    }

    /** T1 (and the unsafe join): reads that arrive during a round wait for the next one, together. */
    private void oneRoundServesTheReadsThatWaited() {
        // t=10: query 1 is served at index 1 and starts round 1 (n2 and n3 receive probe=1 at t=11).
        // t=11: the heartbeat (probe 1) goes out before query 2 arrives, so query 2 waits for the next round.
        // t=12: query 3 waits too. t=13: n2's echo of round 1 answers query 1 and starts round 2 for queries 2
        // and 3. t=14: n3's late echo of round 1 answers nothing. t=15: the heartbeat carries probe 2, then
        // n3's echo of round 2 answers queries 2 and 3. A leader that gave a waiting read the outstanding
        // round's number would answer all three at t=14, on echoes of heartbeats sent before they arrived.
        var plans = Map.of(
                N2, voteAndAcknowledge(at(12, new RaftMessage.AppendReply(1, true, 1, 1))),
                N3, List.of(at(13, new RaftMessage.AppendReply(1, true, 1, 1)), at(14, new RaftMessage.AppendReply(1, true, 1, 2))),
                N4, List.of(at(9, query(1)), at(10, query(2)), at(11, query(3))));
        var batching = cluster(4, new RaftNode(BATCHING, SERVERS), plans);
        batching.network().runUntil(new SimTime(22), 1000);
        assertEquals(List.of("t=14 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]",
                "t=16 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]",
                "t=16 QueryReply[sequence=3, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(batching, N4, "QueryReply"));
        assertEquals(List.of(1L, 2L), probes(batching, N2));
        // Nothing waits after t=15, so the heartbeat at t=19 carries no round.
        assertEquals(List.of("t=20 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=[], leaderCommit=1]"),
                receivedOfKind(batching, N2, "AppendEntries").stream().filter(line -> line.startsWith("t=20 ")).toList());

        // Without batching each query starts its own round (1, 2, 3); n3's echo of 2 answers query 2, and
        // nobody echoes round 3, so query 3 is still waiting and the heartbeat at t=19 carries it.
        var prompt = cluster(4, new RaftNode(PROMPT, SERVERS), plans);
        prompt.network().runUntil(new SimTime(22), 1000);
        assertEquals(List.of("t=14 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]",
                "t=16 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(prompt, N4, "QueryReply"));
        assertEquals(List.of(1L, 2L, 3L), probes(prompt, N2));
        assertEquals(List.of("t=20 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=[], leaderCommit=1, probe=3]"),
                receivedOfKind(prompt, N2, "AppendEntries").stream().filter(line -> line.startsWith("t=20 ")).toList());
    }

    /** T2: the read index is fixed when a read is served, not when its round starts. */
    private void aWaitingFollowerRequestKeepsTheIndexItWasServedWith() {
        // t=10: round 1 for query 1. t=11: the heartbeat, then n3's request is served with index 1 and waits.
        // t=12: x=1 is appended at index 2. t=13: n3's acknowledgement (probe 0) commits index 2. t=14: n2's
        // echo of round 1 answers query 1 (value 1, index 2) and starts round 2 for the request. t=16: n2's
        // echo of round 2 grants the request with index 1; fixing the index at the round's start would give 2.
        var cluster = cluster(4, new RaftNode(BATCHING, SERVERS), Map.of(
                N2, voteAndAcknowledge(at(13, new RaftMessage.AppendReply(1, true, 2, 1)),
                        at(15, new RaftMessage.AppendReply(1, true, 2, 2))),
                N3, List.of(at(10, new RaftMessage.ReadIndex(1, new RequestId(new NodeId(5), 7))),
                        at(12, new RaftMessage.AppendReply(1, true, 2))),
                N4, List.of(at(9, query(1)), at(11, new ClientRequest(1, "x=1")))));
        cluster.network().runUntil(new SimTime(20), 1000);
        assertEquals(List.of("t=17 ReadIndexReply[term=1, read=n5#7, granted=true, readIndex=1]"),
                receivedOfKind(cluster, N3, "ReadIndexReply"));
        assertEquals(List.of("t=15 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    /** T3: a step-down refuses the reads waiting for a round too, after those waiting for their echoes. */
    private void aLeaderThatStepsDownRefusesTheReadsWaitingForARound() {
        // Query 1 starts round 1 at t=10; query 2 waits from t=11. n3's AppendEntries of term 2 arrives at
        // t=12: n1 steps down and refuses both, without a hint (it knows the new leader only after).
        var cluster = cluster(4, new RaftNode(BATCHING, SERVERS), Map.of(
                N2, voteAndAcknowledge(),
                N3, List.of(at(11, new RaftMessage.AppendEntries(2, 1, 1, List.of(), 1))),
                N4, List.of(at(9, query(1)), at(10, query(2)))));
        cluster.network().runUntil(new SimTime(16), 1000);
        assertEquals(List.of("t=13 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]",
                "t=13 QueryReply[sequence=2, answered=false, value=null, index=0, leaderHint=null]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(new RaftState(2, Role.FOLLOWER, null, N3), cluster.subject().state());
    }

    /** T4: a crash loses the reads waiting for a round; the next leadership starts without them. */
    private void aCrashLosesTheReadsWaitingForARound() {
        // Query 1 starts round 1 at t=10 and query 2 waits from t=11; n1 crashes at t=12 and recovers at t=13
        // with neither. It times out at t=19, leads term 2 from t=20 (n2's vote), commits its no-op at t=22
        // (n2's acknowledgement, probe 0), serves query 3 at t=23 with a round counted from 1 again, and n2's
        // echo of that round answers it at t=25. A leader that kept query 2 across the crash would start a
        // round for it at t=22, when n2's acknowledgement finds no round outstanding, and answer it instead.
        var cluster = cluster(4, new RaftNode(BATCHING, SERVERS), Map.of(
                N2, voteAndAcknowledge(at(19, new RaftMessage.VoteReply(2, true)), at(21, new RaftMessage.AppendReply(2, true, 2)),
                        at(24, new RaftMessage.AppendReply(2, true, 2, 1))),
                N4, List.of(at(9, query(1)), at(10, query(2)), at(22, query(3)))));
        cluster.network().scheduleCrash(new SimTime(12), N1);
        cluster.network().scheduleRecover(new SimTime(13), N1);
        cluster.network().runUntil(new SimTime(40), 1000);
        assertEquals(List.of("t=26 QueryReply[sequence=3, answered=true, value=null, index=2, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    /** T5: a transferring leader refuses new reads but still starts the round its waiting reads need. */
    private void aTransferringLeaderServesTheReadsItAccepted() {
        // Query 1 starts round 1 at t=10; query 2 waits from t=11. The transfer to n3 starts at t=12; query 3
        // arrives at t=13 and is refused with n3 as hint. n2's echo of round 1 at t=14
        // answers query 1 and starts round 2 for query 2 during the transfer; its echo at t=16 answers it.
        var cluster = cluster(4, new RaftNode(BATCHING, SERVERS), Map.of(
                N2, voteAndAcknowledge(at(13, new RaftMessage.AppendReply(1, true, 1, 1)),
                        at(15, new RaftMessage.AppendReply(1, true, 1, 2))),
                N4, List.of(at(9, query(1)), at(10, query(2)), at(12, query(3)))));
        cluster.network().scheduleInput(new SimTime(12), N1, new TransferLeadership(N3));
        cluster.network().runUntil(new SimTime(20), 1000);
        assertEquals(List.of("t=14 QueryReply[sequence=3, answered=false, value=null, index=0, leaderHint=n3]",
                "t=15 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]",
                "t=17 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    /** T6: a lease read is answered at once during a round; a fallback waits and stays a ReadIndex read. */
    private void aLeaseReadDoesNotWaitButAFallbackDoes() {
        // LeaseReadTest's harness: n1 times out at t=10, n2 votes at 11, n1 leads from t=12; a lease lasts
        // 10 * 1000 / 1250 = 8 ticks, and with a lease bound every broadcast is a round of its own (ADR-0024).
        // - t=12 round 1; t=14 n2's echo of 1 commits the no-op and starts a lease to 20; rounds 2 and 3 are
        //   the heartbeats at t=16 and t=20.
        // - t=21 query 1: read round 4, then broadcast round 5.
        // - t=22 lease query 2: no lease (22 >= 20), a fallback; round 4 is outstanding, so it waits.
        // - t=23 n2's echo of 3 confirms nothing (3 < 4) but renews the lease from round 3's start, to 28.
        // - t=24 the heartbeat is round 6; then n3's echo of 5 answers query 1 and starts read round 7
        //   (broadcast round 8) for query 2, which stays a ReadIndex read although the lease runs to 28. Only
        //   then is n3's echo merged (onAppendReply confirms reads first), renewing the lease to 29; lease
        //   query 3 arrives after it and is answered at once.
        // - t=26 n2's echo of 8 answers query 2.
        var config = new RaftConfig(10, 10, 4).withVoteLease(true).withLeaseBound(1250).withBatchReads(true);
        var cluster = cluster(4, new RaftNode(config, SERVERS), Map.of(
                N2, List.of(at(11, new RaftMessage.VoteReply(1, true)), at(13, new RaftMessage.AppendReply(1, true, 1, 1)),
                        at(22, new RaftMessage.AppendReply(1, true, 1, 3)), at(25, new RaftMessage.AppendReply(1, true, 1, 8))),
                N3, List.of(at(23, new RaftMessage.AppendReply(1, true, 1, 5))),
                N4, List.of(at(20, query(1)), at(21, new ClientQuery(2, "x", ReadMode.LEASE)),
                        at(23, new ClientQuery(3, "x", ReadMode.LEASE)))));
        cluster.network().runUntil(new SimTime(30), 1000);
        assertEquals(List.of("t=25 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]",
                "t=25 QueryReply[sequence=3, answered=true, value=null, index=1, leaderHint=n1, lease=true]",
                "t=27 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    /** T7: requests from two followers and a client's query wait together and share one round. */
    private void twoFollowersAndAQueryShareARound() {
        // Query 1 starts round 1 at t=10. At t=11, after the heartbeat, n2's and n3's requests and query 2
        // arrive and wait. n3's echo of round 1 at t=13 answers query 1 and starts round 2 for all three;
        // n2's echo of round 2 at t=15 answers them.
        var plans = Map.of(
                N2, voteAndAcknowledge(at(10, new RaftMessage.ReadIndex(1, new RequestId(new NodeId(5), 1))),
                        at(14, new RaftMessage.AppendReply(1, true, 1, 2))),
                N3, List.of(at(10, new RaftMessage.ReadIndex(1, new RequestId(new NodeId(6), 1))),
                        at(12, new RaftMessage.AppendReply(1, true, 1, 1))),
                N4, List.of(at(9, query(1)), at(10, query(2))));
        var batching = cluster(4, new RaftNode(BATCHING, SERVERS), plans);
        batching.network().runUntil(new SimTime(18), 1000);
        assertEquals(List.of("t=14 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]",
                "t=16 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(batching, N4, "QueryReply"));
        assertEquals(List.of("t=16 ReadIndexReply[term=1, read=n5#1, granted=true, readIndex=1]"),
                receivedOfKind(batching, N2, "ReadIndexReply"));
        assertEquals(List.of("t=16 ReadIndexReply[term=1, read=n6#1, granted=true, readIndex=1]"),
                receivedOfKind(batching, N3, "ReadIndexReply"));
        assertEquals(List.of(1L, 2L), probes(batching, N2));

        // Without batching n2's request, n3's request, and query 2 start rounds 2, 3, and 4: the echo of 2
        // grants n2's request only.
        var prompt = cluster(4, new RaftNode(PROMPT, SERVERS), plans);
        prompt.network().runUntil(new SimTime(18), 1000);
        assertEquals(List.of("t=14 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(prompt, N4, "QueryReply"));
        assertEquals(List.of("t=16 ReadIndexReply[term=1, read=n5#1, granted=true, readIndex=1]"),
                receivedOfKind(prompt, N2, "ReadIndexReply"));
        assertEquals(List.of(), receivedOfKind(prompt, N3, "ReadIndexReply"));
        assertEquals(List.of(1L, 2L, 3L, 4L), probes(prompt, N2));
    }

    /** T8: a leader that is its own majority confirms each round at once, so no read waits. */
    private void aSingleServerNeverWaits() {
        // n1, the only member, leads alone from t=6 and commits its no-op at once; both queries arrive at t=13.
        var cluster = cluster(3, new RaftNode(BATCHING, List.of(N1)), Map.of(N2, List.of(new Planned(12, N1, query(1)),
                new Planned(12, N1, query(2)))));
        cluster.network().runUntil(new SimTime(20), 1000);
        assertEquals(List.of("t=14 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]",
                "t=14 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, N2, "QueryReply"));
    }

    /** RaftNodeTest.onlyEchoesOfARoundConfirmItsReads's script, on n1 with {@code config}, run to t=20. */
    private static Cluster echoScript(RaftConfig config) {
        var cluster = cluster(4, new RaftNode(config, SERVERS), Map.of(
                N4, List.of(at(9, query(1)), at(11, query(2))),
                N2, List.of(at(6, new RaftMessage.VoteReply(1, true)), at(8, new RaftMessage.AppendReply(1, true, 1)),
                        at(12, new RaftMessage.AppendReply(1, true, 1, 0)),
                        at(13, new RaftMessage.AppendReply(1, false, 0, 1))),
                N3, List.of(at(14, new RaftMessage.AppendReply(0, true, 1, 2)),
                        at(16, new RaftMessage.AppendReply(1, true, 1, 2)))));
        cluster.network().runUntil(new SimTime(20), 1000);
        return cluster;
    }

    /** T9: batching off is the configuration without the flag, and runs exactly as before. */
    private void batchingOffChangesNothing() {
        // The two configurations are equal, so their traces are; the replies at t=15 and t=18 are the ones
        // RaftNodeTest expects without the flag. That batching off changes no earlier behavior is shown by every
        // fixture and committed dataset, not by this test.
        assertEquals(PROMPT, PROMPT.withBatchReads(false));
        var plain = echoScript(PROMPT);
        var off = echoScript(PROMPT.withBatchReads(false));
        assertEquals(plain.network().trace(), off.network().trace());
        assertEquals(List.of("t=15 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]",
                "t=18 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(off, N4, "QueryReply"));
    }

    /** T15: a read that arrives in the tick its round went out waits for the next round (ADR-0027, item 3). */
    private void aReadInTheTickItsRoundWentOutWaitsForTheNext() {
        // Both queries reach n1 at t=10, in order. Query 1 starts round 1 and sends it; query 2 arrives after the
        // send, in the same tick, and waits: the order of events decides, not the tick. n2's echo of round 1
        // arrives at t=12: it answers query 1 and starts round 2 for query 2; n3's echo of round 2 at t=14 answers
        // it. A leader that let a same-tick read join round 1 would answer both at t=13.
        var cluster = cluster(4, new RaftNode(BATCHING, SERVERS), Map.of(
                N2, voteAndAcknowledge(at(11, new RaftMessage.AppendReply(1, true, 1, 1))),
                N3, List.of(at(13, new RaftMessage.AppendReply(1, true, 1, 2))),
                N4, List.of(at(9, query(1)), at(9, query(2)))));
        cluster.network().runUntil(new SimTime(18), 1000);
        assertEquals(List.of("t=13 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]",
                "t=15 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(List.of(1L, 2L), probes(cluster, N2));
    }

    /** T10 (V16-M1): a leader whose membership shrank to itself answers the reads that waited, as without batching. */
    private void aLeaderAloneAnswersTheReadsThatWaitedForARound() {
        // Members n1 and n2. n1 leads at t=7 and commits its no-op at t=9; query 1 is served at t=10 (index 1)
        // and starts round 1, which n2 never echoes. At t=11 the input runs before the heartbeat timer (it was
        // scheduled first): removing n2 needs no catch-up, so the configuration entry {n1} is appended at index
        // 2 and commits at once; n2 leaves the leader's replication, so no reply will come. Query 1 still waits.
        // At t=13 query 2 arrives (index 2). With batching, judging round 1 again answers query 1 (n1 alone is
        // a majority of {n1}), and query 2's own round answers it at once. Without batching, query 2's round
        // answers both, in the same order. Queries 3 and 4 are answered at once.
        for (RaftConfig config : List.of(BATCHING, PROMPT)) {
            var cluster = cluster(4, new RaftNode(config, List.of(N1, N2)), Map.of(
                    N2, List.of(at(6, new RaftMessage.VoteReply(1, true)), at(8, new RaftMessage.AppendReply(1, true, 1))),
                    N4, List.of(at(9, query(1)), at(12, query(2)), at(20, query(3)), at(30, query(4)))));
            cluster.network().scheduleInput(new SimTime(11), N1, new RemoveServer(N2));
            cluster.network().runUntil(new SimTime(60), 1000);
            assertEquals(List.of("t=14 QueryReply[sequence=1, answered=true, value=null, index=2, leaderHint=n1]",
                    "t=14 QueryReply[sequence=2, answered=true, value=null, index=2, leaderHint=n1]",
                    "t=22 QueryReply[sequence=3, answered=true, value=null, index=2, leaderHint=n1]",
                    "t=32 QueryReply[sequence=4, answered=true, value=null, index=2, leaderHint=n1]"),
                    receivedOfKind(cluster, N4, "QueryReply"));
            assertEquals("n1", cluster.subject().membership().toString());
            assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        }
    }

    /**
     * From the v1.16 probe (T10 had no read queued for the next round when the membership shrank): a read queued
     * behind the outstanding round before the shrink is answered once, when the next read's re-check confirms the
     * outstanding round and its round is confirmed at once. A drain that cleared the queue only after starting the
     * round would start it again from inside that round's own confirmation, without end.
     */
    private void aLeaderAloneAnswersAReadQueuedBeforeTheShrinkOnce() {
        // Members n1 and n2. n1 leads at t=7 and commits its no-op at t=9. Query 1 is served at t=10 (index 1) and
        // starts round 1, which n2 never echoes. At t=11, after the heartbeat, query 2 is served (index 1) and, with
        // batching, waits for the next round. At t=12 removing n2 appends {n1} at index 2, which commits at once;
        // nothing judges the outstanding round then. At t=14 query 3 is served (index 2): its re-check answers
        // query 1 (n1 alone is a majority of {n1}), the drain starts round 2 for query 2, which n1 alone confirms at
        // once, and query 3's own round answers it. Without batching, query 3's round answers all three, in the
        // same order.
        for (RaftConfig config : List.of(BATCHING, PROMPT)) {
            var cluster = cluster(4, new RaftNode(config, List.of(N1, N2)), Map.of(
                    N2, voteAndAcknowledge(),
                    N4, List.of(at(9, query(1)), at(10, query(2)), at(13, query(3)))));
            cluster.network().scheduleInput(new SimTime(12), N1, new RemoveServer(N2));
            cluster.network().runUntil(new SimTime(30), 1000);
            assertEquals(List.of("t=15 QueryReply[sequence=1, answered=true, value=null, index=2, leaderHint=n1]",
                    "t=15 QueryReply[sequence=2, answered=true, value=null, index=2, leaderHint=n1]",
                    "t=15 QueryReply[sequence=3, answered=true, value=null, index=2, leaderHint=n1]"),
                    receivedOfKind(cluster, N4, "QueryReply"));
            assertEquals("n1", cluster.subject().membership().toString());
            assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        }
    }

    /**
     * From the v1.16 probe (T3 ended before n1 could lead again): a leader that stepped down keeps no read
     * waiting for a round, so leading again later, without a crash, it starts no round for a read it refused.
     */
    private void aLeaderElectedAgainServesNoReadItRefused() {
        // As T3 to t=12: query 1 waits for round 1, query 2 for the next round, and n3's AppendEntries of term 2
        // makes n1 refuse both. n1's election timer, reset at t=12, fires at t=18: it stands for term 3, n2's vote
        // makes it leader at t=19, and n2's acknowledgement at t=21 commits its no-op. No read waits, so no
        // AppendEntries of term 3 carries a round. A leader that kept query 2 would start a round for it at t=21.
        var cluster = cluster(4, new RaftNode(BATCHING, SERVERS), Map.of(
                N2, voteAndAcknowledge(at(18, new RaftMessage.VoteReply(3, true)), at(20, new RaftMessage.AppendReply(3, true, 2))),
                N3, List.of(at(11, new RaftMessage.AppendEntries(2, 1, 1, List.of(), 1))),
                N4, List.of(at(9, query(1)), at(10, query(2)))));
        cluster.network().runUntil(new SimTime(30), 1000);
        assertEquals(List.of("t=13 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]",
                "t=13 QueryReply[sequence=2, answered=false, value=null, index=0, leaderHint=null]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(new RaftState(3, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(2L, cluster.subject().commitIndex());
        assertEquals(List.of(1L), probes(cluster, N2));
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

    /**
     * T12: RaftClusterTest.followerReadsAreNeverStaleUnderFaults with batching, in both read modes: a writer and
     * three readers with four reads in flight, at followers (homes n2 to n4) or at the leader, under jitter,
     * loss, and the crash of n3, in the four PreVote and CheckQuorum configurations. The monitor checks every
     * read against the writes acknowledged before it, and every read is answered. Then the same with a
     * partition of n1 and n2 instead of the crash: no violation.
     */
    private void batchedReadsAreNeverStaleUnderFaults() {
        var base = new RaftConfig(20, 40, 8);
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        for (RaftConfig plain : List.of(base, base.withPreVote(true), base.withCheckQuorum(true),
                base.withPreVote(true).withCheckQuorum(true))) {
            var config = plain.withBatchReads(true);
            for (boolean atFollowers : List.of(true, false)) {
                for (boolean partition : List.of(false, true)) {
                    for (long seed = 1; seed <= 4; seed++) {
                        var clients = new TreeMap<NodeId, RaftClient>();
                        var writes = new ArrayList<String>();
                        for (int write = 1; write <= 12; write++) {
                            writes.add("x=" + write);
                        }
                        clients.put(new NodeId(6), new RaftClient(servers, writes,
                                ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 40, 20)));
                        for (int reader = 0; reader < 3; reader++) {
                            var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 45, 20).withWindow(4);
                            clients.put(new NodeId(7 + reader), new RaftClient(servers, Collections.nCopies(12, "?x"),
                                    atFollowers ? policy.readingAt(servers.get(1 + reader)) : policy));
                        }
                        var cluster = RaftCluster.withClients(Topology.fullMesh(9, 2), config,
                                new NetworkConditions(seed, 2, 50), clients);
                        if (partition) {
                            cluster.network().schedulePartition(new SimTime(90), List.of(new NodeId(1), new NodeId(2)));
                            cluster.network().scheduleHeal(new SimTime(190));
                        } else {
                            cluster.network().scheduleCrash(new SimTime(80), new NodeId(3));
                            cluster.network().scheduleRecover(new SimTime(160), new NodeId(3));
                        }
                        cluster.network().runUntil(new SimTime(700), 1_000_000);
                        assertEquals(List.of(), cluster.violations());
                        if (!partition) {
                            long answered = cluster.network().trace().stream().filter(event -> event instanceof TraceEvent.Observed(
                                    _, _, QueryAnswered _)).count();
                            assertEquals(36L, answered);
                        }
                    }
                }
            }
        }
    }
}
