package chronos.consensus;

import chronos.consensus.RaftNodeTest.Cluster;
import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.NetworkConditions;
import chronos.network.Observation;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import chronos.testing.TestSupport.TestCase;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.TreeMap;
import java.util.TreeSet;
import static chronos.consensus.RaftNodeTest.cluster;
import static chronos.consensus.RaftNodeTest.observed;
import static chronos.consensus.RaftNodeTest.receivedOfKind;
import static chronos.testing.TestSupport.*;

/** ADR-0032: one real RaftNode (n1) making or following joint changes and catching servers up ahead, against scripted peers. */
public final class JointConsensusTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N5 = new NodeId(5);
    /** n1 times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);
    private static final List<NodeId> FIVE = List.of(N1, N2, N3, N4, N5);
    private static final Membership OLD = Membership.of(List.of(N1, N2, N3));
    private static final Membership NEW = Membership.of(List.of(N1, N4, N5));
    private static final Membership JOINT = OLD.jointWith(NEW);
    private static final LogEntry NOOP_1 = new LogEntry(1, RaftNode.NOOP);

    public static List<TestCase> cases() {
        var suite = new JointConsensusTest();
        return List.of(
                new TestCase("JointConsensusTest.jointMajoritiesNeedBothHalves", suite::jointMajoritiesNeedBothHalves),
                new TestCase("JointConsensusTest.aJointChangeCatchesUpThenCommitsBothConfigurations", suite::aJointChangeCatchesUpThenCommitsBothConfigurations),
                new TestCase("JointConsensusTest.aJointChangeWaitsOnItsSlowestLearner", suite::aJointChangeWaitsOnItsSlowestLearner),
                new TestCase("JointConsensusTest.aJointChangeAddingNoServerIsReadyAtOnce", suite::aJointChangeAddingNoServerIsReadyAtOnce),
                new TestCase("JointConsensusTest.aJointCandidateNeedsBothMajoritiesAndCompletesTheChange", suite::aJointCandidateNeedsBothMajoritiesAndCompletesTheChange),
                new TestCase("JointConsensusTest.aJointCandidateWithOnlyTheNewMajorityLoses", suite::aJointCandidateWithOnlyTheNewMajorityLoses),
                new TestCase("JointConsensusTest.aLeaderOutsideTheNewMembershipStepsDownOnceItCommits", suite::aLeaderOutsideTheNewMembershipStepsDownOnceItCommits),
                new TestCase("JointConsensusTest.nothingElseStartsDuringTheJointPhase", suite::nothingElseStartsDuringTheJointPhase),
                new TestCase("JointConsensusTest.anHeirRefusesChangesUntilItsOwnCNewCommits", suite::anHeirRefusesChangesUntilItsOwnCNewCommits),
                new TestCase("JointConsensusTest.anInheritedUncommittedEntryStillMakesAChangeWait", suite::anInheritedUncommittedEntryStillMakesAChangeWait),
                new TestCase("JointConsensusTest.aServerCaughtUpAheadIsReadyAtOnce", suite::aServerCaughtUpAheadIsReadyAtOnce),
                new TestCase("JointConsensusTest.aCatchUpAheadHasNoDeadlineAndEndsWithTheLeadership", suite::aCatchUpAheadHasNoDeadlineAndEndsWithTheLeadership),
                new TestCase("JointConsensusTest.aRecoveredLeaderForgetsItsLearners", suite::aRecoveredLeaderForgetsItsLearners),
                new TestCase("JointConsensusTest.aServerOfTheOldHalfStandsDuringTheJointPhase", suite::aServerOfTheOldHalfStandsDuringTheJointPhase),
                new TestCase("JointConsensusTest.snapshotsAndTruncationsKeepTheJointConfiguration", suite::snapshotsAndTruncationsKeepTheJointConfiguration),
                new TestCase("JointConsensusTest.decisionsNeedBothHalvesAcrossACut", suite::decisionsNeedBothHalvesAcrossACut),
                new TestCase("JointConsensusTest.jointChangesStaySafeUnderFaultsInEveryConfiguration", suite::jointChangesStaySafeUnderFaultsInEveryConfiguration),
                new TestCase("JointConsensusTest.transitionsAndInputErrorsAreExact", suite::transitionsAndInputErrorsAreExact),
                new TestCase("JointConsensusTest.aLeaderOutsideItsMembershipDoesNotCatchItselfUp", suite::aLeaderOutsideItsMembershipDoesNotCatchItselfUp),
                new TestCase("JointConsensusTest.aJointChangeWaitsForAServerCaughtUpAhead", suite::aJointChangeWaitsForAServerCaughtUpAhead),
                new TestCase("JointConsensusTest.anAdditionKeepsAnotherServerCaughtUpAhead", suite::anAdditionKeepsAnotherServerCaughtUpAhead),
                new TestCase("JointConsensusTest.aPreCandidateInAJointConfigurationAsksBothHalves", suite::aPreCandidateInAJointConfigurationAsksBothHalves)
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

    private static Planned ack(long at, long match) {
        return new Planned(at, N1, new RaftMessage.AppendReply(1, true, match));
    }

    private static Planned ack(long at, long term, long match) {
        return new Planned(at, N1, new RaftMessage.AppendReply(term, true, match));
    }

    private static void run(Cluster cluster, long until) {
        cluster.network().runUntil(new SimTime(until), 10_000);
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

    /** n1 leads term 1 of n1 to n3 from t=7 (n2's vote at t=6), and n2's acknowledgement at t=8 commits its no-op at t=9. */
    private static Cluster leading(Map<NodeId, List<Planned>> extra) {
        var all = new TreeMap<NodeId, List<Planned>>();
        var n2 = new ArrayList<Planned>(List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)), ack(8, 1)));
        n2.addAll(extra.getOrDefault(N2, List.of()));
        all.put(N2, n2);
        extra.forEach((node, plan) -> {
            if (!node.equals(N2)) {
                all.put(node, plan);
            }
        });
        return cluster(5, new RaftNode(PROMPT, FIVE, OLD, List.of()), all);
    }

    /** Like {@link #leading}, on a network of {@code size} nodes: those after n5 are scripted peers but not servers. */
    private static Cluster leadingOn(int size, Map<NodeId, List<Planned>> extra) {
        var all = new TreeMap<NodeId, List<Planned>>();
        var n2 = new ArrayList<Planned>(List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)), ack(8, 1)));
        n2.addAll(extra.getOrDefault(N2, List.of()));
        all.put(N2, n2);
        extra.forEach((node, plan) -> {
            if (!node.equals(N2)) {
                all.put(node, plan);
            }
        });
        return cluster(size, new RaftNode(PROMPT, FIVE, OLD, List.of()), all);
    }

    private void jointMajoritiesNeedBothHalves() {
        assertEquals("n1,n2,n3->n1,n4,n5", JOINT.toString());
        assertEquals(Membership.of(FIVE).members(), JOINT.members());
        assertTrue(JOINT.isJoint() && JOINT.contains(N2) && JOINT.contains(N5));
        assertFalse(JOINT.isMajority(List.of(N1, N2, N3)));
        assertFalse(JOINT.isMajority(List.of(N1, N4, N5)));
        assertTrue(JOINT.isMajority(List.of(N2, N3, N4, N5)));
        assertTrue(JOINT.isMajority(List.of(N1, N2, N4)));
        assertEquals(NEW, JOINT.leaving());
        assertTrue(OLD.mayChangeTo(JOINT) && JOINT.mayChangeTo(NEW));
        assertFalse(OLD.mayChangeTo(NEW) || JOINT.mayChangeTo(OLD) || JOINT.mayChangeTo(JOINT));
        assertThrows(IllegalStateException.class, () -> JOINT.with(N4));
        assertThrows(IllegalStateException.class, OLD::leaving);
        assertThrows(IllegalArgumentException.class, () -> new JointChange(JOINT));
        assertThrows(IllegalArgumentException.class, () -> new JointChange(Membership.EMPTY));
        assertThrows(IllegalArgumentException.class, () -> new Membership(OLD.incoming(), OLD.incoming()));
        assertThrows(IllegalArgumentException.class, () -> new Membership(new TreeSet<>(), OLD.incoming()));
        assertTrue(new JointChange(NEW).changes(OLD));
        assertFalse(new JointChange(OLD).changes(OLD));
    }

    private void aJointChangeCatchesUpThenCommitsBothConfigurations() {
        // At t=10 n1 catches n4 and n5 up from index 1; n4 holds the target (1) at t=12 and n5 at t=13, so round 1
        // ends at t=13, within 6 ticks, and C_old,new is appended at index 2. n4's acknowledgement (t=15) is a
        // majority of C_new with n1 but not of C_old; n2's (t=16) completes both, and C_new follows at once,
        // to n4 and n5 only. n4's acknowledgement at t=18 commits it.
        var cluster = leading(plans(N2, List.of(ack(15, 2)), N4, List.of(ack(11, 1), ack(14, 2), ack(17, 3)),
                N5, List.of(ack(12, 1))));
        cluster.network().scheduleInput(new SimTime(10), N1, new JointChange(NEW));
        run(cluster, 15);
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=13 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3->n1,n4,n5]"),
                observed(cluster, EntryAppended.class));
        assertEquals(1L, cluster.subject().commitIndex());
        run(cluster, 16);
        assertEquals(2L, cluster.subject().commitIndex());
        assertEquals(List.of("t=13 MembershipAdopted[index=2, membership=n1,n2,n3->n1,n4,n5]",
                "t=16 MembershipAdopted[index=3, membership=n1,n4,n5]"), observed(cluster, MembershipAdopted.class));
        run(cluster, 40);
        assertEquals(List.of("t=18 MembershipChangeCommitted[term=1, change=JointChange[target=n1,n4,n5], index=3]"),
                observed(cluster, MembershipChangeCommitted.class));
        assertEquals(List.of(), fired(cluster, RaftNode.CATCHUP_TIMER));
        // n2 and n3 get nothing sent after C_new is appended.
        assertTrue(receivedOfKind(cluster, N2, "AppendEntries").stream()
                .allMatch(line -> Long.parseLong(line.substring(2, line.indexOf(' '))) <= 16));
        assertEquals(NEW, cluster.subject().membership());
    }

    private void aJointChangeWaitsOnItsSlowestLearner() {
        // n4 holds the round's target (index 1) at t=15 and n5 never does: the round's timer runs from t=10 on n5's
        // progress, not n4's, so the change is given up at t=16.
        var cluster = leading(plans(N4, List.of(ack(14, 1))));
        cluster.network().scheduleInput(new SimTime(10), N1, new JointChange(NEW));
        run(cluster, 30);
        assertEquals(List.of("t=16 MembershipChangeAborted[term=1, change=JointChange[target=n1,n4,n5], reason=TIMEOUT]"),
                observed(cluster, MembershipChangeAborted.class));
        assertEquals(List.of(16L), fired(cluster, RaftNode.CATCHUP_TIMER));
    }

    private void aJointChangeAddingNoServerIsReadyAtOnce() {
        // A joint change to n1, n2 adds no server: C_old,new is appended on the request's tick, with no catch-up.
        var cluster = leading(plans());
        cluster.network().scheduleInput(new SimTime(10), N1, new JointChange(Membership.of(List.of(N1, N2))));
        run(cluster, 30);
        assertEquals("t=10 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3->n1,n2]",
                observed(cluster, EntryAppended.class).getLast());
        assertEquals(List.of(), fired(cluster, RaftNode.CATCHUP_TIMER));
    }

    /**
     * J2's cluster: n2, leading term 1, hands n1 C_old,new at t=2 and falls silent. n1 stands for term 2 at t=8; n2's,
     * n3's, and n4's votes arrive at t=9, 10, and 11. n2 and n4 acknowledge n1's no-op (index 3) at t=13 and t=14, and
     * n4 its C_new (index 4) at t=16.
     */
    private static Cluster heirOfALaterTerm() {
        return cluster(5, new RaftNode(PROMPT, FIVE, OLD, List.of()), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                                List.of(NOOP_1, LogEntry.configuration(1, JOINT)), 0)),
                        new Planned(8, N1, new RaftMessage.VoteReply(2, true)), ack(12, 2, 3)),
                N3, List.of(new Planned(9, N1, new RaftMessage.VoteReply(2, true))),
                N4, List.of(new Planned(10, N1, new RaftMessage.VoteReply(2, true)), ack(13, 2, 3), ack(15, 2, 4))));
    }

    private void aJointCandidateNeedsBothMajoritiesAndCompletesTheChange() {
        // n1 asks all four others. n2's and n3's votes (t=9, t=10) are a majority of C_old only; n4's (t=11) completes
        // C_new's.
        var cluster = heirOfALaterTerm();
        // At t=12 n1 leads term 2 with C_old,new of term 1 uncommitted: its configuration is joint, though no entry of
        // its own term is a configuration, so a removal and a transfer are refused for the joint configuration alone.
        cluster.network().scheduleInput(new SimTime(12), N1, new RemoveServer(N5));
        cluster.network().scheduleInput(new SimTime(12), N1, new TransferLeadership(N4));
        run(cluster, 10);
        assertEquals(new RaftState(2, Role.CANDIDATE, N1, null), cluster.subject().state());
        for (NodeId peer : List.of(N2, N3, N4, N5)) {
            assertEquals(List.of("t=9 RequestVote[term=2, lastLogIndex=2, lastLogTerm=1]"),
                    receivedOfKind(cluster, peer, "RequestVote"));
        }
        run(cluster, 11);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), cluster.subject().state());
        run(cluster, 12);
        assertEquals(List.of("t=12 MembershipChangeRejected[change=RemoveServer[server=n5], reason=BUSY]"),
                observed(cluster, MembershipChangeRejected.class));
        assertEquals(List.of("t=12 TransferRejected[target=n4, reason=BUSY]"), observed(cluster, TransferRejected.class));
        // Its no-op (index 3) commits with n2 and n4 at t=14, and C_old,new under it: n1 appends C_new for the change
        // it inherited, though no change of its own ends.
        run(cluster, 14);
        assertEquals(List.of("t=11 EntryAppended[index=3, term=2, command=noop]",
                "t=14 EntryAppended[index=4, term=2, command=config, membership=n1,n4,n5]"),
                observed(cluster, EntryAppended.class));
        run(cluster, 30);
        assertEquals(4L, cluster.subject().commitIndex());
        assertEquals(List.of(), observed(cluster, MembershipChangeStarted.class));
        assertEquals(List.of(), observed(cluster, MembershipChangeCommitted.class));
        assertEquals(List.of(), observed(cluster, TransferStarted.class));
        assertEquals(NEW, cluster.subject().membership());
    }

    private void aJointCandidateWithOnlyTheNewMajorityLoses() {
        // J2's start, but only n4 votes (t=10): with its own vote n1 holds a majority of C_new and not of C_old, so it
        // is still a candidate of term 2 when its timer fires again at t=14.
        var cluster = cluster(5, new RaftNode(PROMPT, FIVE, OLD, List.of()), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                        List.of(NOOP_1, LogEntry.configuration(1, JOINT)), 0))),
                N4, List.of(new Planned(9, N1, new RaftMessage.VoteReply(2, true)))));
        run(cluster, 13);
        assertEquals(new RaftState(2, Role.CANDIDATE, N1, null), cluster.subject().state());
        assertEquals(List.of(8L), fired(cluster, RaftNode.ELECTION_TIMER));
    }

    private void aLeaderOutsideTheNewMembershipStepsDownOnceItCommits() {
        // A joint change to n2, n4, n5 without n1. Learners hold index 1 at t=12; C_old,new at index 2 commits at
        // t=14 (n2 and n4); C_new (index 3) then needs two of n2, n4, n5, n1 not counting: n4's acknowledgement
        // (t=16) is not enough, n5's (t=17) is, and n1 steps down for good.
        var without = Membership.of(List.of(N2, N4, N5));
        var cluster = leading(plans(N2, List.of(ack(13, 2)), N4, List.of(ack(11, 1), ack(13, 2), ack(15, 3)),
                N5, List.of(ack(11, 1), ack(16, 3))));
        cluster.network().scheduleInput(new SimTime(10), N1, new JointChange(without));
        run(cluster, 16);
        assertEquals(List.of("t=12 MembershipAdopted[index=2, membership=n1,n2,n3->n2,n4,n5]",
                "t=14 MembershipAdopted[index=3, membership=n2,n4,n5]"), observed(cluster, MembershipAdopted.class));
        assertEquals(Role.LEADER, cluster.subject().state().role());
        assertEquals(2L, cluster.subject().commitIndex());
        run(cluster, 17);
        assertEquals(3L, cluster.subject().commitIndex());
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, null), cluster.subject().state());
        run(cluster, 60);
        assertEquals(List.of(6L), fired(cluster, RaftNode.ELECTION_TIMER));
    }

    private void nothingElseStartsDuringTheJointPhase() {
        // C_old,new is appended at t=12 and never commits (n2 and n3 stay silent): every change, a transfer, and a
        // second joint change are refused BUSY meanwhile.
        var cluster = leading(plans(N4, List.of(ack(11, 1), ack(13, 2)), N5, List.of(ack(11, 1))));
        cluster.network().scheduleInput(new SimTime(9), N1, new JointChange(OLD));
        cluster.network().scheduleInput(new SimTime(10), N1, new JointChange(NEW));
        cluster.network().scheduleInput(new SimTime(20), N1, new AddServer(N4));
        cluster.network().scheduleInput(new SimTime(20), N1, new JointChange(OLD));
        cluster.network().scheduleInput(new SimTime(20), N1, new TransferLeadership(N2));
        run(cluster, 25);
        assertEquals(List.of("t=9 MembershipChangeRejected[change=JointChange[target=n1,n2,n3], reason=NO_CHANGE]",
                "t=20 MembershipChangeRejected[change=AddServer[server=n4], reason=BUSY]",
                "t=20 MembershipChangeRejected[change=JointChange[target=n1,n2,n3], reason=BUSY]"),
                observed(cluster, MembershipChangeRejected.class));
        assertEquals(List.of("t=20 TransferRejected[target=n2, reason=BUSY]"), observed(cluster, TransferRejected.class));
        // An inherited joint configuration keeps a leader just as busy, with no change of its own in progress: n1
        // starts from a log holding C_old,new and leads term 1 from t=7 with n2's and n4's votes.
        var log = List.of(NOOP_1, LogEntry.configuration(1, JOINT));
        var heir = cluster(5, new RaftNode(PROMPT, FIVE, OLD, log), plans(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true))),
                N4, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)))));
        heir.network().scheduleInput(new SimTime(9), N1, new RemoveServer(N3));
        heir.network().scheduleInput(new SimTime(9), N1, new TransferLeadership(N4));
        run(heir, 10);
        assertEquals(Role.LEADER, heir.subject().state().role());
        assertEquals(List.of("t=9 MembershipChangeRejected[change=RemoveServer[server=n3], reason=BUSY]"),
                observed(heir, MembershipChangeRejected.class));
        assertEquals(List.of("t=9 TransferRejected[target=n4, reason=BUSY]"), observed(heir, TransferRejected.class));
    }

    private void anHeirRefusesChangesUntilItsOwnCNewCommits() {
        // J2's cluster: n1 inherits C_old,new and appends C_new (index 4, term 2) at t=14, committed at t=16. A
        // removal at t=15 is refused: n1's own configuration entry is not committed (§4.3, p. 45). At t=17 it starts
        // and, ready at once with an entry of term 2 committed, appends its entry.
        var cluster = heirOfALaterTerm();
        cluster.network().scheduleInput(new SimTime(15), N1, new RemoveServer(N5));
        cluster.network().scheduleInput(new SimTime(17), N1, new RemoveServer(N5));
        run(cluster, 20);
        assertEquals(List.of("t=15 MembershipChangeRejected[change=RemoveServer[server=n5], reason=BUSY]"),
                observed(cluster, MembershipChangeRejected.class));
        assertEquals(List.of("t=17 MembershipChangeStarted[term=2, change=RemoveServer[server=n5]]"),
                observed(cluster, MembershipChangeStarted.class));
        assertEquals("t=17 EntryAppended[index=5, term=2, command=config, membership=n1,n4]",
                observed(cluster, EntryAppended.class).getLast());
        // A transfer waits for the same commit: refused at t=15, it starts at t=17, to n4, which holds C_new.
        var transferring = heirOfALaterTerm();
        transferring.network().scheduleInput(new SimTime(15), N1, new TransferLeadership(N4));
        transferring.network().scheduleInput(new SimTime(17), N1, new TransferLeadership(N4));
        run(transferring, 18);
        assertEquals(List.of("t=15 TransferRejected[target=n4, reason=BUSY]"), observed(transferring, TransferRejected.class));
        assertEquals(List.of("t=17 TransferStarted[term=2, target=n4]"), observed(transferring, TransferStarted.class));
        // So does an automatic transfer (ADR-0033), refused before any choice: at t=12 for the joint configuration, at
        // t=15 for the uncommitted C_new. At t=17 C_new = n1, n4, n5: n4 acknowledged C_new at t=16; n5, never heard
        // from, counts from the election at t=11 and is 6 ticks old, so n4 is chosen.
        var choosing = heirOfALaterTerm();
        for (long at : List.of(12L, 15L, 17L)) {
            choosing.network().scheduleInput(new SimTime(at), N1, new AutoTransfer());
        }
        run(choosing, 18);
        assertEquals(List.of("t=12 AutoTransferRejected[reason=BUSY]", "t=15 AutoTransferRejected[reason=BUSY]"),
                observed(choosing, AutoTransferRejected.class));
        assertEquals(List.of(), observed(choosing, TransferRejected.class));
        assertEquals(List.of("t=17 TransferStarted[term=2, target=n4]"), observed(choosing, TransferStarted.class));
    }

    private void anInheritedUncommittedEntryStillMakesAChangeWait() {
        // n2, leading term 1, hands n1 an uncommitted entry adding n4 (index 2) at t=2. n1 leads term 2 from t=9 with
        // n2's and n3's votes (three of four). A removal at t=10 is not refused: the entry is not n1's own, so the
        // change waits, as in ADR-0021, until n1's no-op commits at t=12, and then appends its entry (index 4).
        var four = Membership.of(List.of(N1, N2, N3, N4));
        var cluster = cluster(5, new RaftNode(PROMPT, FIVE, OLD, List.of()), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                                List.of(NOOP_1, LogEntry.configuration(1, four)), 1)),
                        new Planned(8, N1, new RaftMessage.VoteReply(2, true)), ack(10, 2, 3)),
                N3, List.of(new Planned(8, N1, new RaftMessage.VoteReply(2, true)), ack(11, 2, 3))));
        cluster.network().scheduleInput(new SimTime(10), N1, new RemoveServer(N4));
        run(cluster, 13);
        assertEquals(List.of(), observed(cluster, MembershipChangeRejected.class));
        assertEquals(List.of("t=10 MembershipChangeStarted[term=2, change=RemoveServer[server=n4]]"),
                observed(cluster, MembershipChangeStarted.class));
        assertEquals("t=12 EntryAppended[index=4, term=2, command=config, membership=n1,n2,n3]",
                observed(cluster, EntryAppended.class).getLast());
    }

    private void aServerCaughtUpAheadIsReadyAtOnce() {
        // n4 is caught up ahead from t=10: it holds index 1 at t=12, with no catch-up timer. Asked to add it at t=20,
        // n1 finds round 1's target held already and appends the configuration entry at once.
        var cluster = leading(plans(N2, List.of(ack(20, 2), ack(24, 3)), N4, List.of(ack(11, 1), ack(21, 2))));
        cluster.network().scheduleInput(new SimTime(10), N1, new CatchUp(N4));
        cluster.network().scheduleInput(new SimTime(20), N1, new AddServer(N4));
        run(cluster, 22);
        assertEquals(List.of("t=10 CatchUpStarted[term=1, server=n4]"), observed(cluster, CatchUpStarted.class));
        // The first entries go on the request's tick (received at t=11), not with the next heartbeat.
        assertEquals("t=11 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[" + NOOP_1 + "], leaderCommit=1]",
                receivedOfKind(cluster, N4, "AppendEntries").getFirst());
        assertTrue(observed(cluster, EntryAppended.class).contains(
                "t=20 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3,n4]"));
        assertEquals(List.of("t=22 MembershipChangeCommitted[term=1, change=AddServer[server=n4], index=2]"),
                observed(cluster, MembershipChangeCommitted.class));
        assertEquals(List.of(), fired(cluster, RaftNode.CATCHUP_TIMER));
        // Removed again (t=23, committed with n2 at t=25), n4 is no longer caught up ahead: added at t=27, it starts
        // from index 1 (received at t=28).
        cluster.network().scheduleInput(new SimTime(23), N1, new RemoveServer(N4));
        cluster.network().scheduleInput(new SimTime(27), N1, new AddServer(N4));
        run(cluster, 29);
        assertTrue(observed(cluster, MembershipChangeCommitted.class).contains(
                "t=25 MembershipChangeCommitted[term=1, change=RemoveServer[server=n4], index=3]"));
        assertTrue(receivedOfKind(cluster, N4, "AppendEntries").stream().anyMatch(line -> line.startsWith("t=28 ")
                && line.contains("prevLogIndex=0")));
    }

    private void aRecoveredLeaderForgetsItsLearners() {
        // n1 catches n4 up from t=10, crashes at t=12 and recovers at t=13; its timer fires at t=19 and n2's term-2 vote
        // makes it leader at t=20. Asked at t=22 to add n4, it starts from index 1 (received at t=23) and, n4 silent,
        // aborts at t=28.
        var cluster = leading(plans(N2, List.of(new Planned(19, N1, new RaftMessage.VoteReply(2, true)))));
        cluster.network().scheduleInput(new SimTime(10), N1, new CatchUp(N4));
        cluster.network().scheduleCrash(new SimTime(12), N1);
        cluster.network().scheduleRecover(new SimTime(13), N1);
        cluster.network().scheduleInput(new SimTime(22), N1, new AddServer(N4));
        run(cluster, 30);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), cluster.subject().state());
        assertTrue(receivedOfKind(cluster, N4, "AppendEntries").stream().anyMatch(line -> line.startsWith("t=23 ")
                && line.contains("prevLogIndex=0")));
        assertEquals(List.of("t=28 MembershipChangeAborted[term=2, change=AddServer[server=n4], reason=TIMEOUT]"),
                observed(cluster, MembershipChangeAborted.class));
    }

    private void aCatchUpAheadHasNoDeadlineAndEndsWithTheLeadership() {
        // A silent n4 caught up ahead keeps getting heartbeats; an addition of it times out (t=26) but leaves it a
        // learner. Refusals: a member, n1 itself, a server already caught up, and a non-leader.
        var cluster = leading(plans(N2, List.of(new Planned(47, N1, new RaftMessage.VoteReply(3, true))),
                N3, List.of(new Planned(40, N1, new RaftMessage.AppendEntries(2, 0, 0, List.of(), 0)))));
        cluster.network().scheduleInput(new SimTime(10), N1, new CatchUp(N4));
        cluster.network().scheduleInput(new SimTime(11), N1, new CatchUp(N4));
        cluster.network().scheduleInput(new SimTime(11), N1, new CatchUp(N2));
        cluster.network().scheduleInput(new SimTime(11), N1, new CatchUp(N1));
        cluster.network().scheduleInput(new SimTime(20), N1, new AddServer(N4));
        run(cluster, 40);
        assertEquals(List.of("t=11 CatchUpRejected[server=n4, reason=NO_CHANGE]",
                "t=11 CatchUpRejected[server=n2, reason=NO_CHANGE]", "t=11 CatchUpRejected[server=n1, reason=NO_CHANGE]"),
                observed(cluster, CatchUpRejected.class));
        assertEquals(List.of("t=26 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=TIMEOUT]"),
                observed(cluster, MembershipChangeAborted.class));
        var toN4 = receivedOfKind(cluster, N4, "AppendEntries").stream()
                .map(line -> Long.parseLong(line.substring(2, line.indexOf(' ')))).toList();
        assertTrue(toN4.contains(32L) && toN4.contains(36L) && toN4.contains(40L));
        // n3 leads term 2 from t=41: n1 follows and sends n4 nothing more; it refuses to catch anyone up.
        cluster.network().scheduleInput(new SimTime(45), N1, new CatchUp(N5));
        run(cluster, 47);
        assertTrue(receivedOfKind(cluster, N4, "AppendEntries").stream()
                .allMatch(line -> Long.parseLong(line.substring(2, line.indexOf(' '))) <= 41));
        assertEquals("t=45 CatchUpRejected[server=n5, reason=NOT_LEADER]", observed(cluster, CatchUpRejected.class).getLast());
        // Leading again from t=48 (term 3), n1 has forgotten n4: asked to add it, it starts from index 1 and gives up
        // at t=56.
        cluster.network().scheduleInput(new SimTime(50), N1, new AddServer(N4));
        run(cluster, 60);
        assertEquals(new RaftState(3, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals("t=56 MembershipChangeAborted[term=3, change=AddServer[server=n4], reason=TIMEOUT]",
                observed(cluster, MembershipChangeAborted.class).getLast());
        assertEquals("t=51 AppendEntries[term=3, prevLogIndex=0, prevLogTerm=0, entries=[" + NOOP_1 + ", "
                + new LogEntry(3, RaftNode.NOOP) + "], leaderCommit=1]",
                receivedOfKind(cluster, N4, "AppendEntries").stream().filter(line -> line.startsWith("t=51")).findFirst()
                        .orElseThrow());
    }

    private void aServerOfTheOldHalfStandsDuringTheJointPhase() {
        // n1 is only in C_old of a committed C_old,new to n2, n4, n5 (t=2): it is still a member, so it stands at t=8
        // and asks all four others.
        var joint = OLD.jointWith(Membership.of(List.of(N2, N4, N5)));
        var cluster = cluster(5, new RaftNode(PROMPT, FIVE, OLD, List.of()), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                        List.of(NOOP_1, LogEntry.configuration(1, joint)), 2)))));
        run(cluster, 9);
        assertEquals(2L, cluster.subject().commitIndex());
        assertEquals(List.of(8L), fired(cluster, RaftNode.ELECTION_TIMER));
        for (NodeId peer : List.of(N2, N3, N4, N5)) {
            assertEquals(List.of("t=9 RequestVote[term=2, lastLogIndex=2, lastLogTerm=1]"),
                    receivedOfKind(cluster, peer, "RequestVote"));
        }
    }

    private void snapshotsAndTruncationsKeepTheJointConfiguration() {
        // With a threshold of 2, n1 compacts C_old,new into its snapshot at t=2 and restores it after a crash.
        var compacting = cluster(5, new RaftNode(PROMPT.withSnapshotThreshold(2), FIVE, OLD, List.of()), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                        List.of(NOOP_1, LogEntry.configuration(1, JOINT)), 2)))));
        run(compacting, 3);
        assertEquals(JOINT, compacting.subject().snapshot().orElseThrow().membership());
        compacting.network().scheduleCrash(new SimTime(3), N1);
        compacting.network().scheduleRecover(new SimTime(4), N1);
        run(compacting, 5);
        assertEquals(JOINT, compacting.subject().membership());
        // n1 holds C_new uncommitted from t=2; term 2's leader n3 replaces it at t=4, so n1 falls back to C_old,new;
        // term 3's leader n4 replaces that at t=6, so n1 falls back to its bootstrap membership.
        var truncating = cluster(5, new RaftNode(PROMPT, FIVE, OLD, List.of()), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                        List.of(NOOP_1, LogEntry.configuration(1, JOINT), LogEntry.configuration(1, NEW)), 1))),
                N3, List.of(new Planned(3, N1, new RaftMessage.AppendEntries(2, 2, 1,
                        List.of(new LogEntry(2, RaftNode.NOOP)), 1))),
                N4, List.of(new Planned(5, N1, new RaftMessage.AppendEntries(3, 1, 1,
                        List.of(new LogEntry(3, RaftNode.NOOP)), 1)))));
        run(truncating, 7);
        assertEquals(List.of("t=2 MembershipAdopted[index=3, membership=n1,n4,n5]",
                "t=4 MembershipAdopted[index=2, membership=n1,n2,n3->n1,n4,n5]", "t=6 MembershipAdopted[index=0, membership=n1,n2,n3]"),
                observed(truncating, MembershipAdopted.class));
        // n2, leading term 1, sends n1 a snapshot to index 2 that carries C_old,new: n1 adopts it from the snapshot.
        var jointSnapshot = Snapshot.of(2, 1, Map.of(), Map.of(), 0, JOINT);
        var installing = cluster(5, new RaftNode(PROMPT, FIVE, OLD, List.of()), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.InstallSnapshot(1, jointSnapshot)))));
        run(installing, 3);
        assertEquals(List.of("t=2 SnapshotInstalled[index=2, term=1]"), observed(installing, SnapshotInstalled.class));
        assertEquals(List.of("t=2 MembershipAdopted[index=2, membership=n1,n2,n3->n1,n4,n5]"),
                observed(installing, MembershipAdopted.class));
        assertEquals(JOINT, installing.subject().membership());
        // A follower that already holds C_new (index 3) above the snapshot's index keeps it: the kept log comes first.
        var keeping = cluster(5, new RaftNode(PROMPT, FIVE, OLD, List.of()), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                                List.of(NOOP_1, LogEntry.configuration(1, JOINT), LogEntry.configuration(1, NEW)), 1)),
                        new Planned(3, N1, new RaftMessage.InstallSnapshot(1, jointSnapshot)))));
        run(keeping, 5);
        assertEquals(List.of("t=4 SnapshotInstalled[index=2, term=1]"), observed(keeping, SnapshotInstalled.class));
        assertEquals(List.of("t=2 MembershipAdopted[index=3, membership=n1,n4,n5]"), observed(keeping, MembershipAdopted.class));
        assertEquals(NEW, keeping.subject().membership());
        assertEquals(JOINT, keeping.subject().snapshot().orElseThrow().membership());
    }

    private void jointChangesStaySafeUnderFaultsInEveryConfiguration() {
        // Six servers (n1 to n3 members, n4 to n6 spares), a writer n7 and a lease or ReadIndex reader n8, latency 2.
        // At the first tick from 60 with a leader L, L is handed a joint change to one of four targets, and one of six
        // faults strikes k = seed mod 13 ticks later; whoever leads is handed the change again every 50 ticks until
        // it commits. Every run is checked by both monitors and must reach its target.
        var configs = new ArrayList<RaftConfig>();
        var base = new RaftConfig(20, 40, 8);
        for (boolean preVote : new boolean[] {false, true}) {
            for (boolean checkQuorum : new boolean[] {false, true}) {
                for (boolean voteLease : new boolean[] {false, true}) {
                    RaftConfig config = base.withPreVote(preVote).withCheckQuorum(checkQuorum).withVoteLease(voteLease);
                    configs.add(config);
                    configs.add(config.withSnapshotThreshold(4));
                    if (preVote || voteLease) {
                        configs.add(config.withLeaseBound(1100).withBatchReads(true).withSnapshotThreshold(3));
                    }
                }
            }
        }
        for (long seed = 1; seed <= 2; seed++) {
            for (RaftConfig config : configs) {
                for (int target = 0; target < 4; target++) {
                    for (int fault = 0; fault < 6; fault++) {
                        var cluster = faulted(config, seed, target, fault);
                        assertEquals(List.of(), cluster.violations());
                    }
                }
            }
        }
    }

    private void decisionsNeedBothHalvesAcrossACut() {
        // C_old,new to three spares is appended (t=64) on the side of a cut that holds the leader n3 and all of C_new
        // but no majority of C_old, so it never commits; n2 leads the other side and commits the writer's entries.
        // Every decision n3 takes from then on needs both halves: with the vote lease and lease reads it answers
        // two reads (at t=64 and t=68) under the lease it held before the cut, and then none, since no echo of n1 or
        // n2 extends it; with ReadIndex it answers none; with CheckQuorum it steps down at t=95.
        var lease = halves(new RaftConfig(20, 40, 8).withVoteLease(true).withLeaseBound(1100), ReadMode.LEASE);
        assertEquals(List.of(), lease.cluster().violations());
        assertEquals(2, lease.answered());
        var readIndex = halves(new RaftConfig(20, 40, 8), ReadMode.READ_INDEX);
        assertEquals(List.of(), readIndex.cluster().violations());
        assertEquals(0, readIndex.answered());
        var checkQuorum = halves(new RaftConfig(20, 40, 8).withCheckQuorum(true), ReadMode.READ_INDEX);
        assertEquals(List.of(), checkQuorum.cluster().violations());
        assertTrue(checkQuorum.leaderStates().contains("t=95 RaftState[term=1, role=FOLLOWER, votedFor=n3, leader=null]"));
        for (var run : List.of(lease, readIndex, checkQuorum)) {
            assertEquals(2L, run.cluster().node(N3).commitIndex()); // C_old,new (index 3) never commits
        }
    }

    /** What one run of {@link #decisionsNeedBothHalvesAcrossACut} shows. */
    private record Halves(RaftCluster cluster, int answered, List<String> leaderStates) { }

    /**
     * Six servers (n1 to n3 members, n4 to n6 spares), a writer n7 and a reader n8, latency 2, seed 1, no jitter. n7
     * writes at t=41 and n8 reads at t=45 and 52. At t=60 the leader, n3, is handed a joint change to n4, n5, n6, and
     * the network is cut: n3, the spares, and the reader on one side; n1, n2, and the writer on the other. n7 writes
     * every 3 ticks and n8 reads every 2 until t=130; the run ends at t=170.
     */
    private static Halves halves(RaftConfig config, ReadMode reads) {
        var servers = List.of(N1, N2, N3, N4, N5, new NodeId(6));
        var spares = List.of(N4, N5, new NodeId(6));
        NodeId writer = new NodeId(7);
        NodeId reader = new NodeId(8);
        var clients = new TreeMap<NodeId, RaftClient>();
        clients.put(writer, new RaftClient(servers, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 20)));
        clients.put(reader, new RaftClient(servers, List.of(),
                ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 20).withReads(reads)));
        var cluster = RaftCluster.withSpares(Topology.fullMesh(8, 2), config, new NetworkConditions(1, 0, 0), clients,
                spares);
        var network = cluster.network();
        network.scheduleInput(new SimTime(41), writer, new ClientCommand("x=1"));
        network.scheduleInput(new SimTime(45), reader, new ClientCommand("?x"));
        network.scheduleInput(new SimTime(52), reader, new ClientCommand("?x"));
        network.runUntil(new SimTime(60), 1_000_000);
        assertEquals(Optional.of(N3), cluster.currentLeader());
        network.scheduleInput(new SimTime(60), N3, new JointChange(Membership.of(spares)));
        network.schedulePartition(new SimTime(60), new TreeSet<>(List.of(N3, N4, N5, new NodeId(6), reader)));
        int value = 2;
        for (long write = 61; write < 130; write += 3) {
            network.scheduleInput(new SimTime(write), writer, new ClientCommand("x=" + value++));
        }
        for (long read = 62; read < 130; read += 2) {
            network.scheduleInput(new SimTime(read), reader, new ClientCommand("?x"));
        }
        network.runUntil(new SimTime(170), 4_000_000);
        assertTrue(observedOn(cluster, N3).contains("t=64 MembershipAdopted[index=3, membership=n1,n2,n3->n4,n5,n6]"));
        int answered = 0;
        var states = new ArrayList<String>();
        for (TraceEvent event : network.trace()) {
            if (event.time().ticks() >= 60 && event instanceof TraceEvent.Sent(SimTime at, Message message)
                    && message.source().equals(N3) && message.body() instanceof QueryReply reply && reply.answered()) {
                answered++;
            }
        }
        for (String line : observedOn(cluster, N3)) {
            if (line.contains("RaftState[")) {
                states.add(line);
            }
        }
        return new Halves(cluster, answered, states);
    }

    /** What {@code node} observed, as "t=T Observation" lines. */
    private static List<String> observedOn(RaftCluster cluster, NodeId node) {
        var lines = new ArrayList<String>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(SimTime time, NodeId at, Observation observation) && at.equals(node)) {
                lines.add("t=" + time.ticks() + " " + observation);
            }
        }
        return lines;
    }

    /** One run of {@link #jointChangesStaySafeUnderFaultsInEveryConfiguration}, which must reach its target. */
    private static RaftCluster faulted(RaftConfig config, long seed, int targetKind, int fault) {
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= 6; number++) {
            servers.add(new NodeId(number));
        }
        var spares = List.of(new NodeId(4), new NodeId(5), new NodeId(6));
        NodeId writer = new NodeId(7);
        NodeId reader = new NodeId(8);
        var reads = new ArrayList<String>();
        for (int i = 0; i < 40; i++) {
            reads.add("?x");
        }
        ReadMode mode = config.leaseBound() > 0 ? ReadMode.LEASE : ReadMode.READ_INDEX;
        var clients = new TreeMap<NodeId, RaftClient>();
        clients.put(writer, new RaftClient(servers, List.of(), RaftClient.Mode.EXACTLY_ONCE, 40, 20));
        clients.put(reader, new RaftClient(servers, reads, ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 50, 20)
                .withReads(mode)));
        var cluster = RaftCluster.withSpares(Topology.fullMesh(8, 2), config,
                new NetworkConditions(seed, 1 + seed % 2, (int) (seed % 3) * 50), clients, spares);
        var network = cluster.network();
        for (int write = 0; write < 40; write++) {
            network.scheduleInput(new SimTime(40 + 10L * write), writer, new ClientCommand("x=" + (write + 1)));
        }
        var at = new SimTime(60);
        network.runUntil(at, 1_000_000);
        while (cluster.currentLeader().isEmpty()) {
            at = at.plus(1);
            network.runUntil(at, 1_000_000);
        }
        NodeId leader = cluster.currentLeader().orElseThrow();
        var others = new ArrayList<NodeId>(List.of(N1, N2, N3));
        others.remove(leader);
        var target = new TreeSet<NodeId>();
        switch (targetKind) {
            case 0 -> { // L stays, the two others are replaced
                target.add(leader);
                target.addAll(spares.subList(0, 2));
            }
            case 1 -> { // L is replaced too
                target.add(others.getFirst());
                target.addAll(spares.subList(0, 2));
            }
            case 2 -> target.addAll(spares); // no server in common
            default -> target.addAll(servers); // three added at once
        }
        var change = new JointChange(Membership.of(target));
        network.scheduleInput(at, leader, change);
        SimTime struck = at.plus(seed % 13);
        switch (fault) {
            case 1 -> {
                network.scheduleCrash(struck, leader);
                network.scheduleRecover(struck.plus(60), leader);
            }
            case 2 -> {
                network.schedulePartition(struck, List.of(leader));
                network.scheduleHeal(struck.plus(60));
            }
            case 3 -> {
                network.scheduleCrash(struck, N4);
                network.scheduleRecover(struck.plus(40), N4);
            }
            case 4 -> {
                network.scheduleCrash(struck, others.getFirst());
                network.scheduleRecover(struck.plus(40), others.getFirst());
            }
            case 5 -> {
                network.schedulePartition(struck, List.of(leader, N4));
                network.scheduleHeal(struck.plus(50));
            }
            default -> { }
        }
        for (long tick = at.ticks() + 50; tick < at.ticks() + 400; tick += 50) {
            network.runUntil(new SimTime(tick), 1_000_000);
            var now = cluster.currentLeader();
            if (!cluster.committedMembership().equals(change.target()) && now.isPresent()) {
                network.scheduleInput(new SimTime(tick), now.get(), change);
            }
        }
        network.runUntil(at.plus(500), 1_000_000);
        assertEquals(change.target(), cluster.committedMembership());
        return cluster;
    }

    /**
     * The build audit's gaps (v1.21). A joint configuration leaves exactly the leader's membership and is left for
     * exactly its incoming half (ADR-0032 item 12): neither a superset nor a subset will do. A joint membership
     * refuses the single-server and joint operations. A joint change or a catch-up naming a node that is on the
     * network but is not a server is an input error, not a learner.
     */
    private void transitionsAndInputErrorsAreExact() {
        assertFalse(OLD.mayChangeTo(Membership.of(List.of(N1, N2, N3, N4)).jointWith(NEW)));
        assertFalse(JOINT.mayChangeTo(Membership.of(List.of(N1, N4))));
        assertThrows(IllegalStateException.class, () -> JOINT.without(N2));
        assertThrows(IllegalStateException.class, () -> JOINT.jointWith(NEW));
        var six = new NodeId(6);
        var joint = leadingOn(6, plans());
        joint.network().scheduleInput(new SimTime(10), N1, new JointChange(Membership.of(List.of(N1, N2, six))));
        assertEquals("Membership change for n6, which is not a server",
                assertThrows(IllegalArgumentException.class, () -> run(joint, 11)).getMessage());
        var ahead = leadingOn(6, plans());
        ahead.network().scheduleInput(new SimTime(10), N1, new CatchUp(six));
        assertEquals("Catch-up of n6, which is not a server",
                assertThrows(IllegalArgumentException.class, () -> run(ahead, 11)).getMessage());
    }

    /**
     * J3's cluster: from t=14 n1 leads with C_new = n2, n4, n5, outside it, until C_new commits at t=17. Asked at t=15
     * to catch itself up, it refuses (NO_CHANGE): it is not a member of its own membership, and not in its own
     * replication either, so only the self test refuses it.
     */
    private void aLeaderOutsideItsMembershipDoesNotCatchItselfUp() {
        var cluster = leading(plans(N2, List.of(ack(13, 2)), N4, List.of(ack(11, 1), ack(13, 2), ack(15, 3)),
                N5, List.of(ack(11, 1), ack(16, 3))));
        cluster.network().scheduleInput(new SimTime(10), N1, new JointChange(Membership.of(List.of(N2, N4, N5))));
        cluster.network().scheduleInput(new SimTime(15), N1, new CatchUp(N1));
        run(cluster, 18);
        assertEquals(List.of("t=15 CatchUpRejected[server=n1, reason=NO_CHANGE]"), observed(cluster, CatchUpRejected.class));
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, null), cluster.subject().state());
    }

    /**
     * ADR-0032 item 3 for a joint change: n4, caught up ahead from t=10 but silent, is still one of the change's
     * learners at t=20, and the slowest. n5 holds the round's target at t=22, n4 never does, so the change is given
     * up at t=26 with no C_old,new appended; n4 stays a learner and keeps getting entries.
     */
    private void aJointChangeWaitsForAServerCaughtUpAhead() {
        var cluster = leading(plans(N5, List.of(ack(21, 1))));
        cluster.network().scheduleInput(new SimTime(10), N1, new CatchUp(N4));
        cluster.network().scheduleInput(new SimTime(20), N1, new JointChange(NEW));
        run(cluster, 32);
        assertEquals(List.of("t=26 MembershipChangeAborted[term=1, change=JointChange[target=n1,n4,n5], reason=TIMEOUT]"),
                observed(cluster, MembershipChangeAborted.class));
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]"), observed(cluster, EntryAppended.class));
        assertTrue(receivedOfKind(cluster, N4, "AppendEntries").stream()
                .anyMatch(line -> Long.parseLong(line.substring(2, line.indexOf(' '))) > 27));
    }

    /**
     * Two servers caught up ahead from t=10; adding n4 (entry 2 at t=20, committed at t=22) keeps n5 caught up ahead,
     * so n5, holding index 2 since t=22, is added at once at t=24.
     */
    private void anAdditionKeepsAnotherServerCaughtUpAhead() {
        var cluster = leading(plans(N2, List.of(ack(20, 2)), N4, List.of(ack(11, 1), ack(21, 2)),
                N5, List.of(ack(11, 1), ack(21, 2))));
        cluster.network().scheduleInput(new SimTime(10), N1, new CatchUp(N4));
        cluster.network().scheduleInput(new SimTime(10), N1, new CatchUp(N5));
        cluster.network().scheduleInput(new SimTime(20), N1, new AddServer(N4));
        cluster.network().scheduleInput(new SimTime(24), N1, new AddServer(N5));
        run(cluster, 25);
        assertEquals(List.of("t=7 EntryAppended[index=1, term=1, command=noop]",
                "t=20 EntryAppended[index=2, term=1, command=config, membership=n1,n2,n3,n4]",
                "t=24 EntryAppended[index=3, term=1, command=config, membership=n1,n2,n3,n4,n5]"),
                observed(cluster, EntryAppended.class));
        assertEquals(List.of("t=22 MembershipChangeCommitted[term=1, change=AddServer[server=n4], index=2]"),
                observed(cluster, MembershipChangeCommitted.class));
        assertEquals(List.of(), fired(cluster, RaftNode.CATCHUP_TIMER));
    }

    /** J2's start with PreVote: n1, holding C_old,new, asks all four others for pre-votes, both halves. */
    private void aPreCandidateInAJointConfigurationAsksBothHalves() {
        var cluster = cluster(5, new RaftNode(PROMPT.withPreVote(true), FIVE, OLD, List.of()), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                        List.of(NOOP_1, LogEntry.configuration(1, JOINT)), 0)))));
        run(cluster, 9);
        for (NodeId peer : List.of(N2, N3, N4, N5)) {
            assertEquals(List.of("t=9 PreVote[term=2, lastLogIndex=2, lastLogTerm=1]"), receivedOfKind(cluster, peer, "PreVote"));
        }
    }
}
