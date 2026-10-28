package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.NodeBehavior;
import chronos.network.NodeContext;
import chronos.network.Observation;
import chronos.network.SimulatedNetwork;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** One real RaftNode (n1) against scripted peers that send hand-made Raft messages. */
public final class RaftNodeTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final RaftConfig PATIENT = new RaftConfig(50, 60, 10);
    /** n1 times out at exactly t=6 after any reset and heartbeats every 4 ticks as leader. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);
    private static final RaftConfig PRE_PROMPT = PROMPT.withPreVote(true);
    private static final RaftConfig PRE_PATIENT = PATIENT.withPreVote(true);
    private static final NodeId N4 = new NodeId(4);
    /** n1 times out at exactly t=5, heartbeats every tick as leader, and checks its quorum every 5 ticks. */
    private static final RaftConfig CHECKING = new RaftConfig(5, 5, 1).withCheckQuorum(true);
    private static final String NOOP_1 = new LogEntry(1, RaftNode.NOOP).toString();

    private record Note(String text) implements MessageBody {}

    /** A message a scripted peer sends at tick {@code at} (at >= 1). */
    record Planned(long at, NodeId to, MessageBody body) {}

    /** Sends its plan via timers and records what it receives. */
    static final class Peer implements NodeBehavior {
        private final List<Planned> plan;
        private final List<String> received = new ArrayList<>();

        private Peer(List<Planned> plan) {
            this.plan = plan;
        }

        @Override
        public void onStart(NodeContext context) {
            for (int i = 0; i < plan.size(); i++) {
                context.startTimer("send-" + i, plan.get(i).at());
            }
        }

        @Override
        public void onTimer(NodeContext context, String timer) {
            Planned planned = plan.get(Integer.parseInt(timer.substring("send-".length())));
            context.send(planned.to(), planned.body());
        }

        @Override
        public void onMessage(NodeContext context, Message message) {
            received.add("t=" + context.now().ticks() + " " + message.body());
        }
    }

    record Cluster(SimulatedNetwork network, RaftNode subject, Map<NodeId, Peer> peers) {}

    /** n1 is the RaftNode under test; n2..nN are scripted peers. All links have latency 1. */
    private static Cluster cluster(int size, List<NodeId> members, RaftConfig config, List<LogEntry> log,
            Map<NodeId, List<Planned>> plans) {
        return cluster(size, new RaftNode(config, members, log), plans);
    }

    /** {@code subject} on n1 of a full mesh of {@code size} with latency 1; n2..nN are scripted peers. */
    static Cluster cluster(int size, RaftNode subject, Map<NodeId, List<Planned>> plans) {
        var peers = new TreeMap<NodeId, Peer>();
        var network = new SimulatedNetwork(Topology.fullMesh(size, 1), id -> {
            if (id.equals(N1)) {
                return subject;
            }
            var peer = new Peer(plans.getOrDefault(id, List.of()));
            peers.put(id, peer);
            return peer;
        });
        network.start();
        return new Cluster(network, subject, peers);
    }

    private static Cluster cluster(int size, RaftConfig config, List<LogEntry> log, Map<NodeId, List<Planned>> plans) {
        return cluster(size, Topology.fullMesh(size, 1).nodes(), config, log, plans);
    }

    public static List<TestCase> cases() {
        var suite = new RaftNodeTest();
        return List.of(
                new TestCase("RaftNodeTest.grantsAtMostOneVotePerTerm", suite::grantsAtMostOneVotePerTerm),
                new TestCase("RaftNodeTest.refusesStaleTermsAndReportsItsOwnTerm", suite::refusesStaleTermsAndReportsItsOwnTerm),
                new TestCase("RaftNodeTest.refusesCandidatesWithLessUpToDateLogs", suite::refusesCandidatesWithLessUpToDateLogs),
                new TestCase("RaftNodeTest.candidateStepsDownForSameTermLeader", suite::candidateStepsDownForSameTermLeader),
                new TestCase("RaftNodeTest.leaderStepsDownOnHigherTermAndStopsHeartbeats", suite::leaderStepsDownOnHigherTermAndStopsHeartbeats),
                new TestCase("RaftNodeTest.staleAndDuplicateVotesDoNotCount", suite::staleAndDuplicateVotesDoNotCount),
                new TestCase("RaftNodeTest.majorityOfDistinctVotesElectsAndHeartbeatsAtOnce", suite::majorityOfDistinctVotesElectsAndHeartbeatsAtOnce),
                new TestCase("RaftNodeTest.halfOfAnEvenClusterIsNotAMajority", suite::halfOfAnEvenClusterIsNotAMajority),
                new TestCase("RaftNodeTest.rejectsForeignBodiesNonMembersAndOutsiders", suite::rejectsForeignBodiesNonMembersAndOutsiders),
                new TestCase("RaftNodeTest.followerChecksConsistencyBeforeAppending", suite::followerChecksConsistencyBeforeAppending),
                new TestCase("RaftNodeTest.conflictsAreReplacedButReorderedMessagesEraseNothing", suite::conflictsAreReplacedButReorderedMessagesEraseNothing),
                new TestCase("RaftNodeTest.followerCommitIsBoundedByTheLastNewEntry", suite::followerCommitIsBoundedByTheLastNewEntry),
                new TestCase("RaftNodeTest.refusesToTruncateCommittedEntries", suite::refusesToTruncateCommittedEntries),
                new TestCase("RaftNodeTest.leaderCommitsEarlierTermsOnlyThroughItsNoop", suite::leaderCommitsEarlierTermsOnlyThroughItsNoop),
                new TestCase("RaftNodeTest.leaderBacksOffOneEntryButNeverBelowMatch", suite::leaderBacksOffOneEntryButNeverBelowMatch),
                new TestCase("RaftNodeTest.leaderBatchesEntriesAndContinuesAfterReplies", suite::leaderBatchesEntriesAndContinuesAfterReplies),
                new TestCase("RaftNodeTest.nonLeadersRejectCommandsVisibly", suite::nonLeadersRejectCommandsVisibly),
                new TestCase("RaftNodeTest.recoveryKeepsDurableStateAndRebuildsTheStateMachine", suite::recoveryKeepsDurableStateAndRebuildsTheStateMachine),
                new TestCase("RaftNodeTest.recoveredLeaderReturnsAsAFollower", suite::recoveredLeaderReturnsAsAFollower),
                new TestCase("RaftNodeTest.halfOfAnEvenClusterCannotCommit", suite::halfOfAnEvenClusterCannotCommit),
                new TestCase("RaftNodeTest.majorityOfPreVotesStartsTheRealElection", suite::majorityOfPreVotesStartsTheRealElection),
                new TestCase("RaftNodeTest.grantingAPreVoteChangesNothing", suite::grantingAPreVoteChangesNothing),
                new TestCase("RaftNodeTest.voterRefusesEachPreVoteConditionAlone", suite::voterRefusesEachPreVoteConditionAlone),
                new TestCase("RaftNodeTest.onlyALeaseBoundMakesAPreVoteVoterRefuseRealVotes", suite::onlyALeaseBoundMakesAPreVoteVoterRefuseRealVotes),
                new TestCase("RaftNodeTest.refusalWithAHigherTermIsAdoptedButGrantsAreNot", suite::refusalWithAHigherTermIsAdoptedButGrantsAreNot),
                new TestCase("RaftNodeTest.staleAndDuplicatePreVotesDoNotCount", suite::staleAndDuplicatePreVotesDoNotCount),
                new TestCase("RaftNodeTest.preCandidateFollowsItsTermsLeaderAndIgnoresLateGrants", suite::preCandidateFollowsItsTermsLeaderAndIgnoresLateGrants),
                new TestCase("RaftNodeTest.preCandidateThatGrantsARealVoteFollows", suite::preCandidateThatGrantsARealVoteFollows),
                new TestCase("RaftNodeTest.splitElectionRestartsWithAPreVote", suite::splitElectionRestartsWithAPreVote),
                new TestCase("RaftNodeTest.recoveryForgetsLeaderContact", suite::recoveryForgetsLeaderContact),
                new TestCase("RaftNodeTest.preCandidateForgetsItsLeader", suite::preCandidateForgetsItsLeader),
                new TestCase("RaftNodeTest.preVoteRoundsStartFromSelfOnly", suite::preVoteRoundsStartFromSelfOnly),
                new TestCase("RaftNodeTest.singleNodePassesItsOwnPreVote", suite::singleNodePassesItsOwnPreVote),
                new TestCase("RaftNodeTest.leaderWithoutAMajorityOfRepliesStepsDownInItsTerm", suite::leaderWithoutAMajorityOfRepliesStepsDownInItsTerm),
                new TestCase("RaftNodeTest.majorityKeepsTheLeaderAndEachWindowStartsEmpty", suite::majorityKeepsTheLeaderAndEachWindowStartsEmpty),
                new TestCase("RaftNodeTest.refusalsCountButEarlierTermRepliesAndRepeatsDoNot", suite::refusalsCountButEarlierTermRepliesAndRepeatsDoNot),
                new TestCase("RaftNodeTest.halfOfAnEvenClusterIsNoQuorum", suite::halfOfAnEvenClusterIsNoQuorum),
                new TestCase("RaftNodeTest.withoutCheckQuorumALeaderNeedsNoReplies", suite::withoutCheckQuorumALeaderNeedsNoReplies),
                new TestCase("RaftNodeTest.singleNodeNeverStepsDown", suite::singleNodeNeverStepsDown),
                new TestCase("RaftNodeTest.newLeadershipStartsUncheckedAndAHigherTermCancelsTheCheck", suite::newLeadershipStartsUncheckedAndAHigherTermCancelsTheCheck),
                new TestCase("RaftNodeTest.steppedDownLeaderWithPreVoteKeepsItsTerm", suite::steppedDownLeaderWithPreVoteKeepsItsTerm),
                new TestCase("RaftNodeTest.nonLeadersAnswerClientsWithTheirHint", suite::nonLeadersAnswerClientsWithTheirHint),
                new TestCase("RaftNodeTest.leaderAppendsRequestsAndSessionsIgnoreARepeat", suite::leaderAppendsRequestsAndSessionsIgnoreARepeat),
                new TestCase("RaftNodeTest.laterLeaderCommitsARequestWithoutAnswering", suite::laterLeaderCommitsARequestWithoutAnswering),
                new TestCase("RaftNodeTest.followersApplySilentlyAndRebuildSessionsAfterRecovery", suite::followersApplySilentlyAndRebuildSessionsAfterRecovery),
                new TestCase("RaftNodeTest.localReadsAreAnsweredAtOnceOnlyByALeader", suite::localReadsAreAnsweredAtOnceOnlyByALeader),
                new TestCase("RaftNodeTest.readIndexWaitsForACommitThenAConfirmedRound", suite::readIndexWaitsForACommitThenAConfirmedRound),
                new TestCase("RaftNodeTest.onlyEchoesOfARoundConfirmItsReads", suite::onlyEchoesOfARoundConfirmItsReads),
                new TestCase("RaftNodeTest.followersEchoTheProbeOnlyInATermTheyAccept", suite::followersEchoTheProbeOnlyInATermTheyAccept),
                new TestCase("RaftNodeTest.leaderThatStepsDownRefusesWaitingReads", suite::leaderThatStepsDownRefusesWaitingReads),
                new TestCase("RaftNodeTest.halfOfAnEvenClusterDoesNotConfirmARead", suite::halfOfAnEvenClusterDoesNotConfirmARead),
                new TestCase("RaftNodeTest.readsDoNotOutliveTheLeadershipThatTookThem", suite::readsDoNotOutliveTheLeadershipThatTookThem),
                new TestCase("RaftNodeTest.transferToACaughtUpFollowerHandsOverOnceAndRefusesClients", suite::transferToACaughtUpFollowerHandsOverOnceAndRefusesClients),
                new TestCase("RaftNodeTest.laggingTargetIsCaughtUpBeforeItIsToldToTimeOut", suite::laggingTargetIsCaughtUpBeforeItIsToldToTimeOut),
                new TestCase("RaftNodeTest.timeoutNowStartsARealElectionAtOnce", suite::timeoutNowStartsARealElectionAtOnce),
                new TestCase("RaftNodeTest.transferRequestsAreRejectedUnlessALeaderCanHandOver", suite::transferRequestsAreRejectedUnlessALeaderCanHandOver),
                new TestCase("RaftNodeTest.aTransferEndsWithItsLeadership", suite::aTransferEndsWithItsLeadership),
                new TestCase("RaftNodeTest.followerCompactsOnlyAppliedEntriesAtTheThreshold", suite::followerCompactsOnlyAppliedEntriesAtTheThreshold),
                new TestCase("RaftNodeTest.consistencyCheckWorksAcrossTheSnapshot", suite::consistencyCheckWorksAcrossTheSnapshot),
                new TestCase("RaftNodeTest.leaderSendsItsSnapshotOnlyToPeersThatNeedCompactedEntries", suite::leaderSendsItsSnapshotOnlyToPeersThatNeedCompactedEntries),
                new TestCase("RaftNodeTest.installKeepsAMatchingSuffixAndOtherwiseDiscardsTheLog", suite::installKeepsAMatchingSuffixAndOtherwiseDiscardsTheLog),
                new TestCase("RaftNodeTest.coveredOrStaleSnapshotsChangeNothing", suite::coveredOrStaleSnapshotsChangeNothing),
                new TestCase("RaftNodeTest.recoveryStartsFromTheSnapshotWithItsSessions", suite::recoveryStartsFromTheSnapshotWithItsSessions),
                new TestCase("RaftNodeTest.votesCompareTheLastEntryAcrossTheSnapshot", suite::votesCompareTheLastEntryAcrossTheSnapshot),
                new TestCase("RaftNodeTest.conflictsAfterTheSnapshotAreTruncatedThere", suite::conflictsAfterTheSnapshotAreTruncatedThere)
        );
    }

    /** Everything a scripted peer received, with its tick (ADR-0034's tests read it from another class). */
    static List<String> received(Cluster cluster, NodeId peer) {
        return List.copyOf(cluster.peers().get(peer).received);
    }

    /** Lines a peer received whose body starts with {@code kind}. */
    static List<String> receivedOfKind(Cluster cluster, NodeId peer, String kind) {
        return cluster.peers().get(peer).received.stream()
                .filter(line -> line.substring(line.indexOf(' ') + 1).startsWith(kind + "[")).toList();
    }

    /** n1's observations of one kind, rendered with their time, in trace order. */
    static List<String> observed(Cluster cluster, Class<? extends Observation> kind) {
        var notes = new ArrayList<String>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(SimTime time, NodeId node, Observation observation)
                    && node.equals(N1) && kind.isInstance(observation)) {
                notes.add("t=" + time.ticks() + " " + observation);
            }
        }
        return notes;
    }

    /** The ticks at which n1's quorum timer fired. */
    private static List<Long> quorumChecks(Cluster cluster) {
        var ticks = new ArrayList<Long>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.TimerFired(SimTime time, NodeId node, String timer)
                    && node.equals(N1) && timer.equals(RaftNode.QUORUM_TIMER)) {
                ticks.add(time.ticks());
            }
        }
        return ticks;
    }

    /** Votes from n2 and n3 that arrive at t=7, two ticks after n1 stands for term 1 (it leads 3 of 5). */
    private static List<Planned> voteThenAnswer(Planned... answers) {
        var plan = new ArrayList<Planned>();
        plan.add(new Planned(6, N1, new RaftMessage.VoteReply(1, true)));
        plan.addAll(List.of(answers));
        return plan;
    }

    /** Members n1 to n3; n4 is a scripted client. */
    private static final List<NodeId> SERVERS = List.of(N1, N2, N3);

    /** An entry from client n4's request {@code sequence}. */
    private static LogEntry fromClient(long term, String command, long sequence) {
        return new LogEntry(term, command, new RequestId(N4, sequence));
    }

    private static List<LogEntry> entries(String... commands) {
        return Arrays.stream(commands).map(command -> new LogEntry(1, command)).toList();
    }

    private void grantsAtMostOneVotePerTerm() {
        var cluster = cluster(3, PATIENT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.RequestVote(1, 0, 0))),
                N3, List.of(new Planned(2, N1, new RaftMessage.RequestVote(1, 0, 0)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=3 VoteReply[term=1, granted=true]"), cluster.peers().get(N2).received);
        assertEquals(List.of("t=4 VoteReply[term=1, granted=false]"), cluster.peers().get(N3).received);
        assertEquals(new RaftState(1, Role.FOLLOWER, N2, null), cluster.subject().state());
    }

    private void refusesStaleTermsAndReportsItsOwnTerm() {
        var cluster = cluster(3, PATIENT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.RequestVote(5, 0, 0))),
                N3, List.of(new Planned(2, N1, new RaftMessage.RequestVote(3, 0, 0)),
                        new Planned(3, N1, new RaftMessage.AppendEntries(4, 0, 0, List.of(), 0)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=3 VoteReply[term=5, granted=true]"), cluster.peers().get(N2).received);
        assertEquals(List.of("t=4 VoteReply[term=5, granted=false]",
                "t=5 AppendReply[term=5, success=false, matchIndex=0]"), cluster.peers().get(N3).received);
        assertEquals(new RaftState(5, Role.FOLLOWER, N2, null), cluster.subject().state());
    }

    private void refusesCandidatesWithLessUpToDateLogs() {
        // n1's log ends at (index 1, term 2).
        var cluster = cluster(3, PATIENT, List.of(new LogEntry(2, "x")), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.RequestVote(3, 5, 1))),
                N3, List.of(new Planned(2, N1, new RaftMessage.RequestVote(3, 1, 2)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=3 VoteReply[term=3, granted=false]"), cluster.peers().get(N2).received);
        assertEquals(List.of("t=4 VoteReply[term=3, granted=true]"), cluster.peers().get(N3).received);
        assertEquals(new RaftState(3, Role.FOLLOWER, N3, null), cluster.subject().state());
    }

    private void candidateStepsDownForSameTermLeader() {
        // n1 times out at t=3 (term 1); n2 claims leadership of term 1 at t=4.
        var cluster = cluster(3, new RaftConfig(3, 3, 1), List.of(), Map.of(
                N2, List.of(new Planned(4, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0)))));
        cluster.network().runUntil(new SimTime(5), 1000);
        // Still voted for itself in term 1 (a vote lasts the whole term), now following n2.
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, N2), cluster.subject().state());
        cluster.network().runUntil(new SimTime(6), 1000);
        assertEquals(List.of("t=4 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]",
                "t=6 AppendReply[term=1, success=true, matchIndex=0]"), cluster.peers().get(N2).received);
    }

    private void leaderStepsDownOnHigherTermAndStopsHeartbeats() {
        // n1 times out at t=3, n2's vote arrives at t=5 (2 of 3), n3 starts term 7 at t=9
        // with a log as up to date as n1's (which holds the term-1 no-op).
        var cluster = cluster(3, new RaftConfig(3, 3, 1), List.of(), Map.of(
                N2, List.of(new Planned(4, N1, new RaftMessage.VoteReply(1, true))),
                N3, List.of(new Planned(8, N1, new RaftMessage.RequestVote(7, 1, 1)))));
        cluster.network().runUntil(new SimTime(5), 1000);
        assertEquals(Role.LEADER, cluster.subject().state().role());
        cluster.network().runUntil(new SimTime(11), 1000);
        assertEquals(new RaftState(7, Role.FOLLOWER, N3, null), cluster.subject().state());
        long lastHeartbeat = 0;
        for (String line : cluster.peers().get(N2).received) {
            if (line.contains("AppendEntries")) {
                assertTrue(line.contains("AppendEntries[term=1"));
                lastHeartbeat = Long.parseLong(line.substring(2, line.indexOf(' ')));
            }
        }
        // Heartbeats every tick from t=5 arrive one tick later; none are sent after stepping down at t=9.
        assertTrue(lastHeartbeat >= 9 && lastHeartbeat <= 10);
    }

    private void staleAndDuplicateVotesDoNotCount() {
        // Five members: n1 needs 3 distinct votes. It becomes a candidate at t=5.
        var cluster = cluster(5, new RaftConfig(5, 5, 1), List.of(), Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(7, N1, new RaftMessage.VoteReply(1, true))),
                N3, List.of(new Planned(6, N1, new RaftMessage.VoteReply(0, true)))));
        cluster.network().runUntil(new SimTime(9), 1000);
        assertEquals(new RaftState(1, Role.CANDIDATE, N1, null), cluster.subject().state());
    }

    private void majorityOfDistinctVotesElectsAndHeartbeatsAtOnce() {
        var cluster = cluster(5, new RaftConfig(5, 5, 1), List.of(), Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true))),
                N3, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)))));
        cluster.network().runUntil(new SimTime(8), 1000);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        // The new leader's first AppendEntries already carries its term-1 no-op.
        assertEquals(List.of(new LogEntry(1, RaftNode.NOOP)), cluster.subject().log());
        assertTrue(cluster.peers().get(new NodeId(4)).received.contains(
                "t=8 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[" + NOOP_1
                        + "], leaderCommit=0]"));
    }

    private void halfOfAnEvenClusterIsNotAMajority() {
        // Four members: self + n2 is 2 of 4, a tie, not a majority; n3's vote at t=8 makes 3 of 4.
        var cluster = cluster(4, new RaftConfig(5, 5, 1), List.of(), Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true))),
                N3, List.of(new Planned(8, N1, new RaftMessage.VoteReply(1, true)))));
        cluster.network().runUntil(new SimTime(8), 1000);
        assertEquals(new RaftState(1, Role.CANDIDATE, N1, null), cluster.subject().state());
        cluster.network().runUntil(new SimTime(9), 1000);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
    }

    private void rejectsForeignBodiesNonMembersAndOutsiders() {
        var foreign = cluster(3, PATIENT, List.of(), Map.of(N2, List.of(new Planned(1, N1, new Note("hi")))));
        assertThrows(IllegalArgumentException.class, () -> foreign.network().runUntil(new SimTime(5), 100));
        assertTrue(foreign.network().failed());
        var outsider = cluster(3, List.of(N1, N2), PATIENT, List.of(),
                Map.of(N3, List.of(new Planned(1, N1, new RaftMessage.RequestVote(1, 0, 0)))));
        assertThrows(IllegalArgumentException.class, () -> outsider.network().runUntil(new SimTime(5), 100));
        var notAMember = new SimulatedNetwork(Topology.fullMesh(2, 1),
                id -> new RaftNode(PATIENT, List.of(N2)));
        notAMember.start();
        assertThrows(IllegalStateException.class, () -> notAMember.runUntil(new SimTime(5), 100));
    }

    private void followerChecksConsistencyBeforeAppending() {
        var cluster = cluster(3, PATIENT, List.of(), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, entries("a"), 0)),
                // A gap: n1 has no entry 2 yet.
                new Planned(2, N1, new RaftMessage.AppendEntries(1, 2, 1, entries("c"), 0)),
                // A term mismatch: n1's entry 1 has term 1, not 2.
                new Planned(3, N1, new RaftMessage.AppendEntries(1, 1, 2, entries("c"), 0)),
                new Planned(4, N1, new RaftMessage.AppendEntries(1, 1, 1, entries("b"), 0)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of(
                "t=3 AppendReply[term=1, success=true, matchIndex=1]",
                "t=4 AppendReply[term=1, success=false, matchIndex=0]",
                "t=5 AppendReply[term=1, success=false, matchIndex=0]",
                "t=6 AppendReply[term=1, success=true, matchIndex=2]"), cluster.peers().get(N2).received);
        assertEquals(entries("a", "b"), cluster.subject().log());
        assertEquals(new RaftState(1, Role.FOLLOWER, null, N2), cluster.subject().state());
    }

    private void conflictsAreReplacedButReorderedMessagesEraseNothing() {
        // n1's durable log ends with an uncommitted term-2 entry that the term-3 leader lacks.
        var initial = List.of(new LogEntry(1, "a"), new LogEntry(1, "b"), new LogEntry(2, "c"));
        var cluster = cluster(3, PATIENT, initial, Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.AppendEntries(3, 1, 1,
                        List.of(new LogEntry(1, "b"), new LogEntry(3, "x")), 0)),
                // An older message delayed in the network: its entries are a prefix of the log.
                new Planned(2, N1, new RaftMessage.AppendEntries(3, 1, 1, List.of(new LogEntry(1, "b")), 0)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of(new LogEntry(1, "a"), new LogEntry(1, "b"), new LogEntry(3, "x")),
                cluster.subject().log());
        assertEquals(List.of(
                "t=3 AppendReply[term=3, success=true, matchIndex=3]",
                "t=4 AppendReply[term=3, success=true, matchIndex=2]"), cluster.peers().get(N2).received);
    }

    private void followerCommitIsBoundedByTheLastNewEntry() {
        var cluster = cluster(3, PATIENT, List.of(), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, entries("a", "b", "c"), 0)),
                // leaderCommit 3, but this message only vouches for entries up to index 1.
                new Planned(2, N1, new RaftMessage.AppendEntries(1, 1, 1, List.of(), 3)),
                new Planned(3, N1, new RaftMessage.AppendEntries(1, 3, 1, List.of(), 3)),
                // A late, lower leaderCommit never moves commitIndex back.
                new Planned(4, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 1)))));
        cluster.network().runUntil(new SimTime(3), 1000);
        assertEquals(1L, cluster.subject().commitIndex());
        assertEquals(List.of("a"), cluster.subject().appliedCommands());
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(3L, cluster.subject().commitIndex());
        assertEquals(List.of("a", "b", "c"), cluster.subject().appliedCommands());
        assertEquals(List.of(
                "t=3 EntryApplied[index=1, term=1, command=a]",
                "t=4 EntryApplied[index=2, term=1, command=b]",
                "t=4 EntryApplied[index=3, term=1, command=c]"), observed(cluster, EntryApplied.class));
    }

    private void refusesToTruncateCommittedEntries() {
        // A faulty term-2 "leader" contradicts an entry n1 already committed.
        var cluster = cluster(3, PATIENT, List.of(), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, entries("a"), 1)),
                new Planned(2, N1, new RaftMessage.AppendEntries(2, 0, 0, List.of(new LogEntry(2, "z")), 0)))));
        assertThrows(IllegalStateException.class, () -> cluster.network().runUntil(new SimTime(10), 1000));
        assertTrue(cluster.network().failed());
        assertEquals(entries("a"), cluster.subject().log());
    }

    private void leaderCommitsEarlierTermsOnlyThroughItsNoop() {
        // n2 leads term 1 and gives n1 one entry, then falls silent. n1 times out at t=8,
        // n3's vote makes it leader of term 2 at t=10, and n3 acknowledges in two steps.
        var cluster = cluster(3, PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, entries("old"), 0)),
                        // A stale term-1 acknowledgement that must not count in term 2.
                        new Planned(11, N1, new RaftMessage.AppendReply(1, true, 2))),
                N3, List.of(new Planned(9, N1, new RaftMessage.VoteReply(2, true)),
                        new Planned(11, N1, new RaftMessage.AppendReply(2, true, 1)),
                        new Planned(12, N1, new RaftMessage.AppendReply(2, true, 2)))));
        cluster.network().runUntil(new SimTime(12), 1000);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(List.of(new LogEntry(1, "old"), new LogEntry(2, RaftNode.NOOP)), cluster.subject().log());
        // Index 1 is on a majority (n1, n3) but from term 1, so it cannot commit by counting.
        assertEquals(0L, cluster.subject().commitIndex());
        cluster.network().runUntil(new SimTime(13), 1000);
        assertEquals(2L, cluster.subject().commitIndex());
        assertEquals(List.of("old", RaftNode.NOOP), cluster.subject().appliedCommands());
        cluster.network().runUntil(new SimTime(15), 1000);
        var toN2 = cluster.peers().get(N2).received;
        assertTrue(toN2.contains("t=9 RequestVote[term=2, lastLogIndex=1, lastLogTerm=1]"));
        // The heartbeat at t=14 carries the new commit index to n2, which never acknowledged.
        assertTrue(toN2.contains("t=15 AppendEntries[term=2, prevLogIndex=1, prevLogTerm=1, entries=["
                + new LogEntry(2, RaftNode.NOOP) + "], leaderCommit=2]"));
        assertEquals(List.of("t=10 EntryAppended[index=2, term=2, command=noop]"),
                observed(cluster, EntryAppended.class));
    }

    private void leaderBacksOffOneEntryButNeverBelowMatch() {
        // n1 holds [a, b], leads term 1 from t=8, and appends its no-op at index 3.
        var cluster = cluster(3, PROMPT, entries("a", "b"), Map.of(N2, List.of(
                new Planned(7, N1, new RaftMessage.VoteReply(1, true)),
                new Planned(9, N1, new RaftMessage.AppendReply(1, false, 0)),
                new Planned(10, N1, new RaftMessage.AppendReply(1, false, 0)),
                new Planned(11, N1, new RaftMessage.AppendReply(1, false, 0)),
                new Planned(12, N1, new RaftMessage.AppendReply(1, true, 3)),
                // An older success and a failure, both delayed past the success: neither may
                // lower the match, so the failure cannot push nextIndex below 4.
                new Planned(13, N1, new RaftMessage.AppendReply(1, true, 1)),
                new Planned(14, N1, new RaftMessage.AppendReply(1, false, 0)))));
        cluster.network().runUntil(new SimTime(18), 1000);
        var toN2 = cluster.peers().get(N2).received;
        assertTrue(toN2.contains("t=11 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries="
                + entries("b", RaftNode.NOOP) + ", leaderCommit=0]"));
        assertTrue(toN2.contains("t=12 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries="
                + entries("a", "b", RaftNode.NOOP) + ", leaderCommit=0]"));
        assertTrue(toN2.contains("t=16 AppendEntries[term=1, prevLogIndex=3, prevLogTerm=1, entries=[], leaderCommit=3]"));
        for (String line : toN2) {
            if (line.contains("AppendEntries") && Long.parseLong(line.substring(2, line.indexOf(' '))) >= 14) {
                assertTrue(line.contains("prevLogIndex=3"));
            }
        }
        assertEquals(3L, cluster.subject().commitIndex());
        assertEquals(List.of("a", "b", RaftNode.NOOP), cluster.subject().appliedCommands());
    }

    private void leaderBatchesEntriesAndContinuesAfterReplies() {
        // n1 leads term 1 from t=8; twenty commands arrive at t=9; n2 acknowledges one batch.
        var cluster = cluster(3, PROMPT, List.of(), Map.of(N2, List.of(
                new Planned(7, N1, new RaftMessage.VoteReply(1, true)),
                new Planned(10, N1, new RaftMessage.AppendReply(1, true, RaftNode.MAX_ENTRIES_PER_MESSAGE)))));
        var commands = new ArrayList<String>(List.of(RaftNode.NOOP));
        for (int i = 1; i <= 20; i++) {
            commands.add("c" + i);
            cluster.network().scheduleInput(new SimTime(9), N1, new ClientCommand("c" + i));
        }
        cluster.network().runUntil(new SimTime(12), 1000);
        var toN2 = cluster.peers().get(N2).received;
        var firstBatch = entries(commands.subList(0, 16).toArray(String[]::new));
        assertEquals("t=10 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=" + firstBatch
                + ", leaderCommit=0]", toN2.stream().filter(line -> line.startsWith("t=10 ")).reduce((a, b) -> b).get());
        // The reply at t=11 commits the first batch and immediately triggers the rest.
        var rest = entries(commands.subList(16, 21).toArray(String[]::new));
        assertTrue(toN2.contains("t=12 AppendEntries[term=1, prevLogIndex=16, prevLogTerm=1, entries=" + rest
                + ", leaderCommit=16]"));
        assertEquals(16L, cluster.subject().commitIndex());
        assertEquals(commands.subList(0, 16), cluster.subject().appliedCommands());
        assertEquals(21, cluster.subject().log().size());
    }

    private void nonLeadersRejectCommandsVisibly() {
        var cluster = cluster(3, PATIENT, List.of(), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0)))));
        cluster.network().scheduleInput(new SimTime(1), N1, new ClientCommand("early"));
        cluster.network().scheduleInput(new SimTime(3), N1, new ClientCommand("late"));
        cluster.network().scheduleInput(new SimTime(4), N1, new Note("not a command"));
        cluster.network().runUntil(new SimTime(3), 1000);
        assertEquals(List.of(
                "t=1 CommandRejected[command=early, leaderHint=null]",
                "t=3 CommandRejected[command=late, leaderHint=n2]"), observed(cluster, CommandRejected.class));
        assertEquals(List.of(), cluster.subject().log());
        assertThrows(IllegalArgumentException.class, () -> cluster.network().runUntil(new SimTime(5), 1000));
    }

    private void recoveryKeepsDurableStateAndRebuildsTheStateMachine() {
        // n1 votes for n3 in term 1, then n2 (term-1 leader) replicates and commits two entries.
        var cluster = cluster(3, PATIENT, List.of(), Map.of(
                N3, List.of(new Planned(1, N1, new RaftMessage.RequestVote(1, 0, 0))),
                N2, List.of(new Planned(2, N1, new RaftMessage.AppendEntries(1, 0, 0, entries("a", "b"), 2)),
                        new Planned(8, N1, new RaftMessage.AppendEntries(1, 2, 1, List.of(), 2)))));
        cluster.network().scheduleCrash(new SimTime(5), N1);
        cluster.network().scheduleRecover(new SimTime(7), N1);
        cluster.network().runUntil(new SimTime(4), 1000);
        assertEquals(List.of("a", "b"), cluster.subject().appliedCommands());
        cluster.network().runUntil(new SimTime(7), 1000);
        // Durable: term, vote, log. Volatile: role, leader, commit, and the state machine.
        assertEquals(new RaftState(1, Role.FOLLOWER, N3, null), cluster.subject().state());
        assertEquals(entries("a", "b"), cluster.subject().log());
        assertEquals(0L, cluster.subject().commitIndex());
        assertEquals(List.of(), cluster.subject().appliedCommands());
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("a", "b"), cluster.subject().appliedCommands());
        assertEquals(List.of(
                "t=3 EntryApplied[index=1, term=1, command=a]",
                "t=3 EntryApplied[index=2, term=1, command=b]",
                "t=9 EntryApplied[index=1, term=1, command=a]",
                "t=9 EntryApplied[index=2, term=1, command=b]"), observed(cluster, EntryApplied.class));
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 3));
    }

    private void recoveredLeaderReturnsAsAFollower() {
        // n1 leads term 1 from t=8, crashes at t=9, and recovers at t=10.
        var cluster = cluster(3, PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(7, N1, new RaftMessage.VoteReply(1, true)))));
        cluster.network().scheduleCrash(new SimTime(9), N1);
        cluster.network().scheduleRecover(new SimTime(10), N1);
        cluster.network().runUntil(new SimTime(8), 1000);
        assertEquals(Role.LEADER, cluster.subject().state().role());
        cluster.network().runUntil(new SimTime(10), 1000);
        // The vote and log are durable; leadership is not.
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, null), cluster.subject().state());
        assertEquals(List.of(new LogEntry(1, RaftNode.NOOP)), cluster.subject().log());
        // With no heartbeats it times out at t=16 like any follower and runs for term 2.
        cluster.network().runUntil(new SimTime(17), 1000);
        assertFalse(cluster.network().failed());
        assertEquals(new RaftState(2, Role.CANDIDATE, N1, null), cluster.subject().state());
        for (String line : cluster.peers().get(N2).received) {
            long at = Long.parseLong(line.substring(2, line.indexOf(' ')));
            assertFalse(at > 10 && line.contains("AppendEntries"));
        }
    }

    private void halfOfAnEvenClusterCannotCommit() {
        // Four members: n1 leads term 1 from t=8 with votes from n2 and n3 (3 of 4).
        // n2's acknowledgement makes 2 of 4 copies of the no-op, a tie; n3's makes 3 of 4.
        var cluster = cluster(4, PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(7, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(9, N1, new RaftMessage.AppendReply(1, true, 1))),
                N3, List.of(new Planned(7, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(10, N1, new RaftMessage.AppendReply(1, true, 1)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(Role.LEADER, cluster.subject().state().role());
        assertEquals(0L, cluster.subject().commitIndex());
        cluster.network().runUntil(new SimTime(11), 1000);
        assertEquals(1L, cluster.subject().commitIndex());
        assertEquals(List.of(RaftNode.NOOP), cluster.subject().appliedCommands());
    }

    private void majorityOfPreVotesStartsTheRealElection() {
        // n1 times out at t=6 and asks for pre-votes for term 1; n2's grant arrives at t=8 (2 of 3).
        var cluster = cluster(3, PRE_PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(7, N1, new RaftMessage.PreVoteReply(1, true)))));
        cluster.network().runUntil(new SimTime(7), 1000);
        // The term and the vote are unchanged, and nobody has been asked for a real vote.
        assertEquals(new RaftState(0, Role.PRE_CANDIDATE, null, null), cluster.subject().state());
        cluster.network().runUntil(new SimTime(9), 1000);
        assertEquals(new RaftState(1, Role.CANDIDATE, N1, null), cluster.subject().state());
        assertEquals(List.of("t=7 PreVote[term=1, lastLogIndex=0, lastLogTerm=0]",
                "t=9 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]"), cluster.peers().get(N3).received);
        assertEquals(List.of("t=0 RaftState[term=0, role=FOLLOWER, votedFor=null, leader=null]",
                "t=6 RaftState[term=0, role=PRE_CANDIDATE, votedFor=null, leader=null]",
                "t=8 RaftState[term=1, role=CANDIDATE, votedFor=n1, leader=null]"), observed(cluster, RaftState.class));
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 3));
    }

    private void grantingAPreVoteChangesNothing() {
        // n2 asks at t=1 whether n1 would vote for it in term 1; n1 has heard from no leader.
        var cluster = cluster(3, PRE_PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.PreVote(1, 0, 0)))));
        cluster.network().runUntil(new SimTime(5), 1000);
        assertEquals(List.of("t=3 PreVoteReply[term=1, granted=true]"), cluster.peers().get(N2).received);
        // Not the term, not the vote, and not the timer: a reset at t=2 would move the timeout to t=8.
        assertEquals(new RaftState(0, Role.FOLLOWER, null, null), cluster.subject().state());
        cluster.network().runUntil(new SimTime(6), 1000);
        assertEquals(new RaftState(0, Role.PRE_CANDIDATE, null, null), cluster.subject().state());
    }

    private void voterRefusesEachPreVoteConditionAlone() {
        // The proposed term is not above n1's: n2's real election already moved n1 to term 3.
        var notHigher = cluster(3, PRE_PATIENT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.RequestVote(3, 0, 0))),
                N3, List.of(new Planned(2, N1, new RaftMessage.PreVote(3, 0, 0)),
                        new Planned(3, N1, new RaftMessage.PreVote(4, 0, 0)))));
        notHigher.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=4 PreVoteReply[term=3, granted=false]", "t=5 PreVoteReply[term=4, granted=true]"),
                notHigher.peers().get(N3).received);
        // The log is behind: n1's last entry has term 2; the same request with term 2 is granted.
        var behind = cluster(3, PRE_PATIENT, List.of(new LogEntry(2, "x")), Map.of(
                N3, List.of(new Planned(1, N1, new RaftMessage.PreVote(5, 1, 1)),
                        new Planned(2, N1, new RaftMessage.PreVote(5, 1, 2)))));
        behind.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=3 PreVoteReply[term=0, granted=false]", "t=4 PreVoteReply[term=5, granted=true]"),
                behind.peers().get(N3).received);
        // A leader was heard: n2's heartbeat reaches n1 at t=2, and the minimum timeout is 50,
        // so a pre-vote arriving at t=51 is refused and one arriving at t=52 is granted.
        var lease = cluster(3, PRE_PATIENT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0))),
                N3, List.of(new Planned(50, N1, new RaftMessage.PreVote(2, 0, 0)),
                        new Planned(51, N1, new RaftMessage.PreVote(2, 0, 0)))));
        lease.network().runUntil(new SimTime(53), 1000);
        assertEquals(List.of("t=52 PreVoteReply[term=1, granted=false]", "t=53 PreVoteReply[term=2, granted=true]"),
                receivedOfKind(lease, N3, "PreVoteReply"));
        // A leader refuses: n1 leads term 1 from t=7 (it uses no PreVote itself).
        var leading = cluster(5, new RaftConfig(5, 5, 1), List.of(), Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true))),
                N3, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true))),
                N4, List.of(new Planned(8, N1, new RaftMessage.PreVote(2, 1, 1)))));
        leading.network().runUntil(new SimTime(10), 1000);
        assertEquals(Role.LEADER, leading.subject().state().role());
        assertEquals(List.of("t=10 PreVoteReply[term=1, granted=false]"), receivedOfKind(leading, N4, "PreVoteReply"));
    }

    private void onlyALeaseBoundMakesAPreVoteVoterRefuseRealVotes() {
        // ADR-0024, corrected in v1.18: under PreVote alone a server that hears from a leader refuses pre-votes, and
        // with a lease bound it refuses a real RequestVote too and keeps its term; without a lease bound it still
        // grants one, as before the correction. n2's heartbeat of term 1 reaches n1 at t=2 (minimum timeout 50, so
        // n1 hears from a leader until t=52); n3's RequestVote of term 2 reaches n1 at t=11.
        for (boolean leased : List.of(false, true)) {
            RaftConfig config = leased ? PRE_PATIENT.withLeaseBound(1100) : PRE_PATIENT;
            var cluster = cluster(3, config, List.of(), Map.of(
                    N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0))),
                    N3, List.of(new Planned(10, N1, new RaftMessage.RequestVote(2, 0, 0)))));
            cluster.network().runUntil(new SimTime(13), 1000);
            assertEquals(List.of(leased ? "t=12 VoteReply[term=1, granted=false]" : "t=12 VoteReply[term=2, granted=true]"),
                    receivedOfKind(cluster, N3, "VoteReply"));
            assertEquals(leased ? new RaftState(1, Role.FOLLOWER, null, N2) : new RaftState(2, Role.FOLLOWER, N3, null),
                    cluster.subject().state());
        }
    }

    private void refusalWithAHigherTermIsAdoptedButGrantsAreNot() {
        // n1 asks for term 1 at t=6. A grant for another proposal (term 5) is neither counted
        // nor adopted; a refusal from a voter already in term 4 makes n1 a follower of term 4.
        var cluster = cluster(3, PRE_PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(7, N1, new RaftMessage.PreVoteReply(5, true))),
                N3, List.of(new Planned(8, N1, new RaftMessage.PreVoteReply(4, false)))));
        cluster.network().runUntil(new SimTime(8), 1000);
        assertEquals(new RaftState(0, Role.PRE_CANDIDATE, null, null), cluster.subject().state());
        cluster.network().runUntil(new SimTime(9), 1000);
        assertEquals(new RaftState(4, Role.FOLLOWER, null, null), cluster.subject().state());
    }

    private void staleAndDuplicatePreVotesDoNotCount() {
        // Five members: n1 needs 3 pre-votes for term 1. n2 grants twice and n3 grants another
        // proposal (term 2); only n4's grant at t=10 makes the third.
        var cluster = cluster(5, PRE_PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(7, N1, new RaftMessage.PreVoteReply(1, true)),
                        new Planned(8, N1, new RaftMessage.PreVoteReply(1, true))),
                N3, List.of(new Planned(7, N1, new RaftMessage.PreVoteReply(2, true))),
                N4, List.of(new Planned(9, N1, new RaftMessage.PreVoteReply(1, true)))));
        cluster.network().runUntil(new SimTime(9), 1000);
        assertEquals(new RaftState(0, Role.PRE_CANDIDATE, null, null), cluster.subject().state());
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(new RaftState(1, Role.CANDIDATE, N1, null), cluster.subject().state());
    }

    private void preCandidateFollowsItsTermsLeaderAndIgnoresLateGrants() {
        // n1 votes for n2 in term 1 at t=2, so its timer next fires at t=8: a pre-candidate in
        // term 1, still backing n2. n2, now leader of term 1, reaches it at t=10. Two grants for
        // n1's proposal arrive at t=11, when it is a follower again, and change nothing.
        var cluster = cluster(3, PRE_PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.RequestVote(1, 0, 0)),
                        new Planned(9, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0)),
                        new Planned(10, N1, new RaftMessage.PreVoteReply(2, true))),
                N3, List.of(new Planned(10, N1, new RaftMessage.PreVoteReply(2, true)))));
        cluster.network().runUntil(new SimTime(9), 1000);
        assertEquals(new RaftState(1, Role.PRE_CANDIDATE, N2, null), cluster.subject().state());
        cluster.network().runUntil(new SimTime(12), 1000);
        assertEquals(new RaftState(1, Role.FOLLOWER, N2, N2), cluster.subject().state());
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 3));
    }

    private void preCandidateThatGrantsARealVoteFollows() {
        // n2's refusal carries term 1, so n1 follows term 1 without a vote. Its timer still fires
        // at t=6, making it a pre-candidate of term 1. n3, a candidate of term 1, asks for its vote
        // at t=7: n1 grants it and now backs n3 as a follower.
        var cluster = cluster(3, PRE_PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.VoteReply(1, false))),
                N3, List.of(new Planned(6, N1, new RaftMessage.RequestVote(1, 0, 0)))));
        cluster.network().runUntil(new SimTime(6), 1000);
        assertEquals(new RaftState(1, Role.PRE_CANDIDATE, null, null), cluster.subject().state());
        cluster.network().runUntil(new SimTime(8), 1000);
        assertEquals(new RaftState(1, Role.FOLLOWER, N3, null), cluster.subject().state());
        assertEquals(List.of("t=8 VoteReply[term=1, granted=true]"), receivedOfKind(cluster, N3, "VoteReply"));
    }

    private void splitElectionRestartsWithAPreVote() {
        // n1 passes its pre-vote at t=8 but wins no votes. At t=14 it times out as a candidate of
        // term 1 and asks for pre-votes for term 2, keeping its term-1 vote for itself.
        var cluster = cluster(3, PRE_PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(7, N1, new RaftMessage.PreVoteReply(1, true)))));
        cluster.network().runUntil(new SimTime(14), 1000);
        assertEquals(new RaftState(1, Role.PRE_CANDIDATE, N1, null), cluster.subject().state());
        cluster.network().runUntil(new SimTime(15), 1000);
        assertEquals(List.of("t=7 PreVote[term=1, lastLogIndex=0, lastLogTerm=0]",
                "t=15 PreVote[term=2, lastLogIndex=0, lastLogTerm=0]"), receivedOfKind(cluster, N3, "PreVote"));
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 3));
    }

    private void recoveryForgetsLeaderContact() {
        // n2's heartbeat reaches n1 at t=2. n1 crashes at t=3 and recovers at t=4 without that
        // memory, so n3's pre-vote arriving at t=6 (well within the 50-tick minimum) is granted.
        var cluster = cluster(3, PRE_PATIENT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0))),
                N3, List.of(new Planned(5, N1, new RaftMessage.PreVote(2, 0, 0)))));
        cluster.network().scheduleCrash(new SimTime(3), N1);
        cluster.network().scheduleRecover(new SimTime(4), N1);
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=7 PreVoteReply[term=2, granted=true]"), receivedOfKind(cluster, N3, "PreVoteReply"));
    }

    private void preCandidateForgetsItsLeader() {
        // n2 leads term 1 and reaches n1 at t=2, then falls silent; n1 times out at t=8 and,
        // as a pre-candidate, no longer names n2 (a refused command would point nowhere).
        var cluster = cluster(3, PRE_PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0)))));
        cluster.network().runUntil(new SimTime(7), 1000);
        assertEquals(new RaftState(1, Role.FOLLOWER, null, N2), cluster.subject().state());
        cluster.network().runUntil(new SimTime(8), 1000);
        assertEquals(new RaftState(1, Role.PRE_CANDIDATE, null, null), cluster.subject().state());
    }

    private void preVoteRoundsStartFromSelfOnly() {
        // Five members. n1 passes its first pre-vote at t=8 (n2, n3) and gets one real vote
        // (n2) as candidate of term 1. At t=14 it starts a new pre-vote round for term 2: that
        // vote must not count as a pre-vote, so n4's grant makes only 2 of 5.
        var cluster = cluster(5, PRE_PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(7, N1, new RaftMessage.PreVoteReply(1, true)),
                        new Planned(9, N1, new RaftMessage.VoteReply(1, true))),
                N3, List.of(new Planned(7, N1, new RaftMessage.PreVoteReply(1, true))),
                N4, List.of(new Planned(15, N1, new RaftMessage.PreVoteReply(2, true)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(new RaftState(1, Role.CANDIDATE, N1, null), cluster.subject().state());
        cluster.network().runUntil(new SimTime(16), 1000);
        assertEquals(new RaftState(1, Role.PRE_CANDIDATE, N1, null), cluster.subject().state());
    }

    private void singleNodePassesItsOwnPreVote() {
        var alone = cluster(1, PRE_PROMPT, List.of(), Map.of());
        alone.network().runUntil(new SimTime(6), 1000);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), alone.subject().state());
    }

    private void leaderWithoutAMajorityOfRepliesStepsDownInItsTerm() {
        // Five members. n1 leads term 1 from t=7; by its first quorum check (t=12) only n2 has
        // answered, 2 of 5, so it steps down in term 1, keeping its vote.
        var cluster = cluster(5, CHECKING, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(9, N1, new RaftMessage.AppendReply(1, true, 1))),
                N3, voteThenAnswer()));
        cluster.network().scheduleInput(new SimTime(14), N1, new ClientCommand("refused"));
        cluster.network().runUntil(new SimTime(11), 1000);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        cluster.network().runUntil(new SimTime(16), 1000);
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, null), cluster.subject().state());
        assertEquals(List.of(12L), quorumChecks(cluster));
        // A command after the step-down is refused visibly, with no leader to suggest.
        assertEquals(List.of("t=14 CommandRejected[command=refused, leaderHint=null]"),
                observed(cluster, CommandRejected.class));
        // Heartbeats stopped: the check fires before the t=12 heartbeat, so the last one left at t=11.
        assertTrue(receivedOfKind(cluster, N4, "AppendEntries").getLast().startsWith("t=12 "));
        // Its election timer runs again, so it stands for term 2 at t=17.
        cluster.network().runUntil(new SimTime(17), 1000);
        assertEquals(new RaftState(2, Role.CANDIDATE, N1, null), cluster.subject().state());
    }

    private void majorityKeepsTheLeaderAndEachWindowStartsEmpty() {
        // n2 and n3 answer in the first window (t=7..12]: 3 of 5, so n1 checks again at t=17. In
        // the second window only n2 answers; n3's earlier answer must not count again.
        var cluster = cluster(5, CHECKING, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(9, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(14, N1, new RaftMessage.AppendReply(1, true, 1))),
                N3, voteThenAnswer(new Planned(10, N1, new RaftMessage.AppendReply(1, true, 1)))));
        cluster.network().runUntil(new SimTime(16), 1000);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        cluster.network().runUntil(new SimTime(17), 1000);
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, null), cluster.subject().state());
        assertEquals(List.of(12L, 17L), quorumChecks(cluster));
    }

    private void refusalsCountButEarlierTermRepliesAndRepeatsDoNot() {
        // First window: n2 refuses (a log mismatch, but it follows n1) and n3 accepts: 3 of 5.
        // Second window: n2 answers twice and n4 answers for term 0: still 2 of 5.
        var cluster = cluster(5, CHECKING, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(9, N1, new RaftMessage.AppendReply(1, false, 0)),
                        new Planned(13, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(15, N1, new RaftMessage.AppendReply(1, true, 1))),
                N3, voteThenAnswer(new Planned(10, N1, new RaftMessage.AppendReply(1, true, 1))),
                N4, List.of(new Planned(14, N1, new RaftMessage.AppendReply(0, false, 0)))));
        cluster.network().runUntil(new SimTime(16), 1000);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        cluster.network().runUntil(new SimTime(17), 1000);
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, null), cluster.subject().state());
    }

    private void halfOfAnEvenClusterIsNoQuorum() {
        // Four members: n1 leads with n2's, n3's, and n4's votes. Only n2 answers in the first
        // window: n1 and n2 are 2 of 4, a tie, not a majority, so n1 steps down at t=12.
        var cluster = cluster(4, CHECKING, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(9, N1, new RaftMessage.AppendReply(1, true, 1))),
                N3, voteThenAnswer(), N4, voteThenAnswer()));
        cluster.network().runUntil(new SimTime(11), 1000);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        cluster.network().runUntil(new SimTime(12), 1000);
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, null), cluster.subject().state());
    }

    private void withoutCheckQuorumALeaderNeedsNoReplies() {
        // The same election without CheckQuorum: nobody answers, and n1 leads on with no quorum timer.
        var cluster = cluster(5, new RaftConfig(5, 5, 1), List.of(), Map.of(N2, voteThenAnswer(), N3, voteThenAnswer()));
        cluster.network().runUntil(new SimTime(60), 10_000);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(List.of(), quorumChecks(cluster));
    }

    private void singleNodeNeverStepsDown() {
        // Alone, n1 leads from t=5, and every check from t=10 to t=60 counts 1 of 1.
        var alone = cluster(1, CHECKING, List.of(), Map.of());
        alone.network().runUntil(new SimTime(60), 1000);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), alone.subject().state());
        assertEquals(List.of(10L, 15L, 20L, 25L, 30L, 35L, 40L, 45L, 50L, 55L, 60L), quorumChecks(alone));
        // With timeouts drawn from [5, 9], the window is the minimum: a check every 5 ticks from
        // the tick it became leader, never the maximum.
        var spread = cluster(1, new RaftConfig(5, 9, 1).withCheckQuorum(true), List.of(), Map.of());
        spread.network().runUntil(new SimTime(60), 1000);
        long elected = observed(spread, RaftState.class).stream().filter(line -> line.contains("role=LEADER"))
                .map(line -> Long.parseLong(line.substring(2, line.indexOf(' ')))).findFirst().orElseThrow();
        var expected = new ArrayList<Long>();
        for (long tick = elected + 5; tick <= 60; tick += 5) {
            expected.add(tick);
        }
        assertEquals(expected, quorumChecks(spread));
    }

    private void newLeadershipStartsUncheckedAndAHigherTermCancelsTheCheck() {
        // n1 leads term 1 from t=7 and hears n2 and n3 at t=9. n4's term-2 RequestVote deposes it at
        // t=10, before its first check: that check must go with the leadership (a quorum timer firing
        // on a follower fails the run). n1 wins term 3 at t=16 and hears nobody, so it steps down at
        // its first check, t=21: answers from term 1 do not carry over.
        var cluster = cluster(5, CHECKING, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(8, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(15, N1, new RaftMessage.VoteReply(3, true))),
                N3, voteThenAnswer(new Planned(8, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(15, N1, new RaftMessage.VoteReply(3, true))),
                N4, List.of(new Planned(9, N1, new RaftMessage.RequestVote(2, 1, 1)))));
        cluster.network().runUntil(new SimTime(11), 1000);
        assertEquals(new RaftState(2, Role.FOLLOWER, N4, null), cluster.subject().state());
        cluster.network().runUntil(new SimTime(20), 1000);
        assertEquals(new RaftState(3, Role.LEADER, N1, N1), cluster.subject().state());
        cluster.network().runUntil(new SimTime(21), 1000);
        assertEquals(new RaftState(3, Role.FOLLOWER, N1, null), cluster.subject().state());
        assertEquals(List.of(21L), quorumChecks(cluster));
    }

    private void steppedDownLeaderWithPreVoteKeepsItsTerm() {
        // With PreVote too: n1 passes its pre-vote at t=7, wins term 1 at t=9, hears nobody, and
        // steps down at t=14. When its timer fires at t=19 it becomes a pre-candidate, still in term 1.
        var cluster = cluster(5, CHECKING.withPreVote(true), List.of(), Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.PreVoteReply(1, true)),
                        new Planned(8, N1, new RaftMessage.VoteReply(1, true))),
                N3, List.of(new Planned(6, N1, new RaftMessage.PreVoteReply(1, true)),
                        new Planned(8, N1, new RaftMessage.VoteReply(1, true)))));
        cluster.network().runUntil(new SimTime(13), 1000);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        cluster.network().runUntil(new SimTime(18), 1000);
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, null), cluster.subject().state());
        cluster.network().runUntil(new SimTime(19), 1000);
        assertEquals(new RaftState(1, Role.PRE_CANDIDATE, N1, null), cluster.subject().state());
    }

    private void nonLeadersAnswerClientsWithTheirHint() {
        var cluster = cluster(4, SERVERS, PATIENT, List.of(), Map.of(
                N4, List.of(new Planned(1, N1, new ClientRequest(1, "a")), new Planned(4, N1, new ClientRequest(2, "b"))),
                N2, List.of(new Planned(2, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0)),
                        new Planned(7, N1, new ClientRequest(1, "c")))));
        cluster.network().runUntil(new SimTime(6), 1000);
        // No leader known yet, then n2: a refusal carries what n1 knows, and nothing is appended.
        assertEquals(List.of("t=3 ClientReply[sequence=1, applied=false, leaderHint=null]",
                "t=6 ClientReply[sequence=2, applied=false, leaderHint=n2]"), receivedOfKind(cluster, N4, "ClientReply"));
        assertEquals(List.of(), cluster.subject().log());
        assertEquals(List.of(), observed(cluster, CommandRejected.class));
        // A member is never a client.
        assertThrows(IllegalArgumentException.class, () -> cluster.network().runUntil(new SimTime(9), 1000));
    }

    private void leaderAppendsRequestsAndSessionsIgnoreARepeat() {
        // n1 leads term 1 from t=7; the client sends request 1 twice, then request 2 with the same command.
        var cluster = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(12, N1, new RaftMessage.AppendReply(1, true, 4))),
                N4, List.of(new Planned(8, N1, new ClientRequest(1, "a")), new Planned(9, N1, new ClientRequest(1, "a")),
                        new Planned(10, N1, new ClientRequest(2, "a")))));
        cluster.network().runUntil(new SimTime(12), 1000);
        assertEquals(List.of(new LogEntry(1, RaftNode.NOOP), fromClient(1, "a", 1), fromClient(1, "a", 1),
                fromClient(1, "a", 2)), cluster.subject().log());
        assertEquals(List.of(), receivedOfKind(cluster, N4, "ClientReply"));
        cluster.network().runUntil(new SimTime(14), 1000);
        // Committed at t=13: the repeat of request 1 is ignored; request 2 runs, although its command is the same.
        assertEquals(List.of(RaftNode.NOOP, "a", "a"), cluster.subject().appliedCommands());
        assertEquals(4L, cluster.subject().appliedIndex());
        assertEquals(List.of(
                "t=13 EntryApplied[index=1, term=1, command=noop]",
                "t=13 EntryApplied[index=2, term=1, command=a, request=n4#1, duplicate=false]",
                "t=13 EntryApplied[index=3, term=1, command=a, request=n4#1, duplicate=true]",
                "t=13 EntryApplied[index=4, term=1, command=a, request=n4#2, duplicate=false]"),
                observed(cluster, EntryApplied.class));
        // The leader that appended them answers each, the ignored repeat included.
        assertEquals(List.of("t=14 ClientReply[sequence=1, applied=true, leaderHint=n1]",
                "t=14 ClientReply[sequence=1, applied=true, leaderHint=n1]",
                "t=14 ClientReply[sequence=2, applied=true, leaderHint=n1]"), receivedOfKind(cluster, N4, "ClientReply"));
    }

    private void laterLeaderCommitsARequestWithoutAnswering() {
        // As in leaderCommitsEarlierTermsOnlyThroughItsNoop, but the term-1 entry came from client n4.
        var cluster = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(fromClient(1, "old", 1)), 0))),
                N3, List.of(new Planned(9, N1, new RaftMessage.VoteReply(2, true)),
                        new Planned(12, N1, new RaftMessage.AppendReply(2, true, 2)))));
        cluster.network().runUntil(new SimTime(15), 1000);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(List.of("old", RaftNode.NOOP), cluster.subject().appliedCommands());
        // n1 never received that request, so it has nobody to answer.
        assertEquals(List.of(), cluster.peers().get(N4).received);
    }

    private void followersApplySilentlyAndRebuildSessionsAfterRecovery() {
        var cluster = cluster(4, SERVERS, PATIENT, List.of(), Map.of(
                N2, List.of(new Planned(2, N1, new RaftMessage.AppendEntries(1, 0, 0,
                                List.of(fromClient(1, "a", 1), fromClient(1, "a", 1)), 2)),
                        new Planned(8, N1, new RaftMessage.AppendEntries(1, 2, 1, List.of(), 2)))));
        cluster.network().scheduleCrash(new SimTime(5), N1);
        cluster.network().scheduleRecover(new SimTime(7), N1);
        cluster.network().runUntil(new SimTime(10), 1000);
        // After the recovery the session is empty again, so the log replays to the same decisions.
        assertEquals(List.of(
                "t=3 EntryApplied[index=1, term=1, command=a, request=n4#1, duplicate=false]",
                "t=3 EntryApplied[index=2, term=1, command=a, request=n4#1, duplicate=true]",
                "t=9 EntryApplied[index=1, term=1, command=a, request=n4#1, duplicate=false]",
                "t=9 EntryApplied[index=2, term=1, command=a, request=n4#1, duplicate=true]"),
                observed(cluster, EntryApplied.class));
        assertEquals(List.of("a"), cluster.subject().appliedCommands());
        assertEquals(2L, cluster.subject().appliedIndex());
        assertEquals(List.of(), cluster.peers().get(N4).received);
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 3));
    }

    private static ClientQuery query(long sequence, ReadMode mode) {
        return new ClientQuery(sequence, "x", mode);
    }

    private void localReadsAreAnsweredAtOnceOnlyByALeader() {
        // n1 leads term 1 from t=7 with its no-op uncommitted: a LOCAL read is answered at once from what it applied.
        var cluster = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(),
                N4, List.of(new Planned(3, N1, query(1, ReadMode.LOCAL)), new Planned(8, N1, query(2, ReadMode.LOCAL)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=5 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]",
                "t=10 QueryReply[sequence=2, answered=true, value=null, index=0, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        // A read appends nothing.
        assertEquals(List.of(new LogEntry(1, RaftNode.NOOP)), cluster.subject().log());
        // A member is never a client.
        var member = cluster(4, SERVERS, PATIENT, List.of(), Map.of(N2, List.of(new Planned(1, N1, query(1, ReadMode.LOCAL)))));
        assertThrows(IllegalArgumentException.class, () -> member.network().runUntil(new SimTime(3), 1000));
    }

    private void readIndexWaitsForACommitThenAConfirmedRound() {
        var cluster = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N4, List.of(new Planned(8, N1, query(1, ReadMode.READ_INDEX))),
                N2, voteThenAnswer(new Planned(12, N1, new RaftMessage.AppendReply(1, true, 1))),
                N3, List.of(new Planned(15, N1, new RaftMessage.AppendReply(1, true, 1, 1)))));
        cluster.network().runUntil(new SimTime(12), 1000);
        // Step 1: the query arrived at t=9, before n1 committed anything of its term, so no round has started.
        assertEquals(List.of(), receivedOfKind(cluster, N4, "QueryReply"));
        assertFalse(cluster.peers().get(N2).received.stream().anyMatch(line -> line.contains("probe=")));
        cluster.network().runUntil(new SimTime(16), 1000);
        // Steps 2-3: n2's reply commits the no-op at t=13, which starts round 1 to every peer at once;
        // the heartbeat at t=15 carries the same round while the query waits.
        assertEquals(List.of("t=14 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=[], leaderCommit=1, probe=1]",
                "t=16 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=[], leaderCommit=1, probe=1]"),
                cluster.peers().get(N2).received.stream().filter(line -> line.contains("probe=")).toList());
        cluster.network().runUntil(new SimTime(17), 1000);
        // Steps 4-5: n3's echo at t=16 makes a majority with n1, which answers from its state at index 1.
        assertEquals(List.of("t=17 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        cluster.network().runUntil(new SimTime(30), 1000);
        // With no query waiting, the next heartbeat (sent at t=19) has probe 0 and prints as before.
        assertEquals(List.of("t=20 AppendEntries[term=1, prevLogIndex=1, prevLogTerm=1, entries=[], leaderCommit=1]"),
                receivedOfKind(cluster, N2, "AppendEntries").stream().filter(line -> line.startsWith("t=20 ")).toList());
    }

    private void onlyEchoesOfARoundConfirmItsReads() {
        // n1 leads from t=7 and commits its no-op at t=9; queries arrive at t=10 (round 1) and t=12 (round 2).
        var cluster = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N4, List.of(new Planned(9, N1, query(1, ReadMode.READ_INDEX)), new Planned(11, N1, query(2, ReadMode.READ_INDEX))),
                N2, voteThenAnswer(new Planned(8, N1, new RaftMessage.AppendReply(1, true, 1)),
                        // An answer to a heartbeat without a round confirms nothing.
                        new Planned(12, N1, new RaftMessage.AppendReply(1, true, 1, 0)),
                        // A refusal still accepts the leader: it confirms round 1, so query 1 only.
                        new Planned(13, N1, new RaftMessage.AppendReply(1, false, 0, 1))),
                N3, List.of(
                        // A reply from an earlier term confirms nothing, whatever it echoes.
                        new Planned(14, N1, new RaftMessage.AppendReply(0, true, 1, 2)),
                        new Planned(16, N1, new RaftMessage.AppendReply(1, true, 1, 2)))));
        cluster.network().runUntil(new SimTime(16), 1000);
        assertEquals(List.of("t=15 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        cluster.network().runUntil(new SimTime(20), 1000);
        assertEquals(List.of("t=15 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]",
                "t=18 QueryReply[sequence=2, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        // Each query started its own round, sent to every peer at once.
        assertEquals(List.of(1L, 2L), cluster.peers().get(N3).received.stream().filter(line -> line.contains("probe="))
                .map(line -> Long.parseLong(line.substring(line.indexOf("probe=") + 6, line.length() - 1))).distinct().toList());
    }

    private void followersEchoTheProbeOnlyInATermTheyAccept() {
        var cluster = cluster(3, PATIENT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0, 7)),
                        new Planned(3, N1, new RaftMessage.AppendEntries(1, 5, 1, List.of(), 0, 8)),
                        new Planned(7, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0, 9))),
                N3, List.of(new Planned(5, N1, new RaftMessage.RequestVote(2, 0, 0)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        // Accepted and refused for a missing entry: each echoes its request's round, since the follower accepts
        // the leader. Refused for an earlier term: no round. A leader re-elected after a crash numbers its rounds
        // from 1 again, so an echo of a round from before the crash, sent in the new term, would confirm a read
        // the new term never confirmed.
        assertEquals(List.of("t=3 AppendReply[term=1, success=true, matchIndex=0, probe=7]",
                "t=5 AppendReply[term=1, success=false, matchIndex=0, probe=8]",
                "t=9 AppendReply[term=2, success=false, matchIndex=0]"), cluster.peers().get(N2).received);
    }

    private void leaderThatStepsDownRefusesWaitingReads() {
        // A query waiting for the first commit, then a higher term: refused with no hint.
        var early = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(),
                N4, List.of(new Planned(7, N1, query(1, ReadMode.READ_INDEX))),
                N3, List.of(new Planned(8, N1, new RaftMessage.RequestVote(2, 1, 1)))));
        early.network().runUntil(new SimTime(12), 1000);
        assertEquals(List.of("t=10 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]"),
                receivedOfKind(early, N4, "QueryReply"));
        // A query waiting for its round, then a leader of a higher term: refused, and the next one too.
        var late = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(8, N1, new RaftMessage.AppendReply(1, true, 1))),
                N4, List.of(new Planned(9, N1, query(1, ReadMode.READ_INDEX)), new Planned(13, N1, query(2, ReadMode.READ_INDEX))),
                N3, List.of(new Planned(11, N1, new RaftMessage.AppendEntries(2, 1, 1, List.of(), 1)))));
        late.network().runUntil(new SimTime(16), 1000);
        assertEquals(List.of("t=13 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]",
                "t=15 QueryReply[sequence=2, answered=false, value=null, index=0, leaderHint=n3]"),
                receivedOfKind(late, N4, "QueryReply"));
        assertEquals(new RaftState(2, Role.FOLLOWER, null, N3), late.subject().state());
    }

    private void halfOfAnEvenClusterDoesNotConfirmARead() {
        // Four members: n1 leads from t=7 and commits at t=9; the query from client n5 starts round 1 at t=10.
        var n5 = new NodeId(5);
        var cluster = cluster(5, List.of(N1, N2, N3, N4), PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(8, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(11, N1, new RaftMessage.AppendReply(1, true, 1, 1))),
                N3, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(8, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(13, N1, new RaftMessage.AppendReply(1, true, 1, 1))),
                n5, List.of(new Planned(9, N1, query(1, ReadMode.READ_INDEX)))));
        cluster.network().runUntil(new SimTime(14), 1000);
        // n1 and n2 are two of four: not a majority, so nothing is answered yet.
        assertEquals(List.of(), receivedOfKind(cluster, n5, "QueryReply"));
        cluster.network().runUntil(new SimTime(15), 1000);
        assertEquals(List.of("t=15 QueryReply[sequence=1, answered=true, value=null, index=1, leaderHint=n1]"),
                receivedOfKind(cluster, n5, "QueryReply"));
    }

    private void readsDoNotOutliveTheLeadershipThatTookThem() {
        // A read waiting for round 1 when a term-2 leader appears is refused; when n1 leads again in term 3,
        // its heartbeats carry no probe, and a late echo of round 1 answers nothing.
        var steppedDown = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(8, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(18, N1, new RaftMessage.VoteReply(3, true)),
                        new Planned(20, N1, new RaftMessage.AppendReply(3, true, 2, 1))),
                N4, List.of(new Planned(9, N1, query(1, ReadMode.READ_INDEX))),
                N3, List.of(new Planned(11, N1, new RaftMessage.AppendEntries(2, 1, 1, List.of(), 1)))));
        steppedDown.network().runUntil(new SimTime(25), 1000);
        assertEquals(new RaftState(3, Role.LEADER, N1, N1), steppedDown.subject().state());
        assertEquals(List.of("t=13 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=null]"),
                receivedOfKind(steppedDown, N4, "QueryReply"));
        assertFalse(receivedOfKind(steppedDown, N2, "AppendEntries").stream()
                .anyMatch(line -> line.contains("term=3") && line.contains("probe=")));
        // A crash loses a waiting read: after recovery n1 leads term 2 and answers only the new read.
        var crashed = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(8, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(18, N1, new RaftMessage.VoteReply(2, true)),
                        new Planned(20, N1, new RaftMessage.AppendReply(2, true, 2)),
                        new Planned(23, N1, new RaftMessage.AppendReply(2, true, 2, 1))),
                N4, List.of(new Planned(9, N1, query(1, ReadMode.READ_INDEX)), new Planned(21, N1, query(2, ReadMode.READ_INDEX)))));
        crashed.network().scheduleCrash(new SimTime(11), N1);
        crashed.network().scheduleRecover(new SimTime(12), N1);
        crashed.network().runUntil(new SimTime(30), 1000);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), crashed.subject().state());
        assertEquals(List.of("t=25 QueryReply[sequence=2, answered=true, value=null, index=2, leaderHint=n1]"),
                receivedOfKind(crashed, N4, "QueryReply"));
    }

    private void transferToACaughtUpFollowerHandsOverOnceAndRefusesClients() {
        // n1 leads term 1 from t=7; n2's reply at t=9 shows it stores the no-op, so n2 is caught up.
        var cluster = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(8, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(12, N1, new RaftMessage.AppendReply(1, true, 1))),
                N4, List.of(new Planned(11, N1, new ClientRequest(1, "a")), new Planned(12, N1, query(1, ReadMode.READ_INDEX)),
                        new Planned(16, N1, new ClientRequest(2, "c")))));
        cluster.network().scheduleInput(new SimTime(10), N1, new TransferLeadership(N2));
        cluster.network().scheduleInput(new SimTime(13), N1, new ClientCommand("b"));
        cluster.network().scheduleInput(new SimTime(18), N1, new ClientCommand("d"));
        cluster.network().runUntil(new SimTime(20), 1000);
        // Step 3 at once, and only once: the later reply from n2 sends nothing more.
        assertEquals(List.of("t=10 TransferStarted[term=1, target=n2]"), observed(cluster, TransferStarted.class));
        assertEquals(List.of("t=11 TimeoutNow[term=1]"), receivedOfKind(cluster, N2, "TimeoutNow"));
        // Step 1: a request, a query, and a command are refused with the target as hint, and nothing is appended.
        assertEquals(List.of("t=13 ClientReply[sequence=1, applied=false, leaderHint=n2]"), receivedOfKind(cluster, N4, "ClientReply"));
        assertEquals(List.of("t=14 QueryReply[sequence=1, answered=false, value=null, index=0, leaderHint=n2]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        assertEquals(List.of("t=13 CommandRejected[command=b, leaderHint=n2]"), observed(cluster, CommandRejected.class));
        // n2 never starts an election here, so the transfer aborts after the minimum timeout, 6 ticks;
        // n1 still leads term 1 and accepts operations again.
        assertEquals(List.of("t=16 TransferAborted[term=1, target=n2]"), observed(cluster, TransferAborted.class));
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(List.of(new LogEntry(1, RaftNode.NOOP), fromClient(1, "c", 2), new LogEntry(1, "d")),
                cluster.subject().log());
        // A new transfer after an abort starts afresh: it sends its own TimeoutNow.
        var again = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(8, N1, new RaftMessage.AppendReply(1, true, 1)))));
        again.network().scheduleInput(new SimTime(10), N1, new TransferLeadership(N2));
        again.network().scheduleInput(new SimTime(17), N1, new TransferLeadership(N2));
        again.network().runUntil(new SimTime(18), 1000);
        assertEquals(List.of("t=10 TransferStarted[term=1, target=n2]", "t=17 TransferStarted[term=1, target=n2]"),
                observed(again, TransferStarted.class));
        assertEquals(List.of("t=11 TimeoutNow[term=1]", "t=18 TimeoutNow[term=1]"), receivedOfKind(again, N2, "TimeoutNow"));
    }

    private void laggingTargetIsCaughtUpBeforeItIsToldToTimeOut() {
        // n1 leads from t=7 and appends the client's "a" at t=9; n3 has answered nothing, so it is behind.
        var cluster = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(),
                N3, List.of(new Planned(11, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(13, N1, new RaftMessage.AppendReply(1, true, 2))),
                N4, List.of(new Planned(8, N1, new ClientRequest(1, "a")))));
        cluster.network().scheduleInput(new SimTime(10), N1, new TransferLeadership(N3));
        cluster.network().runUntil(new SimTime(14), 1000);
        // Step 2 starts at once: an AppendEntries sent at t=10, before the heartbeat at t=11, from n3's nextIndex.
        assertEquals(List.of("t=11 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[" + NOOP_1 + ", "
                + fromClient(1, "a", 1) + "], leaderCommit=0]"), receivedOfKind(cluster, N3, "AppendEntries").stream()
                .filter(line -> line.startsWith("t=11 ")).toList());
        // A reply that stores only the no-op is not caught up; the one that stores "a" is.
        assertEquals(List.of(), receivedOfKind(cluster, N3, "TimeoutNow"));
        cluster.network().runUntil(new SimTime(16), 1000);
        assertEquals(List.of("t=15 TimeoutNow[term=1]"), receivedOfKind(cluster, N3, "TimeoutNow"));
    }

    private void timeoutNowStartsARealElectionAtOnce() {
        // n1 follows n2 in term 1 from t=2; n2's TimeoutNow arrives at t=4, long before n1's timeout.
        for (RaftConfig config : List.of(PATIENT, PRE_PATIENT)) {
            var cluster = cluster(3, config, List.of(), Map.of(
                    N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0)),
                            new Planned(3, N1, new RaftMessage.TimeoutNow(1)),
                            // A request from an earlier term is stale.
                            new Planned(6, N1, new RaftMessage.TimeoutNow(1)))));
            cluster.network().runUntil(new SimTime(8), 1000);
            // A candidate of term 2 at once, with a real vote request even under PreVote, flagged as a transfer's
            // (ADR-0021).
            assertEquals(new RaftState(2, Role.CANDIDATE, N1, null), cluster.subject().state());
            assertEquals(List.of("t=5 RequestVote[term=2, lastLogIndex=0, lastLogTerm=0, transfer=true]"),
                    receivedOfKind(cluster, N3, "RequestVote"));
            assertEquals(List.of(), receivedOfKind(cluster, N3, "PreVote"));
        }
        // A pre-candidate of the term is told too: n1's timer fires at t=8 and the request arrives at t=9.
        var preCandidate = cluster(3, PRE_PROMPT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0)),
                        new Planned(8, N1, new RaftMessage.TimeoutNow(1)))));
        preCandidate.network().runUntil(new SimTime(8), 1000);
        assertEquals(Role.PRE_CANDIDATE, preCandidate.subject().state().role());
        preCandidate.network().runUntil(new SimTime(9), 1000);
        assertEquals(new RaftState(2, Role.CANDIDATE, N1, null), preCandidate.subject().state());
        // Only a leader of its own term can send it, so a leader or a candidate of that term fails loudly.
        var leader = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(), N3, List.of(new Planned(8, N1, new RaftMessage.TimeoutNow(1)))));
        assertThrows(IllegalStateException.class, () -> leader.network().runUntil(new SimTime(10), 1000));
        var candidate = cluster(3, PROMPT, List.of(), Map.of(N2, List.of(new Planned(6, N1, new RaftMessage.TimeoutNow(1)))));
        assertThrows(IllegalStateException.class, () -> candidate.network().runUntil(new SimTime(8), 1000));
    }

    private void transferRequestsAreRejectedUnlessALeaderCanHandOver() {
        var follower = cluster(3, PATIENT, List.of(), Map.of());
        follower.network().scheduleInput(new SimTime(1), N1, new TransferLeadership(N2));
        follower.network().runUntil(new SimTime(2), 1000);
        assertEquals(List.of("t=1 TransferRejected[target=n2, reason=NOT_LEADER]"), observed(follower, TransferRejected.class));
        // n1 leads from t=7: to itself, then to n3 (started), then to n2 while still transferring.
        var leader = cluster(4, SERVERS, PROMPT, List.of(), Map.of(N2, voteThenAnswer()));
        leader.network().scheduleInput(new SimTime(8), N1, new TransferLeadership(N1));
        leader.network().scheduleInput(new SimTime(9), N1, new TransferLeadership(N3));
        leader.network().scheduleInput(new SimTime(10), N1, new TransferLeadership(N2));
        leader.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=8 TransferRejected[target=n1, reason=SELF]", "t=10 TransferRejected[target=n2, reason=BUSY]"),
                observed(leader, TransferRejected.class));
        assertEquals(List.of("t=9 TransferStarted[term=1, target=n3]"), observed(leader, TransferStarted.class));
        // A target outside the cluster is invalid input, and so is any other body.
        leader.network().scheduleInput(new SimTime(11), N1, new TransferLeadership(N4));
        assertThrows(IllegalArgumentException.class, () -> leader.network().runUntil(new SimTime(11), 1000));
        var other = cluster(3, PATIENT, List.of(), Map.of());
        other.network().scheduleInput(new SimTime(1), N1, new Note("x"));
        assertThrows(IllegalArgumentException.class, () -> other.network().runUntil(new SimTime(1), 1000));
    }

    private void aTransferEndsWithItsLeadership() {
        // n2 is caught up and told to time out at t=11; its vote request reaches n1 at t=12. n1 steps down and
        // votes for it; the transfer timer is cancelled, so it never fires on a follower (that would throw).
        var handedOver = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(8, N1, new RaftMessage.AppendReply(1, true, 1)),
                        new Planned(11, N1, new RaftMessage.RequestVote(2, 1, 1))),
                N4, List.of(new Planned(13, N1, new ClientRequest(1, "a")))));
        handedOver.network().scheduleInput(new SimTime(10), N1, new TransferLeadership(N2));
        handedOver.network().runUntil(new SimTime(17), 1000);
        assertEquals(new RaftState(2, Role.FOLLOWER, N2, null), handedOver.subject().state());
        assertEquals(List.of("t=13 VoteReply[term=2, granted=true]"), receivedOfKind(handedOver, N2, "VoteReply"));
        assertEquals(List.of(), observed(handedOver, TransferAborted.class));
        // The transfer is forgotten too: as a follower that knows no leader yet, n1 refuses with no hint.
        assertEquals(List.of("t=15 ClientReply[sequence=1, applied=false, leaderHint=null]"),
                receivedOfKind(handedOver, N4, "ClientReply"));
        // A crash ends one too: recovered, n1 leads term 2 from t=19 and appends the client's request.
        var crashed = cluster(4, SERVERS, PROMPT, List.of(), Map.of(
                N2, voteThenAnswer(new Planned(18, N1, new RaftMessage.VoteReply(2, true))),
                N4, List.of(new Planned(20, N1, new ClientRequest(1, "a")))));
        crashed.network().scheduleInput(new SimTime(10), N1, new TransferLeadership(N3));
        crashed.network().scheduleCrash(new SimTime(11), N1);
        crashed.network().scheduleRecover(new SimTime(12), N1);
        crashed.network().runUntil(new SimTime(22), 1000);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), crashed.subject().state());
        assertEquals(fromClient(2, "a", 1), crashed.subject().log().getLast());
        assertEquals(List.of(), receivedOfKind(crashed, N4, "ClientReply"));
    }

    /** A snapshot with no sessions. */
    private static Snapshot snapshot(long index, long term, Map<String, String> values, long executed) {
        return Snapshot.of(index, term, values, Map.of(), executed);
    }

    private void followerCompactsOnlyAppliedEntriesAtTheThreshold() {
        // Threshold 2: three entries arrive at t=2, two commit at t=3, the third at t=4.
        var cluster = cluster(3, PATIENT.withSnapshotThreshold(2), List.of(), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, entries("a=1", "b=2", "c=3"), 0)),
                new Planned(2, N1, new RaftMessage.AppendEntries(1, 3, 1, List.of(), 2)),
                new Planned(3, N1, new RaftMessage.AppendEntries(1, 3, 1, List.of(), 3)))));
        cluster.network().runUntil(new SimTime(2), 1000);
        assertTrue(cluster.subject().snapshot().isEmpty());
        cluster.network().runUntil(new SimTime(3), 1000);
        // Two applied entries reach the threshold: the snapshot covers them, not the uncommitted third.
        assertEquals(snapshot(2, 1, Map.of("a", "1", "b", "2"), 2), cluster.subject().snapshot().orElseThrow());
        assertEquals(entries("c=3"), cluster.subject().log());
        assertEquals(2L, cluster.subject().snapshotIndex());
        assertEquals(3L, cluster.subject().lastIndex());
        assertEquals(List.of(), cluster.subject().appliedCommands());
        cluster.network().runUntil(new SimTime(10), 1000);
        // One more applied entry is below the threshold: no second snapshot.
        assertEquals(List.of("t=3 SnapshotTaken[index=2, term=1]"), observed(cluster, SnapshotTaken.class));
        assertEquals(List.of("c=3"), cluster.subject().appliedCommands());
        assertEquals(3L, cluster.subject().executedCount());
        assertEquals(3L, cluster.subject().appliedIndex());
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 3));
    }

    private void consistencyCheckWorksAcrossTheSnapshot() {
        // As above, n1 holds a snapshot at 2 (term 1) and entry 3 by t=4.
        var cluster = cluster(3, PATIENT.withSnapshotThreshold(2), List.of(), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, entries("a=1", "b=2", "c=3"), 2)),
                // Follows the snapshot's own index and term: accepted, entry 3 kept, entry 4 added.
                new Planned(4, N1, new RaftMessage.AppendEntries(1, 2, 1, entries("c=3", "d=4"), 2)),
                // Follows an entry the snapshot replaced: committed here, so the same; entries up to 2 are skipped.
                new Planned(5, N1, new RaftMessage.AppendEntries(1, 1, 1, entries("b=2", "c=3"), 2)),
                // Claims another term at the snapshot's index: refused like any mismatch.
                new Planned(6, N1, new RaftMessage.AppendEntries(1, 2, 2, entries("x"), 2)),
                // Starts from the beginning: the entries the snapshot replaced are skipped, the rest match.
                new Planned(7, N1, new RaftMessage.AppendEntries(1, 0, 0, entries("a=1", "b=2", "c=3", "d=4"), 2)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of(
                "t=3 AppendReply[term=1, success=true, matchIndex=3]",
                "t=6 AppendReply[term=1, success=true, matchIndex=4]",
                "t=7 AppendReply[term=1, success=true, matchIndex=3]",
                "t=8 AppendReply[term=1, success=false, matchIndex=0]",
                "t=9 AppendReply[term=1, success=true, matchIndex=4]"), cluster.peers().get(N2).received);
        assertEquals(entries("c=3", "d=4"), cluster.subject().log());
        assertEquals(2L, cluster.subject().snapshotIndex());
        assertFalse(cluster.network().failed());
    }

    private void leaderSendsItsSnapshotOnlyToPeersThatNeedCompactedEntries() {
        // n1 holds x=5 and leads term 1 from t=7 with its no-op at 2; threshold 1. n2 acknowledges both at t=9,
        // which commits them, and n1 compacts at once. n3 never answered, so it still needs entry 2.
        var cluster = cluster(4, SERVERS, PROMPT.withSnapshotThreshold(1), List.of(new LogEntry(1, "x=5")), Map.of(
                N2, voteThenAnswer(new Planned(8, N1, new RaftMessage.AppendReply(1, true, 2))),
                N3, List.of(new Planned(12, N1, new RaftMessage.AppendReply(1, true, 2))),
                N4, List.of(new Planned(10, N1, query(1, ReadMode.LOCAL)))));
        cluster.network().runUntil(new SimTime(12), 1000);
        assertEquals(List.of("t=9 SnapshotTaken[index=2, term=1]"), observed(cluster, SnapshotTaken.class));
        assertEquals(List.of(), cluster.subject().log());
        // The heartbeat at t=11: n3 gets the snapshot, n2 an AppendEntries anchored on the snapshot's term.
        assertEquals(List.of("t=12 InstallSnapshot[term=1, snapshot=Snapshot[index=2, term=1, values={x=5}, sessions={}, executed=2]]"),
                receivedOfKind(cluster, N3, "InstallSnapshot"));
        assertTrue(cluster.peers().get(N2).received.contains(
                "t=12 AppendEntries[term=1, prevLogIndex=2, prevLogTerm=1, entries=[], leaderCommit=2]"));
        assertEquals(List.of(), receivedOfKind(cluster, N2, "InstallSnapshot"));
        // A read is answered from the snapshot's state.
        assertEquals(List.of("t=12 QueryReply[sequence=1, answered=true, value=5, index=2, leaderHint=n1]"),
                receivedOfKind(cluster, N4, "QueryReply"));
        // n3's reply, whose match is the snapshot's index, ends the snapshots: the next heartbeat is an AppendEntries.
        cluster.network().runUntil(new SimTime(16), 1000);
        assertEquals(1, receivedOfKind(cluster, N3, "InstallSnapshot").size());
        assertTrue(cluster.peers().get(N3).received.contains(
                "t=16 AppendEntries[term=1, prevLogIndex=2, prevLogTerm=1, entries=[], leaderCommit=2]"));
    }

    private void installKeepsAMatchingSuffixAndOtherwiseDiscardsTheLog() {
        var offered = snapshot(2, 1, Map.of("a", "1", "b", "2"), 2);
        // n1 holds a, b, c uncommitted; the snapshot ends with its entry 2, so entry 3 stays.
        var matching = cluster(3, PATIENT, entries("a=1", "b=2", "c=3"), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.InstallSnapshot(1, offered)))));
        matching.network().runUntil(new SimTime(5), 1000);
        assertEquals(entries("c=3"), matching.subject().log());
        assertEquals(offered, matching.subject().snapshot().orElseThrow());
        assertEquals(2L, matching.subject().commitIndex());
        assertEquals(2L, matching.subject().appliedIndex());
        assertEquals(2L, matching.subject().executedCount());
        assertEquals(List.of("t=2 SnapshotInstalled[index=2, term=1]"), observed(matching, SnapshotInstalled.class));
        assertEquals(List.of("t=3 AppendReply[term=1, success=true, matchIndex=2]"), matching.peers().get(N2).received);
        assertEquals(new RaftState(1, Role.FOLLOWER, null, N2), matching.subject().state());
        // Here n1's entry 2 has term 1 but the term-2 leader's snapshot ends with a term-2 entry: the whole log goes.
        var conflicting = cluster(3, PATIENT, entries("a=1", "x=9", "c=3"), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.InstallSnapshot(2, snapshot(2, 2, Map.of("a", "1", "b", "2"), 2))))));
        conflicting.network().runUntil(new SimTime(5), 1000);
        assertEquals(List.of(), conflicting.subject().log());
        assertEquals(2L, conflicting.subject().lastIndex());
        // So does a log that ends before the snapshot.
        var behind = cluster(3, PATIENT, entries("a=1"), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.InstallSnapshot(1, offered)))));
        behind.network().runUntil(new SimTime(5), 1000);
        assertEquals(List.of(), behind.subject().log());
        assertEquals(2L, behind.subject().commitIndex());
    }

    private void coveredOrStaleSnapshotsChangeNothing() {
        var cluster = cluster(3, PATIENT, List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, entries("a=1", "b=2"), 2)),
                        // n1 already committed index 1: it keeps its log and only acknowledges.
                        new Planned(2, N1, new RaftMessage.InstallSnapshot(1, snapshot(1, 1, Map.of("a", "1"), 1))),
                        // After n3 leads term 2, a term-1 snapshot is refused with the current term.
                        new Planned(4, N1, new RaftMessage.InstallSnapshot(1, snapshot(2, 1, Map.of("a", "1", "b", "2"), 2)))),
                N3, List.of(new Planned(3, N1, new RaftMessage.AppendEntries(2, 2, 1, List.of(), 2)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of(
                "t=3 AppendReply[term=1, success=true, matchIndex=2]",
                "t=4 AppendReply[term=1, success=true, matchIndex=1]",
                "t=6 AppendReply[term=2, success=false, matchIndex=0]"), cluster.peers().get(N2).received);
        assertTrue(cluster.subject().snapshot().isEmpty());
        assertEquals(entries("a=1", "b=2"), cluster.subject().log());
        assertEquals(List.of(), observed(cluster, SnapshotInstalled.class));
        assertEquals(new RaftState(2, Role.FOLLOWER, null, N3), cluster.subject().state());
    }

    private void recoveryStartsFromTheSnapshotWithItsSessions() {
        // Threshold 2: client n4's requests 1-3; n1 snapshots at 2 (sessions n4:1-2), applies 3, then crashes.
        var requests = List.of(fromClient(1, "a=1", 1), fromClient(1, "b=2", 2), fromClient(1, "c=3", 3));
        var cluster = cluster(4, SERVERS, PATIENT.withSnapshotThreshold(2), List.of(), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, requests, 2)),
                new Planned(2, N1, new RaftMessage.AppendEntries(1, 3, 1, List.of(), 3)),
                // After the recovery: request 1 again, appended by a retry, commits with entry 3.
                new Planned(8, N1, new RaftMessage.AppendEntries(1, 3, 1, List.of(fromClient(1, "a=1", 1)), 4)))));
        cluster.network().scheduleCrash(new SimTime(5), N1);
        cluster.network().scheduleRecover(new SimTime(7), N1);
        cluster.network().runUntil(new SimTime(7), 1000);
        // Restored: the snapshot's state, applied and committed through its index; the log after it kept.
        assertEquals(List.of("t=7 SnapshotRestored[index=2, term=1]"), observed(cluster, SnapshotRestored.class));
        assertEquals(2L, cluster.subject().commitIndex());
        assertEquals(2L, cluster.subject().appliedIndex());
        assertEquals(List.of(), cluster.subject().appliedCommands());
        assertEquals(2L, cluster.subject().executedCount());
        assertEquals(List.of(fromClient(1, "c=3", 3)), cluster.subject().log());
        cluster.network().runUntil(new SimTime(10), 1000);
        // It applies only the later entries, and its sessions remember request 1 from the snapshot.
        assertEquals(List.of(
                "t=2 EntryApplied[index=1, term=1, command=a=1, request=n4#1, duplicate=false]",
                "t=2 EntryApplied[index=2, term=1, command=b=2, request=n4#2, duplicate=false]",
                "t=3 EntryApplied[index=3, term=1, command=c=3, request=n4#3, duplicate=false]",
                "t=9 EntryApplied[index=3, term=1, command=c=3, request=n4#3, duplicate=false]",
                "t=9 EntryApplied[index=4, term=1, command=a=1, request=n4#1, duplicate=true]"),
                observed(cluster, EntryApplied.class));
        // Entries 3 and 4 reach the threshold again: the new snapshot counts the duplicate as applied, not executed.
        assertEquals(List.of("t=2 SnapshotTaken[index=2, term=1]", "t=9 SnapshotTaken[index=4, term=1]"),
                observed(cluster, SnapshotTaken.class));
        assertEquals(Snapshot.of(4, 1, Map.of("a", "1", "b", "2", "c", "3"),
                Map.of(N4, new java.util.TreeSet<>(List.of(1L, 2L, 3L))), 3), cluster.subject().snapshot().orElseThrow());
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 3));
    }

    private void votesCompareTheLastEntryAcrossTheSnapshot() {
        // Threshold 2: n1 applies a, b, c at t=2 and compacts all three; its last entry is (3, term 1), in the snapshot.
        var cluster = cluster(3, PATIENT.withSnapshotThreshold(2), List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, entries("a=1", "b=2", "c=3"), 3))),
                N3, List.of(new Planned(3, N1, new RaftMessage.RequestVote(2, 1, 1)),
                        new Planned(4, N1, new RaftMessage.RequestVote(3, 3, 1)))));
        cluster.network().runUntil(new SimTime(7), 1000);
        assertEquals(List.of(), cluster.subject().log());
        assertEquals(3L, cluster.subject().snapshotIndex());
        // A candidate whose log ends at 1 is behind the snapshot; one that ends at 3 is not.
        assertEquals(List.of("t=5 VoteReply[term=2, granted=false]", "t=6 VoteReply[term=3, granted=true]"),
                receivedOfKind(cluster, N3, "VoteReply"));
        // n1's own candidacy names the snapshot's last entry.
        cluster.network().runUntil(new SimTime(70), 1000);
        assertTrue(receivedOfKind(cluster, N2, "RequestVote").getFirst().endsWith(
                " RequestVote[term=4, lastLogIndex=3, lastLogTerm=1]"));
    }

    private void conflictsAfterTheSnapshotAreTruncatedThere() {
        // Threshold 2: n1 holds a snapshot at 2 and two uncommitted entries after it; a term-2 leader replaces them.
        var cluster = cluster(3, PATIENT.withSnapshotThreshold(2), List.of(), Map.of(
                N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, entries("a=1", "b=2", "c=3", "d=4"), 2))),
                N3, List.of(new Planned(3, N1, new RaftMessage.AppendEntries(2, 2, 1, List.of(new LogEntry(2, "x=9")), 2)))));
        cluster.network().runUntil(new SimTime(3), 1000);
        assertEquals(2L, cluster.subject().snapshotIndex());
        assertEquals(entries("c=3", "d=4"), cluster.subject().log());
        cluster.network().runUntil(new SimTime(6), 1000);
        assertEquals(List.of(new LogEntry(2, "x=9")), cluster.subject().log());
        assertEquals(3L, cluster.subject().lastIndex());
        assertEquals(List.of("t=5 AppendReply[term=2, success=true, matchIndex=3]"), cluster.peers().get(N3).received);
    }
}
