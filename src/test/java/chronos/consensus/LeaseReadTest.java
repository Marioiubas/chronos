package chronos.consensus;

import chronos.consensus.RaftNodeTest.Cluster;
import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.ClusterShape;
import java.util.List;
import java.util.Map;
import java.util.OptionalInt;
import java.util.OptionalLong;
import chronos.testing.TestSupport.TestCase;
import static chronos.consensus.RaftNodeTest.cluster;
import static chronos.consensus.RaftNodeTest.receivedOfKind;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0024: lease-based reads on one real RaftNode (n1) with scripted peers (n2, n3) and a scripted
 * client (n4), the lease measured in n1's own ticks, and the log's time across a snapshot; and ADR-0029:
 * a lease starts at its round's start, never at an echo's arrival, and needs a majority's echoes.
 */
public final class LeaseReadTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final List<NodeId> SERVERS = List.of(N1, N2, N3);
    /**
     * n1 times out exactly 10 ticks after any reset and heartbeats every 4 as leader; a lease lasts
     * 10 * 1000 / 1250 = 8 of its ticks.
     */
    private static final RaftConfig LEASING = new RaftConfig(10, 10, 4).withVoteLease(true).withLeaseBound(1250);

    public static List<TestCase> cases() {
        var suite = new LeaseReadTest();
        return List.of(
                new TestCase("LeaseReadTest.aMajorityEchoStartsALeaseThatAnswersAtOnceUntilItEnds", suite::aMajorityEchoStartsALeaseThatAnswersAtOnceUntilItEnds),
                new TestCase("LeaseReadTest.theLeaseIsInTheLeadersTicksSoASlowClockStretchesIt", suite::theLeaseIsInTheLeadersTicksSoASlowClockStretchesIt),
                new TestCase("LeaseReadTest.aTransferGivesTheLeaseUpForTheRestOfTheTerm", suite::aTransferGivesTheLeaseUpForTheRestOfTheTerm),
                new TestCase("LeaseReadTest.aLeaseReadWaitsForTheFirstCommitOfTheTerm", suite::aLeaseReadWaitsForTheFirstCommitOfTheTerm),
                new TestCase("LeaseReadTest.aLateEchoOfAnEarlierRoundDoesNotShortenTheLease", suite::aLateEchoOfAnEarlierRoundDoesNotShortenTheLease),
                new TestCase("LeaseReadTest.aLeaderElectedAgainLeasesAgain", suite::aLeaderElectedAgainLeasesAgain),
                new TestCase("LeaseReadTest.aRecoveredLeaderCountsNoEchoFromBeforeItsCrash", suite::aRecoveredLeaderCountsNoEchoFromBeforeItsCrash),
                new TestCase("LeaseReadTest.aSingleServerLeasesFromItsOwnRounds", suite::aSingleServerLeasesFromItsOwnRounds),
                new TestCase("LeaseReadTest.theLogsTimeNeverRunsBackwards", suite::theLogsTimeNeverRunsBackwards),
                new TestCase("LeaseReadTest.aLeaseNeedsAVoteRuleAndABoundOfAtLeastOne", suite::aLeaseNeedsAVoteRuleAndABoundOfAtLeastOne),
                new TestCase("LeaseReadTest.leaseValuesPrintOnlyWhatIsSet", suite::leaseValuesPrintOnlyWhatIsSet),
                new TestCase("LeaseReadTest.aSlowEchoStartsNoLaterLease", suite::aSlowEchoStartsNoLaterLease),
                new TestCase("LeaseReadTest.oneEchoOfFiveStartsNoLease", suite::oneEchoOfFiveStartsNoLease)
        );
    }

    private static ClientQuery lease(long sequence) {
        return new ClientQuery(sequence, "x", ReadMode.LEASE);
    }

    /** n2 votes at t=11, so n1 leads from t=12 (round 1, its no-op unanswered). */
    private static Cluster leading(RaftConfig config, List<Planned> fromN2, List<Planned> fromN3, List<Planned> fromN4) {
        var n2 = new java.util.ArrayList<Planned>();
        n2.add(new Planned(11, N1, new RaftMessage.VoteReply(1, true)));
        n2.addAll(fromN2);
        return cluster(4, new RaftNode(config, SERVERS), Map.of(N2, n2, N3, fromN3, N4, fromN4));
    }

    /** The probe each AppendEntries n2 received carried, as {@code t=T probe=P}. */
    private static List<String> probes(Cluster cluster) {
        return receivedOfKind(cluster, N2, "AppendEntries").stream()
                .map(line -> line.substring(0, line.indexOf(' ')) + " probe=" + line.substring(line.indexOf("probe=") + 6,
                        line.length() - 1))
                .toList();
    }

    private void aMajorityEchoStartsALeaseThatAnswersAtOnceUntilItEnds() {
        // n1 leads at t=12 and starts round 1. n2's echo of round 1 arrives at t=14: it commits the no-op
        // and makes a majority with n1, so the lease runs from round 1's start, 12, to 20.
        // - query 1 arrives at t=16, under the lease: answered at once;
        // - query 2 arrives at t=21, after it: a ReadIndex round (4, then broadcast round 5 starting at 21);
        //   n3's echo of round 5 at t=23 answers it and renews the lease to 21 + 8 = 29;
        // - query 3 arrives at t=26, under the renewed lease: answered at once.
        var cluster = leading(LEASING, List.of(new Planned(13, N1, new RaftMessage.AppendReply(1, true, 1, 1))),
                List.of(new Planned(22, N1, new RaftMessage.AppendReply(1, true, 1, 5))),
                List.of(new Planned(15, N1, lease(1)), new Planned(20, N1, lease(2)), new Planned(25, N1, lease(3))));
        cluster.network().runUntil(new SimTime(30), 1000);
        assertEquals(List.of("t=17 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1, lease=true]",
                "t=24 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]",
                "t=27 QueryReply[sequence=3, answered=true, value=null, index=1, leaderHint=n1, lease=true]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        // With a lease bound every broadcast is a round: heartbeats at 12, 16, 20, 24, 28, and query 2's at 21.
        assertEquals(List.of("t=13 probe=1", "t=17 probe=2", "t=21 probe=3", "t=22 probe=5", "t=25 probe=6",
                "t=29 probe=7"), probes(cluster));
    }

    private void theLeaseIsInTheLeadersTicksSoASlowClockStretchesIt() {
        // As above, the lease runs to n1's reading 20. From t=14 n1's clock runs at half speed, so its
        // reading is 14 + (t - 14) / 2: 19 at t=24 and 20 only at t=26. Query 1, arriving at t=24, is
        // answered under the lease; with an exact clock it would not be. Query 2, at t=27, is past it and
        // waits for a round no peer echoes.
        var cluster = leading(LEASING, List.of(new Planned(13, N1, new RaftMessage.AppendReply(1, true, 1, 1))),
                List.of(), List.of(new Planned(23, N1, lease(1)), new Planned(26, N1, lease(2))));
        cluster.network().scheduleClockRate(new SimTime(14), N1, 500);
        cluster.network().runUntil(new SimTime(40), 1000);
        assertEquals(List.of("t=25 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1, lease=true]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        // Its heartbeats slow down too: every 4 of its ticks is 8 true ticks after the change.
        assertEquals(List.of("t=13 probe=1", "t=19 probe=2", "t=27 probe=3", "t=28 probe=5", "t=35 probe=6"),
                probes(cluster));
    }

    private void aTransferGivesTheLeaseUpForTheRestOfTheTerm() {
        // n1 holds a lease to 20 when it starts a transfer to n3 at t=15, which never catches up: the
        // transfer aborts at t=25. Query 1 at t=17 is refused (a transferring leader serves no clients),
        // with the target as hint. Query 2 at t=27 needs a round although n2 echoed round 1 lately, and
        // n2's echo of its round (7) answers it at t=29 but starts no lease: query 3 at t=31 waits.
        var cluster = leading(LEASING, List.of(new Planned(13, N1, new RaftMessage.AppendReply(1, true, 1, 1)),
                        new Planned(28, N1, new RaftMessage.AppendReply(1, true, 1, 7))),
                List.of(), List.of(new Planned(16, N1, lease(1)), new Planned(26, N1, lease(2)),
                        new Planned(30, N1, lease(3))));
        cluster.network().scheduleInput(new SimTime(15), N1, new TransferLeadership(N3));
        cluster.network().runUntil(new SimTime(36), 1000);
        assertEquals(List.of("t=18 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=n3]",
                "t=30 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    private void aLeaseReadWaitsForTheFirstCommitOfTheTerm() {
        // n2, leading term 1, gives n1 the entry x=1 at t=2; n1 times out at t=12 and wins n3's vote at t=14.
        // Its round 1 carries its no-op after index 1, which n3 lacks: n3's refusal at t=16 echoes the round,
        // so n1 holds a lease from 14 to 22, but has committed nothing of its term. Query 1, at t=17, waits;
        // n3's success at t=19 commits index 2, and the waiting query is answered at once under the lease.
        var cluster = cluster(4, new RaftNode(LEASING, SERVERS), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "x=1")), 0))),
                N3, List.of(new Planned(13, N1, new RaftMessage.VoteReply(2, true)),
                        new Planned(15, N1, new RaftMessage.AppendReply(2, false, 0, 1)),
                        new Planned(18, N1, new RaftMessage.AppendReply(2, true, 2, 1))),
                N4, List.of(new Planned(16, N1, lease(1)))));
        cluster.network().runUntil(new SimTime(16), 1000);
        assertEquals(22L, cluster.subject().leaseEnd());
        cluster.network().runUntil(new SimTime(30), 1000);
        assertEquals(List.of("t=20 QueryReply[sequence=1, answered=true, value=1, index=2, leaderHint=n1, lease=true]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    private void aLateEchoOfAnEarlierRoundDoesNotShortenTheLease() {
        // Five servers: n1 leads from t=12 (votes from n2 and n3) and starts rounds at 12, 16, and 20. n2 echoes
        // round 2 at t=18, then a late echo of round 1 at t=19; n3 echoes round 2 at t=20. A majority (n1, n2, n3)
        // has echoed round 2, so the lease runs from 16 to 24, and query 1, at t=22, is answered under it.
        var five = List.of(N1, N2, N3, N4, new NodeId(5));
        NodeId client = new NodeId(6);
        var cluster = cluster(6, new RaftNode(LEASING, five), Map.of(
                N2, List.of(new Planned(11, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(17, N1, new RaftMessage.AppendReply(1, true, 1, 2)),
                        new Planned(18, N1, new RaftMessage.AppendReply(1, true, 1, 1))),
                N3, List.of(new Planned(11, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(19, N1, new RaftMessage.AppendReply(1, true, 1, 2))),
                client, List.of(new Planned(21, N1, lease(1)))));
        cluster.network().runUntil(new SimTime(30), 1000);
        assertEquals(List.of("t=23 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1, lease=true]"),
                receivedOfKind(cluster, client, "QueryReply"));
    }

    private void aLeaderElectedAgainLeasesAgain() {
        // n1 leads term 1 with a lease to 20 and starts a transfer to n2 at t=15, giving the lease up. n2 leads
        // term 2 from t=17, so n1 steps down and holds no lease; it times out at t=27, wins n3's vote at t=29,
        // and leads term 3. Its rounds go on counting: n3's echo of its first round there (3, started at 29)
        // arrives at t=31 and starts a lease to 37. Query 1, at t=32, is answered under it: giving a lease up
        // lasts for one term only.
        var cluster = leading(LEASING, List.of(new Planned(13, N1, new RaftMessage.AppendReply(1, true, 1, 1)),
                        new Planned(16, N1, new RaftMessage.AppendEntries(2, 1, 1, List.of(), 1))),
                List.of(new Planned(28, N1, new RaftMessage.VoteReply(3, true)),
                        new Planned(30, N1, new RaftMessage.AppendReply(3, true, 2, 3))),
                List.of(new Planned(31, N1, lease(1))));
        cluster.network().scheduleInput(new SimTime(15), N1, new TransferLeadership(N2));
        cluster.network().runUntil(new SimTime(15), 1000);
        assertEquals(0L, cluster.subject().leaseEnd());
        cluster.network().runUntil(new SimTime(20), 1000);
        assertEquals(Role.FOLLOWER, cluster.subject().state().role());
        assertEquals(0L, cluster.subject().leaseEnd());
        cluster.network().runUntil(new SimTime(35), 1000);
        assertEquals(Role.LEADER, cluster.subject().state().role());
        assertEquals(3L, cluster.subject().state().term());
        assertEquals(37L, cluster.subject().leaseEnd());
        assertEquals(List.of("t=33 QueryReply[sequence=1, answered=true, value=null, index=2, leaderHint=n1, lease=true]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    private void aRecoveredLeaderCountsNoEchoFromBeforeItsCrash() {
        // n1 leads term 1 and n2 echoes its round 3 at t=22. n1 crashes at t=23 and recovers at t=24, its rounds
        // counting from 1 again; it times out at t=34, wins n3's vote at t=36, and starts rounds 1, 2, and 3 of
        // term 2 at 36, 40, and 44. Only n3's echo of round 1 (t=38) counts: the lease runs from 36 to 44. n2's
        // echo of a round 3 from before the crash must not stretch it to 52. Query 1, at t=46, needs a round:
        // n3's echo of round 5 answers it at t=48.
        var cluster = leading(LEASING, List.of(new Planned(21, N1, new RaftMessage.AppendReply(1, true, 1, 3))),
                List.of(new Planned(35, N1, new RaftMessage.VoteReply(2, true)),
                        new Planned(37, N1, new RaftMessage.AppendReply(2, true, 2, 1)),
                        new Planned(47, N1, new RaftMessage.AppendReply(2, true, 2, 5))),
                List.of(new Planned(45, N1, lease(1))));
        cluster.network().scheduleCrash(new SimTime(23), N1);
        cluster.network().scheduleRecover(new SimTime(24), N1);
        cluster.network().runUntil(new SimTime(40), 1000);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(44L, cluster.subject().leaseEnd());
        cluster.network().runUntil(new SimTime(52), 1000);
        assertEquals(List.of("t=49 QueryReply[sequence=1, answered=true, value=null, index=2, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    private void aSingleServerLeasesFromItsOwnRounds() {
        // Alone, n1 leads at t=10 and is its own majority: every round it starts gives it a lease at once.
        var cluster = cluster(3, new RaftNode(LEASING, List.of(N1)), Map.of(N2, List.of(new Planned(12, N1, lease(1)))));
        cluster.network().runUntil(new SimTime(20), 1000);
        assertEquals(List.of("t=14 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1, lease=true]"),
                receivedOfKind(cluster, N2, "QueryReply"));
    }

    private void theLogsTimeNeverRunsBackwards() {
        // n2, leading term 1, installs a snapshot whose last entry has time 500 at t=3. n1 times out at
        // t=13, wins n3's vote at t=15, and stamps its no-op with the later of its reading (15) and the
        // snapshot's time: 500.
        var config = new RaftConfig(10, 10, 4).withSessionTimeout(100);
        var snapshot = Snapshot.of(1, 1, Map.of("x", "1"), Map.of(), Map.of(), Map.of(), 1, null, 500);
        var cluster = cluster(3, new RaftNode(config, SERVERS), Map.of(
                N2, List.of(new Planned(2, N1, new RaftMessage.InstallSnapshot(1, snapshot))),
                N3, List.of(new Planned(14, N1, new RaftMessage.VoteReply(2, true)))));
        cluster.network().runUntil(new SimTime(16), 1000);
        assertEquals(500L, cluster.subject().snapshot().orElseThrow().time());
        assertEquals(List.of(500L), cluster.subject().log().stream().map(LogEntry::time).toList());
        // With exact clocks and no snapshot a leader's reading is never behind: entries carry its tick.
        var plain = cluster(3, new RaftNode(config, List.of(N1)), Map.of());
        plain.network().runUntil(new SimTime(20), 1000);
        assertEquals(10L, plain.subject().log().getFirst().time());
    }

    private void aLeaseNeedsAVoteRuleAndABoundOfAtLeastOne() {
        var base = new RaftConfig(10, 20, 4);
        assertThrows(IllegalArgumentException.class, () -> base.withLeaseBound(1100));
        assertThrows(IllegalArgumentException.class, () -> base.withVoteLease(true).withLeaseBound(999));
        assertThrows(IllegalArgumentException.class, () -> base.withVoteLease(true).withLeaseBound(-1));
        assertEquals(1100, base.withPreVote(true).withLeaseBound(1100).leaseBound());
        assertEquals(9L, base.withVoteLease(true).withLeaseBound(1100).leaseTicks());
        assertEquals(10L, base.withVoteLease(true).withLeaseBound(1000).leaseTicks());
        assertEquals(0L, base.leaseTicks());
        // Every other change keeps the bound; a cluster line keeps it too.
        var leasing = base.withVoteLease(true).withLeaseBound(1100);
        assertEquals(1100, leasing.withCheckQuorum(true).withSnapshotThreshold(5).withSessionTimeout(60).leaseBound());
        assertEquals(1100, new ClusterShape(3, 30, 60, 10, OptionalLong.empty(), OptionalInt.empty()).applyTo(leasing)
                .leaseBound());
        // Without a lease bound a lease read is served as a ReadIndex one: n2's echo answers it.
        var cluster = leading(LEASING.withLeaseBound(0), List.of(new Planned(13, N1, new RaftMessage.AppendReply(1, true, 1, 0)),
                        new Planned(17, N1, new RaftMessage.AppendReply(1, true, 1, 1))),
                List.of(), List.of(new Planned(15, N1, lease(1))));
        cluster.network().runUntil(new SimTime(20), 1000);
        assertEquals(List.of("t=19 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    private void leaseValuesPrintOnlyWhatIsSet() {
        assertEquals(ReadMode.LEASE, ReadMode.parse("lease"));
        assertEquals("lease", ReadMode.LEASE.label());
        assertThrows(IllegalArgumentException.class, () -> ReadMode.parse("leases"));
        assertEquals("QueryReply[sequence=2, answered=true, value=1, index=3, leaderHint=n1, lease=true]",
                QueryReply.answerUnderLease(2, "1", 3, N1).toString());
        assertEquals("QueryReply[sequence=2, answered=true, value=1, index=3, leaderHint=n1]",
                QueryReply.answer(2, "1", 3, N1).toString());
        assertThrows(IllegalArgumentException.class, () -> new QueryReply(2, false, null, 0, N1, true));
        assertEquals("QueryAnswered[key=x, value=1, index=3, mode=LEASE, invokedAt=4, attempts=1, lease=true]",
                new QueryAnswered("x", "1", 3, ReadMode.LEASE, 4, 1, true).toString());
        assertEquals("QueryAnswered[key=x, value=1, index=3, mode=LEASE, invokedAt=4, attempts=1]",
                new QueryAnswered("x", "1", 3, ReadMode.LEASE, 4, 1).toString());
        assertThrows(IllegalArgumentException.class, () -> new QueryAnswered("x", "1", 3, ReadMode.READ_INDEX, 4, 1, true));
        var snapshot = Snapshot.of(1, 1, Map.of(), Map.of(), Map.of(), Map.of(), 0, null, 7);
        assertEquals("Snapshot[index=1, term=1, values={}, sessions={}, executed=0, time=7]", snapshot.toString());
        assertThrows(IllegalArgumentException.class, () -> Snapshot.of(1, 1, Map.of(), Map.of(), Map.of(), Map.of(), 0, null, -1));
    }

    private void aSlowEchoStartsNoLaterLease() {
        // ADR-0029 item 8: n1 leads at t=12 and starts round 1. n2 got it at t=13 and counts its promise from then,
        // but its echo is slow: sent at t=18, it arrives at t=19, and with n1 it is a majority of three. The lease
        // still runs from the round's start, 12, to 12 + 8 = 20, not from the echo's arrival (19 to 27). Query 1,
        // arriving at t=20, finds no lease and waits for a round that no peer echoes.
        var cluster = leading(LEASING, List.of(new Planned(18, N1, new RaftMessage.AppendReply(1, true, 1, 1))),
                List.of(), List.of(new Planned(19, N1, lease(1))));
        cluster.network().runUntil(new SimTime(19), 1000);
        assertEquals(20L, cluster.subject().leaseEnd());
        cluster.network().runUntil(new SimTime(30), 1000);
        assertEquals(List.of(), receivedOfKind(cluster, N4, "QueryReply"));
    }

    private void oneEchoOfFiveStartsNoLease() {
        // ADR-0029 item 8: five servers; n1 leads from t=12 with the votes of n2 and n3. Only n2 echoes round 1, at
        // t=14: with n1 that is two of five, no majority, so n1 holds no lease (and commits nothing), and query 1,
        // arriving at t=16, waits.
        var five = List.of(N1, N2, N3, N4, new NodeId(5));
        NodeId client = new NodeId(6);
        var cluster = cluster(6, new RaftNode(LEASING, five), Map.of(
                N2, List.of(new Planned(11, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(13, N1, new RaftMessage.AppendReply(1, true, 1, 1))),
                N3, List.of(new Planned(11, N1, new RaftMessage.VoteReply(1, true))),
                client, List.of(new Planned(15, N1, lease(1)))));
        cluster.network().runUntil(new SimTime(15), 1000);
        assertEquals(0L, cluster.subject().leaseEnd());
        cluster.network().runUntil(new SimTime(30), 1000);
        assertEquals(List.of(), receivedOfKind(cluster, client, "QueryReply"));
    }
}
