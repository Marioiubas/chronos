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
import static chronos.consensus.RaftNodeTest.observed;
import static chronos.consensus.RaftNodeTest.receivedOfKind;
import static chronos.testing.TestSupport.*;

/** ADR-0021: one real RaftNode (n1) changing or following membership, against scripted peers. */
public final class MembershipTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    /** n1 times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);
    private static final List<NodeId> THREE = List.of(N1, N2, N3);
    private static final List<NodeId> FOUR = List.of(N1, N2, N3, N4);
    private static final Membership FIRST_THREE = Membership.of(THREE);
    private static final Membership ALL_FOUR = Membership.of(FOUR);
    private static final LogEntry NOOP_1 = new LogEntry(1, RaftNode.NOOP);

    public static List<TestCase> cases() {
        var suite = new MembershipTest();
        return List.of(
                new TestCase("MembershipTest.spareStandsOnlyOnceItIsAMember", suite::spareStandsOnlyOnceItIsAMember),
                new TestCase("MembershipTest.anEmptyMembershipNeverStands", suite::anEmptyMembershipNeverStands),
                new TestCase("MembershipTest.outsiderStandsUncountedUntilItKnowsItsRemovalCommitted", suite::outsiderStandsUncountedUntilItKnowsItsRemovalCommitted),
                new TestCase("MembershipTest.knownRemovalNeverStandsUntilARecoveryForgetsIt", suite::knownRemovalNeverStandsUntilARecoveryForgetsIt),
                new TestCase("MembershipTest.votesAndAcknowledgementsCountOnlyMembers", suite::votesAndAcknowledgementsCountOnlyMembers),
                new TestCase("MembershipTest.additionCatchesUpThenAppendsAndCommitsItsConfiguration", suite::additionCatchesUpThenAppendsAndCommitsItsConfiguration),
                new TestCase("MembershipTest.readyAdditionWaitsForACommitInItsTerm", suite::readyAdditionWaitsForACommitInItsTerm),
                new TestCase("MembershipTest.aRoundOfAFullTimeoutIsNotFastEnough", suite::aRoundOfAFullTimeoutIsNotFastEnough),
                new TestCase("MembershipTest.slowRoundsAbortAfterTheTenth", suite::slowRoundsAbortAfterTheTenth),
                new TestCase("MembershipTest.learnerWithoutProgressIsAbandoned", suite::learnerWithoutProgressIsAbandoned),
                new TestCase("MembershipTest.removalIsReadyAtOnceAndStopsHeartbeatsToTheRemoved", suite::removalIsReadyAtOnceAndStopsHeartbeatsToTheRemoved),
                new TestCase("MembershipTest.leaderRemovingItselfStepsDownOnceItsRemovalCommits", suite::leaderRemovingItselfStepsDownOnceItsRemovalCommits),
                new TestCase("MembershipTest.leaderRemovingItselfChecksQuorumAndReadsWithoutItself", suite::leaderRemovingItselfChecksQuorumAndReadsWithoutItself),
                new TestCase("MembershipTest.changesAndTransfersAreRefusedUnlessALeaderCanMakeThem", suite::changesAndTransfersAreRefusedUnlessALeaderCanMakeThem),
                new TestCase("MembershipTest.leadershipLossAbortsTheChangeInItsOwnTerm", suite::leadershipLossAbortsTheChangeInItsOwnTerm),
                new TestCase("MembershipTest.truncatedConfigurationFallsBack", suite::truncatedConfigurationFallsBack),
                new TestCase("MembershipTest.voteLeaseRefusesUnlessATransferStartedTheElection", suite::voteLeaseRefusesUnlessATransferStartedTheElection),
                new TestCase("MembershipTest.snapshotsCarryTheLatestCompactedMembership", suite::snapshotsCarryTheLatestCompactedMembership)
        );
    }

    /** n1 as one of {@code servers}, starting from {@code bootstrap}, with an empty log. */
    private static RaftNode server(RaftConfig config, List<NodeId> servers, Membership bootstrap) {
        return new RaftNode(config, servers, bootstrap, List.of());
    }

    /** A plan whose single message n2 sends at t=6: its vote, which reaches n1 as it stands for term 1. */
    private static List<Planned> vote(Planned... then) {
        var plan = new ArrayList<Planned>();
        plan.add(new Planned(6, N1, new RaftMessage.VoteReply(1, true)));
        plan.addAll(List.of(then));
        return plan;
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

    private static Planned ack(long at, long match) {
        return new Planned(at, N1, new RaftMessage.AppendReply(1, true, match));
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

    /** The ticks at which {@code peer} received an AppendEntries. */
    private static List<Long> appendTicks(Cluster cluster, NodeId peer) {
        return receivedOfKind(cluster, peer, "AppendEntries").stream()
                .map(line -> Long.parseLong(line.substring(2, line.indexOf(' ')))).toList();
    }

    private static void run(Cluster cluster, long until) {
        cluster.network().runUntil(new SimTime(until), 10_000);
    }

    private void spareStandsOnlyOnceItIsAMember() {
        // A spare follows n2 from t=2, and is told to time out at t=16, but stands only after the
        // configuration entry that adds it arrives at t=21: its timer fires at t=27.
        var cluster = cluster(3, server(PROMPT, THREE, Membership.EMPTY), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(NOOP_1), 0)),
                        new Planned(15, N1, new RaftMessage.TimeoutNow(1)),
                        new Planned(20, N1, new RaftMessage.AppendEntries(1, 1, 1,
                                List.of(LogEntry.configuration(1, FIRST_THREE)), 0)))));
        run(cluster, 26);
        assertEquals(List.of(), fired(cluster, RaftNode.ELECTION_TIMER));
        assertEquals(List.of(), receivedOfKind(cluster, N2, "RequestVote"));
        assertEquals(new RaftState(1, Role.FOLLOWER, null, N2), cluster.subject().state());
        assertEquals(List.of("t=21 MembershipAdopted[index=2, membership=n1,n2,n3]"),
                observed(cluster, MembershipAdopted.class));
        run(cluster, 28);
        assertEquals(List.of(27L), fired(cluster, RaftNode.ELECTION_TIMER));
        assertEquals(List.of("t=28 RequestVote[term=2, lastLogIndex=2, lastLogTerm=1]"),
                receivedOfKind(cluster, N2, "RequestVote"));
        assertEquals(FIRST_THREE, cluster.subject().membership());
    }

    private void anEmptyMembershipNeverStands() {
        // No leader can make an empty configuration (the last member cannot be removed), but an initial log can hold
        // one. Uncommitted, it would let an outsider stand; empty, it never does (ADR-0021, decision 5).
        var node = new RaftNode(PROMPT, THREE, FIRST_THREE, List.of(NOOP_1, LogEntry.configuration(1, Membership.EMPTY)));
        var cluster = cluster(3, node, Map.of());
        run(cluster, 40);
        assertEquals(Membership.EMPTY, cluster.subject().membership());
        assertEquals(List.of(), fired(cluster, RaftNode.ELECTION_TIMER));
        assertEquals(List.of(), receivedOfKind(cluster, N2, "RequestVote"));
    }

    private void outsiderStandsUncountedUntilItKnowsItsRemovalCommitted() {
        // n2 tells n1 at t=2 that it is no longer a member, uncommitted: n1 still stands at t=8, asking only n2
        // and n3. One vote of two members is not enough, and n1's own does not count; the second elects it.
        // Its no-op commits only with both (t=15), and then n1 steps down for good.
        var cluster = cluster(3, server(PROMPT, THREE, FIRST_THREE), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                                List.of(NOOP_1, LogEntry.configuration(1, Membership.of(List.of(N2, N3)))), 0)),
                        new Planned(9, N1, new RaftMessage.VoteReply(2, true)),
                        new Planned(13, N1, new RaftMessage.AppendReply(2, true, 3))),
                N3, List.of(new Planned(11, N1, new RaftMessage.VoteReply(2, true)),
                        new Planned(14, N1, new RaftMessage.AppendReply(2, true, 3)))));
        cluster.network().scheduleInput(new SimTime(13), N1, new AddServer(N1));
        run(cluster, 11);
        assertEquals(new RaftState(2, Role.CANDIDATE, N1, null), cluster.subject().state());
        assertEquals(List.of("t=9 RequestVote[term=2, lastLogIndex=2, lastLogTerm=1]"),
                receivedOfKind(cluster, N2, "RequestVote"));
        run(cluster, 12);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), cluster.subject().state());
        // A leader outside its own membership makes no change.
        run(cluster, 14);
        assertEquals(List.of("t=13 MembershipChangeRejected[change=AddServer[server=n1], reason=BUSY]"),
                observed(cluster, MembershipChangeRejected.class));
        // n2's acknowledgement at t=14 is one of the two members: nothing commits yet.
        assertEquals(0L, cluster.subject().commitIndex());
        assertEquals(Role.LEADER, cluster.subject().state().role());
        run(cluster, 60);
        assertEquals(3L, cluster.subject().commitIndex());
        assertEquals(new RaftState(2, Role.FOLLOWER, N1, null), cluster.subject().state());
        assertEquals(List.of(8L), fired(cluster, RaftNode.ELECTION_TIMER));
    }

    private void knownRemovalNeverStandsUntilARecoveryForgetsIt() {
        // The removal arrives committed at t=2, so n1 cancels its timer and ignores a TimeoutNow.
        var cluster = cluster(3, server(PROMPT, THREE, FIRST_THREE), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                                List.of(NOOP_1, LogEntry.configuration(1, Membership.of(List.of(N2, N3)))), 2)),
                        new Planned(20, N1, new RaftMessage.TimeoutNow(1)))));
        run(cluster, 59);
        assertEquals(List.of(), fired(cluster, RaftNode.ELECTION_TIMER));
        assertEquals(List.of(), receivedOfKind(cluster, N3, "RequestVote"));
        assertEquals(new RaftState(1, Role.FOLLOWER, null, N2), cluster.subject().state());
        // A recovered n1 has forgotten the commit (it has no snapshot), so it stands again: at t=66.
        cluster.network().scheduleCrash(new SimTime(59), N1);
        cluster.network().scheduleRecover(new SimTime(60), N1);
        run(cluster, 67);
        assertEquals(List.of(66L), fired(cluster, RaftNode.ELECTION_TIMER));
        assertEquals(List.of("t=67 RequestVote[term=2, lastLogIndex=2, lastLogTerm=1]"),
                receivedOfKind(cluster, N3, "RequestVote"));
    }

    private void votesAndAcknowledgementsCountOnlyMembers() {
        // n4 is a server outside the membership: n1 asks it nothing and sends it nothing, and its vote (t=7) and
        // acknowledgement (t=10) do not count; n2's do (t=8, t=11).
        var cluster = cluster(4, server(PROMPT, FOUR, FIRST_THREE), plans(
                N2, List.of(new Planned(7, N1, new RaftMessage.VoteReply(1, true)), ack(10, 1)),
                N4, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)), ack(9, 1))));
        run(cluster, 7);
        assertEquals(Role.CANDIDATE, cluster.subject().state().role());
        run(cluster, 8);
        assertEquals(Role.LEADER, cluster.subject().state().role());
        run(cluster, 10);
        assertEquals(0L, cluster.subject().commitIndex());
        run(cluster, 11);
        assertEquals(1L, cluster.subject().commitIndex());
        run(cluster, 30);
        assertEquals(List.of(), receivedOfKind(cluster, N4, "RequestVote"));
        assertEquals(List.of(), receivedOfKind(cluster, N4, "AppendEntries"));
        assertEquals(List.of("t=7 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]"),
                receivedOfKind(cluster, N3, "RequestVote"));
    }

    /** n1 leads term 1 of n1 to n3 from t=7, n2's acknowledgement commits its no-op at t=9; n4 is a spare. */
    private static Cluster leading(Planned[] fromN2, Planned... fromN4) {
        var n2 = new ArrayList<Planned>(vote(ack(8, 1)));
        n2.addAll(List.of(fromN2));
        return cluster(4, server(PROMPT, FOUR, FIRST_THREE), plans(N2, n2, N4, List.of(fromN4)));
    }

    private void additionCatchesUpThenAppendsAndCommitsItsConfiguration() {
        // Round 1 starts at t=10 with target 1; n4 holds it at t=12, within 6 ticks, so the configuration entry
        // is appended at once (index 2). It commits with three of the four members, at t=15 and not t=14.
        var cluster = leading(new Planned[] {ack(13, 2)}, ack(11, 1), ack(14, 2));
        cluster.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        run(cluster, 14);
        assertEquals(List.of("t=10 MembershipChangeStarted[term=1, change=AddServer[server=n4]]"),
                observed(cluster, MembershipChangeStarted.class));
        assertEquals("t=11 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[" + NOOP_1 + "], leaderCommit=1]",
                receivedOfKind(cluster, N4, "AppendEntries").getFirst());
        assertTrue(observed(cluster, EntryAppended.class).contains(
                "t=12 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3,n4]"));
        assertEquals(List.of("t=12 MembershipAdopted[index=2, membership=n1,n2,n3,n4]"),
                observed(cluster, MembershipAdopted.class));
        assertTrue(receivedOfKind(cluster, N2, "AppendEntries").contains("t=13 AppendEntries[term=1, prevLogIndex=1,"
                + " prevLogTerm=1, entries=[" + LogEntry.configuration(1, ALL_FOUR) + "], leaderCommit=1]"));
        assertEquals(1L, cluster.subject().commitIndex());
        run(cluster, 40);
        assertEquals(2L, cluster.subject().commitIndex());
        assertEquals(List.of("t=15 MembershipChangeCommitted[term=1, change=AddServer[server=n4], index=2]"),
                observed(cluster, MembershipChangeCommitted.class));
        assertEquals(ALL_FOUR, cluster.subject().membership());
        assertEquals(List.of(), fired(cluster, RaftNode.CATCHUP_TIMER));
        // The next change starts at once.
        cluster.network().scheduleInput(new SimTime(41), N1, new RemoveServer(N4));
        run(cluster, 41);
        assertEquals(2, observed(cluster, MembershipChangeStarted.class).size());
    }

    private void readyAdditionWaitsForACommitInItsTerm() {
        // n4 is caught up at t=10, but no entry of term 1 has committed until n2's acknowledgement at t=13.
        var cluster = cluster(4, server(PROMPT, FOUR, FIRST_THREE), plans(
                N2, vote(ack(12, 1)), N4, List.of(ack(9, 1))));
        cluster.network().scheduleInput(new SimTime(8), N1, new AddServer(N4));
        run(cluster, 12);
        assertEquals(0L, cluster.subject().commitIndex());
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]"), observed(cluster, EntryAppended.class));
        run(cluster, 30);
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=13 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3,n4]"),
                observed(cluster, EntryAppended.class));
        // Ready since t=10, so its catch-up timer was cancelled then (firing on a ready change would fail).
        assertEquals(List.of(), fired(cluster, RaftNode.CATCHUP_TIMER));
        assertTrue(receivedOfKind(cluster, N3, "AppendEntries").contains("t=14 AppendEntries[term=1, prevLogIndex=0,"
                + " prevLogTerm=0, entries=[" + NOOP_1 + ", " + LogEntry.configuration(1, ALL_FOUR) + "], leaderCommit=1]"));
        // A command at t=10 reaches n4 while it waits; its progress at t=12 does not restart the cancelled timer.
        var progressing = cluster(4, server(PROMPT, FOUR, FIRST_THREE), plans(
                N2, vote(ack(12, 1)), N4, List.of(ack(9, 1), ack(11, 2))));
        progressing.network().scheduleInput(new SimTime(8), N1, new AddServer(N4));
        progressing.network().scheduleInput(new SimTime(10), N1, new ClientCommand("a"));
        run(progressing, 30);
        assertEquals(List.of("t=13 MembershipAdopted[index=3, membership=n1,n2,n3,n4]"),
                observed(progressing, MembershipAdopted.class));
        assertEquals(List.of(), fired(progressing, RaftNode.CATCHUP_TIMER));
    }

    private void aRoundOfAFullTimeoutIsNotFastEnough() {
        // Commands at t=8 and t=9 make round 1's target 3. n4 progresses at t=13 and holds 3 at t=16: exactly
        // 6 ticks, not within the timeout, so round 2 starts with the command of t=13 (target 4), done at t=18.
        var cluster = leading(new Planned[0], ack(12, 1), ack(15, 3), ack(17, 4));
        for (long at : new long[] {8, 9, 13}) {
            cluster.network().scheduleInput(new SimTime(at), N1, new ClientCommand("c" + at));
        }
        cluster.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        run(cluster, 30);
        assertEquals(List.of("t=18 MembershipAdopted[index=5, membership=n1,n2,n3,n4]"),
                observed(cluster, MembershipAdopted.class));
        assertEquals(List.of(), fired(cluster, RaftNode.CATCHUP_TIMER));
    }

    private void slowRoundsAbortAfterTheTenth() {
        // A command at every odd tick from t=9, so at an even tick t the leader's last index is (t - 6) / 2.
        // Round k starts at 10 + 8(k - 1) with that target; n4 progresses 4 ticks in and reaches the target 8
        // ticks in: never within the timeout, but never 6 ticks without progress. The tenth round ends at t=90.
        var fromN4 = new ArrayList<Planned>();
        for (int round = 1; round <= 10; round++) {
            long start = 10 + 8L * (round - 1);
            long target = (start - 6) / 2;
            fromN4.add(ack(start + 3, target - 1));
            fromN4.add(ack(start + 7, target));
        }
        var cluster = leading(new Planned[0], fromN4.toArray(Planned[]::new));
        for (long at = 9; at <= 99; at += 2) {
            cluster.network().scheduleInput(new SimTime(at), N1, new ClientCommand("c" + at));
        }
        cluster.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        run(cluster, 89);
        assertEquals(List.of(), observed(cluster, MembershipChangeAborted.class));
        run(cluster, 120);
        assertEquals(List.of("t=90 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=TIMEOUT]"),
                observed(cluster, MembershipChangeAborted.class));
        assertEquals(List.of(), observed(cluster, MembershipAdopted.class));
        assertEquals(List.of(), fired(cluster, RaftNode.CATCHUP_TIMER));
        // n4 gets nothing sent after the abort.
        assertTrue(appendTicks(cluster, N4).getLast() <= 91);
        assertEquals(FIRST_THREE, cluster.subject().membership());
    }

    private void learnerWithoutProgressIsAbandoned() {
        // A silent n4: the catch-up timer started at t=10 fires at t=16 and aborts; heartbeats then skip n4.
        var silent = leading(new Planned[0]);
        silent.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        silent.network().scheduleInput(new SimTime(20), N1, new AddServer(N4));
        run(silent, 19);
        assertEquals(List.of("t=16 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=TIMEOUT]"),
                observed(silent, MembershipChangeAborted.class));
        assertEquals(List.of(11L, 12L, 16L), appendTicks(silent, N4));
        assertEquals(List.of(16L), fired(silent, RaftNode.CATCHUP_TIMER));
        // It may be asked again.
        run(silent, 20);
        assertEquals(2, observed(silent, MembershipChangeStarted.class).size());
        // Progress at t=14 restarts the timer, which then fires at t=20.
        var once = leading(new Planned[0], ack(13, 0), ack(13, 0));
        once.network().scheduleInput(new SimTime(9), N1, new ClientCommand("a"));
        once.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        var progressing = leading(new Planned[0], ack(13, 1));
        progressing.network().scheduleInput(new SimTime(9), N1, new ClientCommand("a"));
        progressing.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        run(once, 30);
        run(progressing, 30);
        // A reply without progress does not restart it.
        assertEquals(List.of(16L), fired(once, RaftNode.CATCHUP_TIMER));
        assertEquals(List.of(20L), fired(progressing, RaftNode.CATCHUP_TIMER));
    }

    private void removalIsReadyAtOnceAndStopsHeartbeatsToTheRemoved() {
        // Four members: n2 and n3 elect n1 and commit its no-op. Removing n4 at t=10 appends the new
        // configuration at once; n2's acknowledgement then commits it, two of three. n4's late reply is ignored.
        var cluster = cluster(4, server(PROMPT, FOUR, ALL_FOUR), plans(
                N2, vote(ack(8, 1), ack(11, 2)),
                N3, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)), ack(8, 1)),
                N4, List.of(ack(12, 1))));
        cluster.network().scheduleInput(new SimTime(10), N1, new RemoveServer(N4));
        run(cluster, 40);
        assertTrue(observed(cluster, EntryAppended.class).contains(
                "t=10 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3]"));
        assertEquals(List.of("t=12 MembershipChangeCommitted[term=1, change=RemoveServer[server=n4], index=2]"),
                observed(cluster, MembershipChangeCommitted.class));
        assertEquals(List.of(8L), appendTicks(cluster, N4));
        assertEquals(List.of("t=11 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=["
                + LogEntry.configuration(1, FIRST_THREE) + "], leaderCommit=1]"),
                receivedOfKind(cluster, N2, "AppendEntries").stream().filter(line -> line.startsWith("t=11 ")).toList());
        assertEquals(Role.LEADER, cluster.subject().state().role());
    }

    private void leaderRemovingItselfStepsDownOnceItsRemovalCommits() {
        // n1 removes itself at t=10. It no longer counts itself: n2 alone (t=12) does not commit the new
        // configuration, n2 and n3 (t=13) do. Then n1 steps down, and never stands again.
        var cluster = cluster(3, server(PROMPT, THREE, FIRST_THREE), plans(
                N2, vote(ack(8, 1), ack(11, 2)), N3, List.of(ack(12, 2))));
        cluster.network().scheduleInput(new SimTime(10), N1, new RemoveServer(N1));
        cluster.network().scheduleInput(new SimTime(11), N1, new RemoveServer(N2));
        run(cluster, 12);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(1L, cluster.subject().commitIndex());
        assertEquals(List.of("t=11 MembershipChangeRejected[change=RemoveServer[server=n2], reason=BUSY]"),
                observed(cluster, MembershipChangeRejected.class));
        run(cluster, 60);
        assertEquals(2L, cluster.subject().commitIndex());
        assertEquals(List.of("t=13 MembershipChangeCommitted[term=1, change=RemoveServer[server=n1], index=2]"),
                observed(cluster, MembershipChangeCommitted.class));
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, null), cluster.subject().state());
        assertEquals(List.of(6L), fired(cluster, RaftNode.ELECTION_TIMER));
        assertEquals(List.of(), observed(cluster, MembershipChangeAborted.class));
        assertEquals(Membership.of(List.of(N2, N3)), cluster.subject().membership());
    }

    private void leaderRemovingItselfChecksQuorumAndReadsWithoutItself() {
        // With CheckQuorum, n1 removes itself at t=10, and n4, a client, asks a READ_INDEX query that arrives then.
        // n2 confirms the read's round at t=12, but n1 no longer counts itself: one of two members is not a
        // majority, so the query waits. At the quorum check of t=13, n2 alone is not a majority either: n1 steps
        // down, aborting the removal and refusing the query.
        var cluster = cluster(4, server(PROMPT.withCheckQuorum(true), THREE, FIRST_THREE), plans(
                N2, vote(ack(8, 1), new Planned(11, N1, new RaftMessage.AppendReply(1, true, 2, 1))),
                N4, List.of(new Planned(9, N1, new ClientQuery(1, "x", ReadMode.READ_INDEX)))));
        cluster.network().scheduleInput(new SimTime(10), N1, new RemoveServer(N1));
        run(cluster, 12);
        assertEquals(Membership.of(List.of(N2, N3)), cluster.subject().membership());
        assertEquals(Role.LEADER, cluster.subject().state().role());
        run(cluster, 14);
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, null), cluster.subject().state());
        assertEquals(List.of("t=13 MembershipChangeAborted[term=1, change=RemoveServer[server=n1], reason=LEADERSHIP_LOST]"),
                observed(cluster, MembershipChangeAborted.class));
        assertEquals(List.of("t=14 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]"),
                receivedOfKind(cluster, N4, "QueryReply"));
    }

    private void changesAndTransfersAreRefusedUnlessALeaderCanMakeThem() {
        var follower = cluster(4, server(PROMPT, FOUR, FIRST_THREE), Map.of());
        follower.network().scheduleInput(new SimTime(1), N1, new AddServer(N4));
        run(follower, 1);
        assertEquals(List.of("t=1 MembershipChangeRejected[change=AddServer[server=n4], reason=NOT_LEADER]"),
                observed(follower, MembershipChangeRejected.class));
        // A leader refuses what changes nothing, a second change, and a change during a transfer, and the reverse.
        var leader = leading(new Planned[0]);
        leader.network().scheduleInput(new SimTime(10), N1, new AddServer(N2));
        leader.network().scheduleInput(new SimTime(10), N1, new RemoveServer(N4));
        leader.network().scheduleInput(new SimTime(10), N1, new TransferLeadership(N4));
        leader.network().scheduleInput(new SimTime(11), N1, new AddServer(N4));
        leader.network().scheduleInput(new SimTime(12), N1, new RemoveServer(N3));
        leader.network().scheduleInput(new SimTime(12), N1, new TransferLeadership(N3));
        run(leader, 12);
        assertEquals(List.of("t=10 MembershipChangeRejected[change=AddServer[server=n2], reason=NO_CHANGE]",
                "t=10 MembershipChangeRejected[change=RemoveServer[server=n4], reason=NO_CHANGE]",
                "t=12 MembershipChangeRejected[change=RemoveServer[server=n3], reason=BUSY]"),
                observed(leader, MembershipChangeRejected.class));
        assertEquals(List.of("t=10 TransferRejected[target=n4, reason=NOT_MEMBER]",
                "t=12 TransferRejected[target=n3, reason=BUSY]"), observed(leader, TransferRejected.class));
        var transferring = leading(new Planned[0]);
        transferring.network().scheduleInput(new SimTime(10), N1, new TransferLeadership(N3));
        transferring.network().scheduleInput(new SimTime(11), N1, new AddServer(N4));
        run(transferring, 11);
        assertEquals(List.of("t=11 MembershipChangeRejected[change=AddServer[server=n4], reason=BUSY]"),
                observed(transferring, MembershipChangeRejected.class));
        // The only member cannot be removed; a change for a node that is not a server is invalid input.
        var alone = cluster(2, server(PROMPT, List.of(N1, N2), Membership.of(List.of(N1))), Map.of());
        alone.network().scheduleInput(new SimTime(7), N1, new RemoveServer(N1));
        run(alone, 7);
        assertEquals(Role.LEADER, alone.subject().state().role());
        assertEquals(List.of("t=7 MembershipChangeRejected[change=RemoveServer[server=n1], reason=LAST_MEMBER]"),
                observed(alone, MembershipChangeRejected.class));
        // One of two can be: the leader alone is then a majority, so the removal commits as it is appended.
        var pair = cluster(2, server(PROMPT, List.of(N1, N2), Membership.of(List.of(N1, N2))), plans(N2, vote(ack(8, 1))));
        pair.network().scheduleInput(new SimTime(10), N1, new RemoveServer(N2));
        run(pair, 10);
        assertEquals(List.of("t=10 MembershipChangeCommitted[term=1, change=RemoveServer[server=n2], index=2]"),
                observed(pair, MembershipChangeCommitted.class));
        var outsider = cluster(4, server(PROMPT, THREE, FIRST_THREE), Map.of());
        outsider.network().scheduleInput(new SimTime(1), N1, new AddServer(N4));
        assertThrows(IllegalArgumentException.class, () -> run(outsider, 1));
        // A bootstrap member must be a server.
        assertThrows(IllegalArgumentException.class, () -> server(PROMPT, THREE, ALL_FOUR));
    }

    private void leadershipLossAbortsTheChangeInItsOwnTerm() {
        // n3's vote request of term 5 reaches the leader at t=13, while n4 is still being caught up.
        var n3 = cluster(4, server(PROMPT, FOUR, FIRST_THREE), plans(
                N2, vote(ack(8, 1)), N3, List.of(new Planned(12, N1, new RaftMessage.RequestVote(5, 0, 0)))));
        n3.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        run(n3, 13);
        assertEquals(List.of("t=13 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=LEADERSHIP_LOST]"),
                observed(n3, MembershipChangeAborted.class));
        assertEquals(new RaftState(5, Role.FOLLOWER, null, null), n3.subject().state());
        // Its catch-up timer was cancelled (firing on a follower would fail), though n1 keeps standing.
        run(n3, 40);
        assertEquals(List.of(), fired(n3, RaftNode.CATCHUP_TIMER));
        assertEquals(1, observed(n3, MembershipChangeAborted.class).size());
        // A crash forgets the change without an observation: the only member, leading again from t=15 after its
        // recovery, may start another at t=16.
        var crashed = cluster(2, server(PROMPT, List.of(N1, N2), Membership.of(List.of(N1))), Map.of());
        crashed.network().scheduleInput(new SimTime(7), N1, new AddServer(N2));
        crashed.network().scheduleCrash(new SimTime(8), N1);
        crashed.network().scheduleRecover(new SimTime(9), N1);
        crashed.network().scheduleInput(new SimTime(16), N1, new AddServer(N2));
        run(crashed, 16);
        assertEquals(List.of("t=7 MembershipChangeStarted[term=1, change=AddServer[server=n2]]",
                "t=16 MembershipChangeStarted[term=2, change=AddServer[server=n2]]"),
                observed(crashed, MembershipChangeStarted.class));
        assertEquals(List.of(), observed(crashed, MembershipChangeRejected.class));
    }

    private void truncatedConfigurationFallsBack() {
        // n2 (term 1) adds n4 in n1's log at t=2; n3, leader of term 2, replaces that entry at t=4.
        var cluster = cluster(4, server(new RaftConfig(50, 60, 10), FOUR, FIRST_THREE), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                        List.of(NOOP_1, LogEntry.configuration(1, ALL_FOUR)), 0))),
                N3, List.of(new Planned(3, N1, new RaftMessage.AppendEntries(2, 1, 1,
                        List.of(new LogEntry(2, RaftNode.NOOP)), 0)),
                        // A later conflict after the configuration changes nothing about it.
                        new Planned(5, N1, new RaftMessage.AppendEntries(2, 2, 2, List.of(new LogEntry(2, "a")), 0)))));
        run(cluster, 30);
        assertEquals(List.of("t=2 MembershipAdopted[index=2, membership=n1,n2,n3,n4]",
                "t=4 MembershipAdopted[index=0, membership=n1,n2,n3]"), observed(cluster, MembershipAdopted.class));
        assertEquals(FIRST_THREE, cluster.subject().membership());
        assertEquals(List.of(NOOP_1, new LogEntry(2, RaftNode.NOOP), new LogEntry(2, "a")), cluster.subject().log());
    }

    private void voteLeaseRefusesUnlessATransferStartedTheElection() {
        // n1 hears n2 lead at t=2. n3's request of term 5 arrives at t=7, within 6 ticks: refused in term 1.
        // n1's timer fires at t=8 (a pre-vote, which keeps its term); term 6 then arrives at t=8, when the lease
        // has run out: adopted and granted.
        var leased = PROMPT.withPreVote(true).withVoteLease(true);
        var follower = cluster(3, server(leased, THREE, FIRST_THREE), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0))),
                N3, List.of(new Planned(6, N1, new RaftMessage.RequestVote(5, 0, 0)),
                        new Planned(7, N1, new RaftMessage.RequestVote(6, 0, 0)))));
        run(follower, 9);
        assertEquals(List.of("t=8 VoteReply[term=1, granted=false]", "t=9 VoteReply[term=6, granted=true]"),
                receivedOfKind(follower, N3, "VoteReply"));
        assertEquals(new RaftState(6, Role.FOLLOWER, N3, null), follower.subject().state());
        // A leader with the lease keeps leading through a higher term, unless a transfer started the election.
        var leader = cluster(3, server(PROMPT.withVoteLease(true), THREE, FIRST_THREE), plans(
                N2, vote(), N3, List.of(new Planned(9, N1, new RaftMessage.RequestVote(9, 0, 0)),
                        new Planned(11, N1, new RaftMessage.RequestVote(9, 0, 0, true)))));
        run(leader, 11);
        assertEquals(List.of("t=11 VoteReply[term=1, granted=false]"), receivedOfKind(leader, N3, "VoteReply"));
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), leader.subject().state());
        run(leader, 13);
        assertEquals(new RaftState(9, Role.FOLLOWER, null, null), leader.subject().state());
        // Without the lease the first request already deposes it.
        var plain = cluster(3, server(PROMPT, THREE, FIRST_THREE), plans(
                N2, vote(), N3, List.of(new Planned(9, N1, new RaftMessage.RequestVote(9, 0, 0)))));
        run(plain, 10);
        assertEquals(new RaftState(9, Role.FOLLOWER, null, null), plain.subject().state());
    }

    private void snapshotsCarryTheLatestCompactedMembership() {
        // n1 applies the no-op, n4's addition, and "a" at t=2 and compacts them at threshold 2; then "b" and "c"
        // at t=4, compacting again: both snapshots keep the membership of the entry at index 2.
        var compacting = new RaftConfig(50, 60, 10).withSnapshotThreshold(2);
        var cluster = cluster(4, server(compacting, FOUR, FIRST_THREE), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                                List.of(NOOP_1, LogEntry.configuration(1, ALL_FOUR), new LogEntry(1, "a")), 3)),
                        new Planned(3, N1, new RaftMessage.AppendEntries(1, 3, 1,
                                List.of(new LogEntry(1, "b"), new LogEntry(1, "c")), 5)))));
        run(cluster, 2);
        assertEquals(3L, cluster.subject().snapshotIndex());
        assertEquals(ALL_FOUR, cluster.subject().snapshot().orElseThrow().membership());
        run(cluster, 4);
        assertEquals(5L, cluster.subject().snapshotIndex());
        assertEquals(ALL_FOUR, cluster.subject().snapshot().orElseThrow().membership());
        assertEquals(ALL_FOUR, cluster.subject().membership());
        // A spare installing a snapshot with a membership that includes it adopts it and stands; one without
        // a membership leaves it without one.
        var values = new TreeMap<String, String>();
        var sessions = new TreeMap<NodeId, java.util.TreeSet<Long>>();
        var spare = cluster(3, server(PROMPT, THREE, Membership.EMPTY), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.InstallSnapshot(1, Snapshot.of(2, 1, values, sessions, 2))),
                        new Planned(3, N1, new RaftMessage.InstallSnapshot(1,
                                Snapshot.of(4, 1, values, sessions, 4, FIRST_THREE))),
                        // As leader of term 2, n2 sends one further on with the same membership.
                        new Planned(12, N1, new RaftMessage.InstallSnapshot(2,
                                Snapshot.of(6, 1, values, sessions, 6, FIRST_THREE))))));
        run(spare, 3);
        assertEquals(Membership.EMPTY, spare.subject().membership());
        assertEquals(List.of(), observed(spare, MembershipAdopted.class));
        run(spare, 11);
        assertEquals(List.of("t=4 MembershipAdopted[index=4, membership=n1,n2,n3]"), observed(spare, MembershipAdopted.class));
        assertEquals(List.of(10L), fired(spare, RaftNode.ELECTION_TIMER));
        // The same membership, now from index 6, is observed again: the monitor checks a configuration entry
        // against where its node's membership comes from.
        run(spare, 13);
        assertEquals(List.of("t=4 MembershipAdopted[index=4, membership=n1,n2,n3]",
                "t=13 MembershipAdopted[index=6, membership=n1,n2,n3]"), observed(spare, MembershipAdopted.class));
    }
}
