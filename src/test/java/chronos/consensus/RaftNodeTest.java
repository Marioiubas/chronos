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
    private static final String NOOP_1 = new LogEntry(1, RaftNode.NOOP).toString();

    private record Note(String text) implements MessageBody {}

    /** A message a scripted peer sends at tick {@code at} (at >= 1). */
    private record Planned(long at, NodeId to, MessageBody body) {}

    /** Sends its plan via timers and records what it receives. */
    private static final class Peer implements NodeBehavior {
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

    private record Cluster(SimulatedNetwork network, RaftNode subject, Map<NodeId, Peer> peers) {}

    /** n1 is the RaftNode under test; n2..nN are scripted peers. All links have latency 1. */
    private static Cluster cluster(int size, List<NodeId> members, RaftConfig config, List<LogEntry> log,
            Map<NodeId, List<Planned>> plans) {
        var subject = new RaftNode(config, members, log);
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
                new TestCase("RaftNodeTest.halfOfAnEvenClusterCannotCommit", suite::halfOfAnEvenClusterCannotCommit)
        );
    }

    /** n1's observations of one kind, rendered with their time, in trace order. */
    private static List<String> observed(Cluster cluster, Class<? extends Observation> kind) {
        var notes = new ArrayList<String>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(SimTime time, NodeId node, Observation observation)
                    && node.equals(N1) && kind.isInstance(observation)) {
                notes.add("t=" + time.ticks() + " " + observation);
            }
        }
        return notes;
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
}
