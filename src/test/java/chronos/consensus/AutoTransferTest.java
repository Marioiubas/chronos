package chronos.consensus;

import chronos.consensus.RaftNodeTest.Cluster;
import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.MessageBody;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import chronos.testing.TestSupport.TestCase;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import static chronos.consensus.RaftNodeTest.cluster;
import static chronos.consensus.RaftNodeTest.observed;
import static chronos.consensus.RaftNodeTest.receivedOfKind;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0033: one real RaftNode (n1) choosing the target of an automatic transfer, against scripted peers. Every
 * link has latency 1, so a peer's message planned at t arrives at t + 1. {@code PROMPT}: n1 times out exactly 6
 * ticks after any reset (the minimum election timeout, and so the window for "heard from lately") and
 * heartbeats every 4 ticks as leader.
 */
public final class AutoTransferTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N5 = new NodeId(5);
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);
    private static final List<NodeId> FIVE = List.of(N1, N2, N3, N4, N5);
    private static final Membership ALL_FIVE = Membership.of(FIVE);
    private static final Membership OLD = Membership.of(List.of(N1, N2, N3));

    public static List<TestCase> cases() {
        var suite = new AutoTransferTest();
        return List.of(
                new TestCase("AutoTransferTest.anAutomaticTransferChoosesTheMostCaughtUpMember", suite::anAutomaticTransferChoosesTheMostCaughtUpMember),
                new TestCase("AutoTransferTest.anAutomaticTransferSkipsMembersNotHeardFromLately", suite::anAutomaticTransferSkipsMembersNotHeardFromLately),
                new TestCase("AutoTransferTest.aMemberNotHeardFromCountsFromTheLeadersElection", suite::aMemberNotHeardFromCountsFromTheLeadersElection),
                new TestCase("AutoTransferTest.theWindowIsTheMinimumElectionTimeout", suite::theWindowIsTheMinimumElectionTimeout),
                new TestCase("AutoTransferTest.anAutomaticTransferNeverChoosesALearner", suite::anAutomaticTransferNeverChoosesALearner),
                new TestCase("AutoTransferTest.anAutomaticTransferIsRefusedWhereANamedOneWouldBe", suite::anAutomaticTransferIsRefusedWhereANamedOneWouldBe),
                new TestCase("AutoTransferTest.theChoiceIsMadeOnceAndRunsAsANamedTransfer", suite::theChoiceIsMadeOnceAndRunsAsANamedTransfer),
                new TestCase("AutoTransferTest.automaticTransfersStaySafeUnderFaultsInEveryConfiguration", suite::automaticTransfersStaySafeUnderFaultsInEveryConfiguration)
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

    private static Planned vote(long at, long term) {
        return new Planned(at, N1, new RaftMessage.VoteReply(term, true));
    }

    private static Planned ack(long at, long term, long match) {
        return new Planned(at, N1, new RaftMessage.AppendReply(term, true, match));
    }

    private static void run(Cluster cluster, long until) {
        cluster.network().runUntil(new SimTime(until), 10_000);
    }

    private static void input(Cluster cluster, long at, MessageBody body) {
        cluster.network().scheduleInput(new SimTime(at), N1, body);
    }

    /** All five servers are members; n2's and n3's votes at t=6 make n1 leader of term 1 at t=7 (no-op, index 1). */
    private static Cluster fiveMembers(Map<NodeId, List<Planned>> plans, List<LogEntry> log) {
        return cluster(5, new RaftNode(PROMPT, FIVE, ALL_FIVE, log), plans);
    }

    private void anAutomaticTransferChoosesTheMostCaughtUpMember() {
        // n1 leads from t=7 and appends "a" at t=8 (index 2). By t=12 n2 has acknowledged index 1 (heard at 9), n3
        // and n4 index 2 (heard at 11), n5 nothing (its clock counts from t=7: 5 ticks, still within 6). The most
        // caught-up are n3 and n4; n3 comes first after n1, and holds the whole log, so it is told to time out at once.
        var cluster = fiveMembers(plans(N2, List.of(vote(6, 1), ack(8, 1, 1)),
                N3, List.of(vote(6, 1), ack(8, 1, 1), ack(10, 1, 2)), N4, List.of(ack(8, 1, 1), ack(10, 1, 2))), List.of());
        input(cluster, 8, new ClientCommand("a"));
        input(cluster, 12, new AutoTransfer());
        run(cluster, 18);
        assertEquals(List.of("t=12 TransferStarted[term=1, target=n3]"), observed(cluster, TransferStarted.class));
        assertEquals(List.of("t=13 TimeoutNow[term=1]"), receivedOfKind(cluster, N3, "TimeoutNow"));
        assertEquals(List.of(), receivedOfKind(cluster, N4, "TimeoutNow"));
        // n3 never stands here, so the transfer aborts after the minimum timeout, as a named one does.
        assertEquals(List.of("t=18 TransferAborted[term=1, target=n3]"), observed(cluster, TransferAborted.class));
        assertEquals(List.of(), observed(cluster, AutoTransferRejected.class));
        // The leader counts what a member is known to store (its match index), not what it guesses it lacks (its
        // next index): from an inherited log of one entry every next index starts at 2, and only n3 has said it
        // stores index 1, so n3 is chosen, not n2.
        var inherited = fiveMembers(plans(N2, List.of(vote(6, 1)), N3, List.of(vote(6, 1), ack(8, 1, 1))),
                List.of(new LogEntry(1, "x")));
        input(inherited, 10, new AutoTransfer());
        run(inherited, 10);
        assertEquals(List.of("t=10 TransferStarted[term=1, target=n3]"), observed(inherited, TransferStarted.class));
    }

    private void anAutomaticTransferSkipsMembersNotHeardFromLately() {
        // n1 leads from t=7; n2, n3 and n4 acknowledge the no-op at t=9, and n3 answers its heartbeat of t=11 with
        // a refusal at t=13. A refusal counts: n3 answered, as CheckQuorum counts it.
        var plans = plans(N2, List.of(vote(6, 1), ack(8, 1, 1)), N3, List.of(vote(6, 1), ack(8, 1, 1),
                new Planned(12, N1, new RaftMessage.AppendReply(1, false, 0))), N4, List.of(ack(8, 1, 1)));
        // At t=15, 6 ticks after t=9, n2 and n4 are no longer heard from lately, nor is n5 (8 ticks after t=7):
        // only n3 qualifies.
        var late = fiveMembers(plans, List.of());
        input(late, 15, new AutoTransfer());
        run(late, 16);
        assertEquals(List.of("t=15 TransferStarted[term=1, target=n3]"), observed(late, TransferStarted.class));
        assertEquals(List.of("t=16 TimeoutNow[term=1]"), receivedOfKind(late, N3, "TimeoutNow"));
        // One tick earlier n2 still qualifies (5 ticks), and comes first among the equally caught-up.
        var early = fiveMembers(plans, List.of());
        input(early, 14, new AutoTransfer());
        run(early, 14);
        assertEquals(List.of("t=14 TransferStarted[term=1, target=n2]"), observed(early, TransferStarted.class));
    }

    private void aMemberNotHeardFromCountsFromTheLeadersElection() {
        // Three members; n2's vote makes n1 leader at t=7, and nobody answers it. At t=12 (5 ticks into its
        // leadership) both others still qualify and n2 comes first; at t=13 (6 ticks) neither does.
        var young = cluster(3, new RaftNode(PROMPT, List.of(N1, N2, N3), OLD, List.of()), plans(N2, List.of(vote(6, 1))));
        input(young, 12, new AutoTransfer());
        run(young, 12);
        assertEquals(List.of("t=12 TransferStarted[term=1, target=n2]"), observed(young, TransferStarted.class));
        var old = cluster(3, new RaftNode(PROMPT, List.of(N1, N2, N3), OLD, List.of()), plans(N2, List.of(vote(6, 1))));
        input(old, 13, new AutoTransfer());
        run(old, 13);
        assertEquals(List.of("t=13 AutoTransferRejected[reason=NO_TARGET]"), observed(old, AutoTransferRejected.class));
        assertEquals(List.of(), observed(old, TransferStarted.class));
        // Each leadership counts afresh: n2 answered n1's first leadership at t=9; n3, leader of term 2, deposes n1
        // at t=11; n1 times out at t=17 and n2's vote makes it leader of term 3 at t=18. At t=19 n2's reply of
        // term 1 is forgotten (10 ticks old), and n2 qualifies from the election, as n3 does: n2 comes first.
        var again = cluster(3, new RaftNode(PROMPT, List.of(N1, N2, N3), OLD, List.of()), plans(
                N2, List.of(vote(6, 1), ack(8, 1, 1), vote(17, 3)),
                N3, List.of(new Planned(10, N1, new RaftMessage.AppendEntries(2, 0, 0, List.of(), 0)))));
        input(again, 19, new AutoTransfer());
        run(again, 19);
        assertEquals(new RaftState(3, Role.LEADER, N1, N1), again.subject().state());
        assertEquals(List.of("t=19 TransferStarted[term=3, target=n2]"), observed(again, TransferStarted.class));
        // Only replies of the leader's own term count: n2's late reply of term 1, arriving at t=19, does not, so at
        // t=24, 6 ticks into term 3 with no reply of term 3, nobody qualifies.
        var stale = cluster(3, new RaftNode(PROMPT, List.of(N1, N2, N3), OLD, List.of()), plans(
                N2, List.of(vote(6, 1), ack(8, 1, 1), vote(17, 3), ack(18, 1, 1)),
                N3, List.of(new Planned(10, N1, new RaftMessage.AppendEntries(2, 0, 0, List.of(), 0)))));
        input(stale, 24, new AutoTransfer());
        run(stale, 24);
        assertEquals(List.of("t=24 AutoTransferRejected[reason=NO_TARGET]"), observed(stale, AutoTransferRejected.class));
        // A crash ends a leadership without a step-down, and the next one still counts afresh: n1 leads term 1 from
        // t=7 and hears n2 at t=9, crashes at t=10 and recovers at t=11; its timer fires at t=17 and n2's vote makes it
        // leader of term 2 at t=18. At t=19 n2's reply of t=9 (10 ticks old) is forgotten: both count from t=18.
        var recovered = cluster(3, new RaftNode(PROMPT, List.of(N1, N2, N3), OLD, List.of()), plans(
                N2, List.of(vote(6, 1), ack(8, 1, 1), vote(17, 2))));
        recovered.network().scheduleCrash(new SimTime(10), N1);
        recovered.network().scheduleRecover(new SimTime(11), N1);
        input(recovered, 19, new AutoTransfer());
        run(recovered, 19);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), recovered.subject().state());
        assertEquals(List.of("t=19 TransferStarted[term=2, target=n2]"), observed(recovered, TransferStarted.class));
    }

    /** The transfers started in a cluster, as {@code t=TICK TransferStarted[...]}. */
    private static List<String> started(RaftCluster cluster) {
        var lines = new ArrayList<String>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(SimTime time, NodeId _, TransferStarted started)) {
                lines.add("t=" + time.ticks() + " " + started);
            }
        }
        return lines;
    }

    private void theWindowIsTheMinimumElectionTimeout() {
        // Timeouts 20 to 40, so the window (20 ticks) is not the maximum timeout. In an idle cluster on fixed
        // latency 2, n1 leads from t=27 and heartbeats every 8 ticks: n2's reply to the heartbeat of t=51 reaches n1
        // at t=55, and n2 crashes at t=60, before the heartbeat of t=59 reaches it. Every match index is 1.
        for (long asked : List.of(75L, 90L)) {
            var cluster = new RaftCluster(Topology.fullMesh(5, 2), new RaftConfig(20, 40, 8), NetworkConditions.FIXED);
            var network = cluster.network();
            network.runUntil(new SimTime(59), 100_000);
            assertEquals(java.util.Optional.of(N1), cluster.currentLeader());
            network.scheduleCrash(new SimTime(60), N2);
            network.scheduleInput(new SimTime(asked), N1, new AutoTransfer());
            network.runUntil(new SimTime(asked), 100_000);
            long lastReply = network.trace().stream()
                    .filter(event -> event instanceof TraceEvent.Delivered(SimTime _, chronos.network.Message message)
                            && message.source().equals(N2) && message.destination().equals(N1))
                    .mapToLong(event -> event.time().ticks()).max().orElseThrow();
            assertEquals(55L, lastReply);
            // At t=75 n2 was last heard 20 ticks ago, at t=90 35: past the minimum timeout, within the maximum. So
            // n2, first after n1 among the equally caught-up, is passed over for n3, heard at t=71.
            assertEquals(List.of("t=" + asked + " TransferStarted[term=1, target=n3]"), started(cluster));
            assertEquals(List.of(), cluster.violations());
        }
    }

    private void anAutomaticTransferNeverChoosesALearner() {
        // n1 leads n1 to n3 from t=7 (n2's vote; n2 acknowledges the no-op at t=9). At t=10 it catches the spare n4
        // up ahead (ADR-0032), appends "a" at t=11 (index 2), and n4 acknowledges both entries by t=13. At t=14 n4
        // holds the most, but is no member; n3 was never heard from (7 ticks); n2 is chosen, and caught up first.
        var cluster = cluster(5, new RaftNode(PROMPT, FIVE, OLD, List.of()), plans(N2, List.of(vote(6, 1), ack(8, 1, 1)),
                N4, List.of(ack(11, 1, 1), ack(12, 1, 2))));
        input(cluster, 10, new CatchUp(N4));
        input(cluster, 11, new ClientCommand("a"));
        input(cluster, 14, new AutoTransfer());
        run(cluster, 15);
        assertEquals(List.of("t=14 TransferStarted[term=1, target=n2]"), observed(cluster, TransferStarted.class));
        assertEquals(List.of("t=15 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=["
                        + new LogEntry(1, "a") + "], leaderCommit=1]"),
                receivedOfKind(cluster, N2, "AppendEntries").stream().filter(line -> line.startsWith("t=15 ")).toList());
        assertEquals(List.of(), receivedOfKind(cluster, N4, "TimeoutNow"));
    }

    private void anAutomaticTransferIsRefusedWhereANamedOneWouldBe() {
        // A follower refuses: it does not lead.
        var follower = cluster(3, new RaftNode(new RaftConfig(50, 60, 10), List.of(N1, N2, N3), OLD, List.of()), Map.of());
        input(follower, 1, new AutoTransfer());
        run(follower, 1);
        assertEquals(List.of("t=1 AutoTransferRejected[reason=NOT_LEADER]"), observed(follower, AutoTransferRejected.class));
        // A transferring leader refuses another transfer of either kind.
        var transferring = cluster(3, new RaftNode(PROMPT, List.of(N1, N2, N3), OLD, List.of()), plans(N2, List.of(vote(6, 1))));
        input(transferring, 8, new AutoTransfer());
        input(transferring, 9, new AutoTransfer());
        input(transferring, 10, new TransferLeadership(N3));
        run(transferring, 10);
        assertEquals(List.of("t=8 TransferStarted[term=1, target=n2]"), observed(transferring, TransferStarted.class));
        assertEquals(List.of("t=9 AutoTransferRejected[reason=BUSY]"), observed(transferring, AutoTransferRejected.class));
        assertEquals(List.of("t=10 TransferRejected[target=n3, reason=BUSY]"), observed(transferring, TransferRejected.class));
        // A leader changing the membership refuses one too.
        var changing = cluster(5, new RaftNode(PROMPT, FIVE, OLD, List.of()), plans(N2, List.of(vote(6, 1), ack(8, 1, 1))));
        input(changing, 10, new AddServer(N4));
        input(changing, 11, new AutoTransfer());
        run(changing, 11);
        assertEquals(List.of("t=11 AutoTransferRejected[reason=BUSY]"), observed(changing, AutoTransferRejected.class));
        assertEquals(List.of(), observed(changing, TransferRejected.class));
        // A leader that is the only member has no one to choose: n2 is a spare.
        var alone = cluster(2, new RaftNode(PROMPT, List.of(N1, N2), Membership.of(List.of(N1)), List.of()), Map.of());
        input(alone, 7, new AutoTransfer());
        run(alone, 7);
        assertEquals(Role.LEADER, alone.subject().state().role());
        assertEquals(List.of("t=7 AutoTransferRejected[reason=NO_TARGET]"), observed(alone, AutoTransferRejected.class));
        assertEquals(List.of(), observed(alone, TransferStarted.class));
    }

    private void theChoiceIsMadeOnceAndRunsAsANamedTransfer() {
        // Every peer acknowledges the no-op at t=9. At t=10 n1 appends "a" (index 2), then is asked to transfer:
        // nobody holds index 2 yet, so all are equally caught up and n2 is chosen. n3 acknowledges index 2 first
        // (t=12) but is not told to time out: the target stays n2, told once it holds index 2 (t=13, received 14).
        var cluster = fiveMembers(plans(N2, List.of(vote(6, 1), ack(8, 1, 1), ack(12, 1, 2)),
                N3, List.of(vote(6, 1), ack(8, 1, 1), ack(11, 1, 2)), N4, List.of(ack(8, 1, 1)), N5, List.of(ack(8, 1, 1))),
                List.of());
        input(cluster, 10, new ClientCommand("a"));
        input(cluster, 10, new AutoTransfer());
        run(cluster, 16);
        assertEquals(List.of("t=10 TransferStarted[term=1, target=n2]"), observed(cluster, TransferStarted.class));
        assertEquals(List.of(), receivedOfKind(cluster, N3, "TimeoutNow"));
        assertEquals(List.of("t=14 TimeoutNow[term=1]"), receivedOfKind(cluster, N2, "TimeoutNow"));
        assertEquals(List.of("t=16 TransferAborted[term=1, target=n2]"), observed(cluster, TransferAborted.class));
        // A refused client operation names the chosen target as hint, as for a named transfer.
        var refusing = fiveMembers(plans(N2, List.of(vote(6, 1)), N3, List.of(vote(6, 1))), List.of());
        input(refusing, 8, new AutoTransfer());
        input(refusing, 9, new ClientCommand("b"));
        run(refusing, 9);
        assertEquals(List.of("t=9 CommandRejected[command=b, leaderHint=n2]"), observed(refusing, CommandRejected.class));
    }

    /**
     * A property, not a hand-derived run: five members and a writer, with jitter and loss, a follower crashed for
     * 50 ticks and, on even seeds, the leader cut off alone for 30. From t=70 the leader of the moment is handed an
     * automatic transfer every 20 ticks, and some server every 45. In each of the sixteen configurations (PreVote,
     * CheckQuorum, the vote lease, each with and without snapshots), on seeds 1 to 4: no violation, the target
     * rule included, and each automatic transfer delivered is answered in its tick by a start or a refusal.
     */
    private void automaticTransfersStaySafeUnderFaultsInEveryConfiguration() {
        var configs = new ArrayList<RaftConfig>();
        for (boolean preVote : List.of(false, true)) {
            for (boolean checkQuorum : List.of(false, true)) {
                for (boolean voteLease : List.of(false, true)) {
                    var config = new RaftConfig(20, 40, 8).withPreVote(preVote).withCheckQuorum(checkQuorum)
                            .withVoteLease(voteLease);
                    configs.add(config);
                    configs.add(config.withSnapshotThreshold(4));
                }
            }
        }
        var servers = List.of(N1, N2, N3, N4, N5);
        NodeId writer = new NodeId(6);
        var outcomes = new TreeMap<String, Integer>();
        for (RaftConfig config : configs) {
            for (long seed = 1; seed <= 4; seed++) {
                var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), config,
                        new NetworkConditions(seed, (int) (1 + seed % 2), (int) (seed % 3) * 50),
                        Map.of(writer, new RaftClient(servers, List.of(), RaftClient.Mode.EXACTLY_ONCE, 40, 20)));
                var network = cluster.network();
                for (int write = 0; write < 30; write++) {
                    network.scheduleInput(new SimTime(40 + 10L * write), writer, new ClientCommand("x=" + (write + 1)));
                }
                long crashAt = 60 + 13 * (seed % 5);
                for (long t = 50; t <= 400; t++) {
                    network.runUntil(new SimTime(t), 1_000_000);
                    var leader = cluster.currentLeader();
                    if (t == crashAt && leader.isPresent()) {
                        NodeId follower = servers.get(servers.indexOf(leader.get()) % 5 == 4 ? 0 : servers.indexOf(leader.get()) + 1);
                        network.scheduleCrash(new SimTime(t), follower);
                        network.scheduleRecover(new SimTime(t + 50), follower);
                    }
                    if (seed % 2 == 0 && t == 150 && leader.isPresent()) {
                        network.schedulePartition(new SimTime(t), List.of(leader.get()));
                        network.scheduleHeal(new SimTime(t + 30));
                    }
                    if (t >= 70 && t % 20 == 10 && leader.isPresent()) {
                        network.scheduleInput(new SimTime(t), leader.get(), new AutoTransfer());
                    }
                    if (t % 45 == 0) {
                        network.scheduleInput(new SimTime(t), servers.get((int) (t / 45) % 5), new AutoTransfer());
                    }
                }
                network.runUntil(new SimTime(500), 1_000_000);
                assertEquals(List.of(), cluster.violations());
                // Each automatic transfer a server received is answered in its tick, by a start or a refusal.
                var pending = new TreeMap<NodeId, Long>();
                for (TraceEvent event : network.trace()) {
                    switch (event) {
                        case TraceEvent.Input(SimTime time, NodeId node, AutoTransfer _, boolean delivered) when delivered -> {
                            assertFalse(pending.containsKey(node));
                            pending.put(node, time.ticks());
                        }
                        case TraceEvent.Observed(SimTime time, NodeId node, TransferStarted _) when pending.containsKey(node) -> {
                            assertEquals(time.ticks(), (long) pending.remove(node));
                            outcomes.merge("started", 1, Integer::sum);
                        }
                        case TraceEvent.Observed(SimTime time, NodeId node, AutoTransferRejected rejected) -> {
                            assertEquals(time.ticks(), (long) pending.remove(node));
                            outcomes.merge(rejected.reason().name(), 1, Integer::sum);
                        }
                        default -> { }
                    }
                }
                assertEquals(java.util.Map.of(), pending);
            }
        }
        // Every outcome happened somewhere: transfers started, and each reason for a refusal.
        assertEquals(java.util.Set.of("started", "NOT_LEADER", "BUSY", "NO_TARGET"), outcomes.keySet());
    }
}
