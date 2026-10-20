package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.MessageBody;
import chronos.network.NodeBehavior;
import chronos.network.NodeContext;
import chronos.network.SimulatedNetwork;
import chronos.network.Topology;
import java.util.ArrayList;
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
                new TestCase("RaftNodeTest.rejectsForeignBodiesNonMembersAndOutsiders", suite::rejectsForeignBodiesNonMembersAndOutsiders)
        );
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
        // n1 times out at t=3, n2's vote arrives at t=5 (2 of 3), n3 starts term 7 at t=9.
        var cluster = cluster(3, new RaftConfig(3, 3, 1), List.of(), Map.of(
                N2, List.of(new Planned(4, N1, new RaftMessage.VoteReply(1, true))),
                N3, List.of(new Planned(8, N1, new RaftMessage.RequestVote(7, 0, 0)))));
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
        assertTrue(cluster.peers().get(new NodeId(4)).received.contains(
                "t=8 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[], leaderCommit=0]"));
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
}
