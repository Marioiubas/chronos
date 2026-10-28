package chronos.consensus;

import chronos.consensus.RaftNodeTest.Cluster;
import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.Observation;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import chronos.testing.TestSupport.TestCase;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import static chronos.consensus.RaftNodeTest.cluster;
import static chronos.consensus.RaftNodeTest.observed;
import static chronos.consensus.RaftNodeTest.received;
import static chronos.consensus.RaftNodeTest.receivedOfKind;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0034: snapshots sent in chunks, and AppendEntries anchored at the snapshot for a follower one reply behind; one
 * real RaftNode (n1) against scripted peers, every link of latency 1, and clusters under faults.
 */
public final class SnapshotTransferTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final NodeId N5 = new NodeId(5);
    /** n1 times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);
    private static final List<NodeId> THREE = List.of(N1, N2, N3);
    /** The state of five commands and a no-op at index 6, of term 1: five records. */
    private static final Snapshot FIVE_KEYS = Snapshot.of(6, 1,
            Map.of("a", "1", "b", "2", "c", "3", "d", "4", "e", "5"), Map.of(), 6);
    private static final Snapshot SEVEN_KEYS = Snapshot.of(8, 1,
            Map.of("a", "1", "b", "2", "c", "3", "d", "4", "e", "5", "f", "6", "g", "7"), Map.of(), 8);

    public static List<TestCase> cases() {
        var suite = new SnapshotTransferTest();
        return List.of(
                new TestCase("SnapshotTransferTest.aLeaderSendsItsSnapshotInChunksOneAtATime",
                        suite::aLeaderSendsItsSnapshotInChunksOneAtATime),
                new TestCase("SnapshotTransferTest.aFollowerThatLostItsPartGetsTheFirstChunkAgain",
                        suite::aFollowerThatLostItsPartGetsTheFirstChunkAgain),
                new TestCase("SnapshotTransferTest.aChunkAnswerIsHearingForCheckQuorum", suite::aChunkAnswerIsHearingForCheckQuorum),
                new TestCase("SnapshotTransferTest.theMonitorComparesFinalStates", suite::theMonitorComparesFinalStates),
                new TestCase("SnapshotTransferTest.aFollowerAppendsChunksInOrderAndInstallsWithTheLast",
                        suite::aFollowerAppendsChunksInOrderAndInstallsWithTheLast),
                new TestCase("SnapshotTransferTest.aFirstChunkOfAnotherSnapshotReplacesThePartAndACrashLosesIt",
                        suite::aFirstChunkOfAnotherSnapshotReplacesThePartAndACrashLosesIt),
                new TestCase("SnapshotTransferTest.aChunkOfACommittedSnapshotIsAnsweredAtOnce",
                        suite::aChunkOfACommittedSnapshotIsAnsweredAtOnce),
                new TestCase("SnapshotTransferTest.aTransferKeepsItsSnapshotOnceThePeerHoldsPartOfIt",
                        suite::aTransferKeepsItsSnapshotOnceThePeerHoldsPartOfIt),
                new TestCase("SnapshotTransferTest.aLearnersChunksAreProgressForItsAddition",
                        suite::aLearnersChunksAreProgressForItsAddition),
                new TestCase("SnapshotTransferTest.aJointChangeWaitsOnItsSlowestLearnersChunks",
                        suite::aJointChangeWaitsOnItsSlowestLearnersChunks),
                new TestCase("SnapshotTransferTest.aFollowerOneReplyBehindGetsEntriesAnchoredAtTheSnapshot",
                        suite::aFollowerOneReplyBehindGetsEntriesAnchoredAtTheSnapshot),
                new TestCase("SnapshotTransferTest.chunksAnchorsAndBandwidthStaySafeUnderFaults",
                        suite::chunksAnchorsAndBandwidthStaySafeUnderFaults),
                new TestCase("SnapshotTransferTest.aChunkOfTheSameIndexButAnotherTermIsAnotherSnapshot",
                        suite::aChunkOfTheSameIndexButAnotherTermIsAnotherSnapshot),
                new TestCase("SnapshotTransferTest.aChunkAnswerReopensTheAnchorsWindow", suite::aChunkAnswerReopensTheAnchorsWindow),
                new TestCase("SnapshotTransferTest.aNewLeadershipStartsItsTransfersFromTheFirstRecord",
                        suite::aNewLeadershipStartsItsTransfersFromTheFirstRecord),
                new TestCase("SnapshotTransferTest.aLearnerThatKeepsLosingItsPartIsAbortedOnTime",
                        suite::aLearnerThatKeepsLosingItsPartIsAbortedOnTime),
                new TestCase("SnapshotTransferTest.anAdditionWhoseLearnerKeepsCrashingEnds",
                        suite::anAdditionWhoseLearnerKeepsCrashingEnds),
                new TestCase("SnapshotTransferTest.aChunkAnswerOfAnEarlierTermIsNotHearing",
                        suite::aChunkAnswerOfAnEarlierTermIsNotHearing),
                new TestCase("SnapshotTransferTest.anAutomaticTransferMayChooseAMemberInTheMiddleOfAChunkedInstall",
                        suite::anAutomaticTransferMayChooseAMemberInTheMiddleOfAChunkedInstall),
                new TestCase("SnapshotTransferTest.aLearnersProgressCountsAfreshOnceItsMatchIndexGrows",
                        suite::aLearnersProgressCountsAfreshOnceItsMatchIndexGrows),
                new TestCase("SnapshotTransferTest.aServerRemovedAndAddedAgainIsSentTheSnapshot",
                        suite::aServerRemovedAndAddedAgainIsSentTheSnapshot),
                new TestCase("SnapshotTransferTest.anAbortedLearnerAddedAgainStartsItsProgressAfresh",
                        suite::anAbortedLearnerAddedAgainStartsItsProgressAfresh),
                new TestCase("SnapshotTransferTest.aNewLeadershipForgetsTheRecordsPeersHeld",
                        suite::aNewLeadershipForgetsTheRecordsPeersHeld)
        );
    }

    private static List<LogEntry> entries(String... commands) {
        var log = new ArrayList<LogEntry>();
        for (String command : commands) {
            log.add(new LogEntry(1, command));
        }
        return log;
    }

    private static void run(Cluster cluster, long until) {
        cluster.network().runUntil(new SimTime(until), 10_000);
    }

    private static String chunk(Snapshot snapshot, int from, int to, boolean done) {
        return new RaftMessage.InstallSnapshot(1, snapshot.slice(from, to), from, done).toString();
    }

    /**
     * n1 holds a=1 to e=5 (term 1) and leads term 1 from t=7 (n2's vote at t=6), appending its no-op at 6; n2's
     * acknowledgement at t=8 commits it at t=9, and with a threshold of 1 n1 compacts at 6 then: five records.
     */
    private static Cluster leader(RaftConfig config, List<Planned> n3) {
        var subject = new RaftNode(config, THREE, entries("a=1", "b=2", "c=3", "d=4", "e=5"));
        return cluster(3, subject, Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(8, N1, new RaftMessage.AppendReply(1, true, 6))),
                N3, n3));
    }

    private void aLeaderSendsItsSnapshotInChunksOneAtATime() {
        var cluster = leader(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2), List.of(
                new Planned(12, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                new Planned(16, N1, new RaftMessage.SnapshotReply(1, 6, 4)),
                new Planned(18, N1, new RaftMessage.AppendReply(1, true, 6))));
        run(cluster, 24);
        assertEquals(List.of("t=9 SnapshotTaken[index=6, term=1]"), observed(cluster, SnapshotTaken.class));
        // The heartbeat at t=11 starts the transfer with records 0-1; n3's reply at t=13 brings records 2-3 at once,
        // the heartbeat at t=15 the same again, the reply at t=17 the last record, and the heartbeat at t=19, before
        // n3's acknowledgement arrives in the same tick (scheduled later), the last again. Then entries.
        assertEquals(List.of(
                "t=12 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=14 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=16 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=18 " + chunk(FIVE_KEYS, 4, 5, true),
                "t=20 " + chunk(FIVE_KEYS, 4, 5, true)), receivedOfKind(cluster, N3, "InstallSnapshot"));
        assertEquals("InstallSnapshot[term=1, snapshot=Snapshot[index=6, term=1, values={a=1, b=2}, sessions={}, "
                + "executed=6], offset=0, done=false]", chunk(FIVE_KEYS, 0, 2, false));
        assertTrue(received(cluster, N3).contains(
                "t=24 AppendEntries[term=1, prevLogIndex=6, prevLogTerm=1, entries=[], leaderCommit=6]"));
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
    }

    private void aFollowerThatLostItsPartGetsTheFirstChunkAgain() {
        // As in the first test, n3 answers records 0-1 at t=12, so records 2-3 go at t=13. Its answer at t=14 says it
        // holds none (it lost the part): at t=15 the heartbeat, first, still sends records 2-3, then the answer sends
        // records 0-1. An answer about another snapshot (index 5) at t=16 changes nothing: the next chunk is the
        // heartbeat's of t=19, records 0-1 again.
        var cluster = leader(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2), List.of(
                new Planned(12, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                new Planned(14, N1, new RaftMessage.SnapshotReply(1, 6, 0)),
                new Planned(16, N1, new RaftMessage.SnapshotReply(1, 5, 4))));
        run(cluster, 21);
        assertEquals(List.of(
                "t=12 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=14 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=16 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=16 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=20 " + chunk(FIVE_KEYS, 0, 2, false)), receivedOfKind(cluster, N3, "InstallSnapshot"));
    }

    private void aChunkAnswerIsHearingForCheckQuorum() {
        // With CheckQuorum every 6 ticks from t=7: at t=13 n1 heard n2 (t=9); at t=19 only n3's answers to chunks
        // (t=13, t=17), which keep it leading, as an AppendReply would; at t=25 n3's acknowledgement of t=19.
        var cluster = leader(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2).withCheckQuorum(true), List.of(
                new Planned(12, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                new Planned(16, N1, new RaftMessage.SnapshotReply(1, 6, 4)),
                new Planned(18, N1, new RaftMessage.AppendReply(1, true, 6))));
        run(cluster, 26);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        // Without n3's answers, the check of t=19 finds no majority.
        var silent = leader(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2).withCheckQuorum(true), List.of());
        run(silent, 20);
        assertEquals(Role.FOLLOWER, silent.subject().state().role());
        // An answer that moves no offset is hearing too (the build audit's BA2): n3 says twice that it holds nothing
        // (t=13, t=17), which changes no transfer, but it shows n3 took n1's term, so the check of t=19 keeps n1.
        var noNews = leader(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2).withCheckQuorum(true), List.of(
                new Planned(12, N1, new RaftMessage.SnapshotReply(1, 6, 0)),
                new Planned(16, N1, new RaftMessage.SnapshotReply(1, 6, 0))));
        run(noNews, 20);
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), noNews.subject().state());
    }

    private void theMonitorComparesFinalStates() {
        // An impossible start: n3 holds x=2 where the others hold x=1, all at index 1 of term 1. Whoever leads, its
        // no-op at 2 passes every consistency check, so the servers apply different states through the same index.
        var logs = Map.of(N1, List.of(new LogEntry(1, "x=1")), N2, List.of(new LogEntry(1, "x=1")),
                N3, List.of(new LogEntry(1, "x=2")));
        var cluster = new RaftCluster(Topology.fullMesh(3, 1), new RaftConfig(10, 20, 3), NetworkConditions.FIXED, logs);
        cluster.network().runUntil(new SimTime(80), 10_000);
        assertTrue(cluster.violations().stream().anyMatch(violation -> violation.contains(" but holds the state ")));
    }

    /** A scripted leader n2 of term 1 sends n1 these chunks of {@code snapshot}, one every other tick from t=1. */
    private static Cluster follower(RaftNode subject, List<Planned> leader) {
        return cluster(3, subject, Map.of(N2, leader));
    }

    private static Planned send(long at, Snapshot snapshot, int from, int to, boolean done) {
        return new Planned(at, N1, new RaftMessage.InstallSnapshot(1, snapshot.slice(from, to), from, done));
    }

    private void aFollowerAppendsChunksInOrderAndInstallsWithTheLast() {
        var cluster = follower(new RaftNode(PROMPT, THREE), List.of(
                send(1, FIVE_KEYS, 0, 2, false),
                send(3, FIVE_KEYS, 4, 5, true),   // beyond a gap: nothing appended
                send(5, FIVE_KEYS, 2, 4, false),
                send(7, FIVE_KEYS, 0, 2, false),  // already held: nothing appended, the part kept
                send(9, FIVE_KEYS, 4, 5, true)));
        run(cluster, 12);
        assertEquals(List.of(
                "t=3 SnapshotReply[term=1, index=6, received=2]",
                "t=5 SnapshotReply[term=1, index=6, received=2]",
                "t=7 SnapshotReply[term=1, index=6, received=4]",
                "t=9 SnapshotReply[term=1, index=6, received=4]",
                "t=11 AppendReply[term=1, success=true, matchIndex=6]"), received(cluster, N2));
        assertEquals(List.of("t=10 SnapshotInstalled[index=6, term=1]"), observed(cluster, SnapshotInstalled.class));
        assertEquals(FIVE_KEYS, cluster.subject().snapshot().orElseThrow());
        assertEquals(FIVE_KEYS.values(), cluster.subject().values());
        assertEquals(6L, cluster.subject().commitIndex());
        // Every chunk is leader contact: n1, which times out 6 ticks after a reset, never stands.
        for (String state : observed(cluster, RaftState.class)) {
            assertFalse(state.contains("CANDIDATE"));
        }
        assertEquals(new RaftState(1, Role.FOLLOWER, null, N2), cluster.subject().state());
    }

    private void aFirstChunkOfAnotherSnapshotReplacesThePartAndACrashLosesIt() {
        var cluster = follower(new RaftNode(PROMPT, THREE), List.of(
                send(1, FIVE_KEYS, 0, 2, false),
                send(3, SEVEN_KEYS, 0, 2, false),  // another snapshot's first chunk replaces the part
                send(5, FIVE_KEYS, 2, 4, false),   // a later chunk of the first: not held, so received 0
                send(9, SEVEN_KEYS, 2, 4, false))); // after the crash: the part is lost
        cluster.network().scheduleCrash(new SimTime(7), N1);
        cluster.network().scheduleRecover(new SimTime(8), N1);
        run(cluster, 12);
        assertEquals(List.of(
                "t=3 SnapshotReply[term=1, index=6, received=2]",
                "t=5 SnapshotReply[term=1, index=8, received=2]",
                "t=7 SnapshotReply[term=1, index=6, received=0]",
                "t=11 SnapshotReply[term=1, index=8, received=0]"), received(cluster, N2));
        assertTrue(cluster.subject().snapshot().isEmpty());
        assertEquals(List.of(), observed(cluster, SnapshotInstalled.class));
    }

    private void aChunkOfACommittedSnapshotIsAnsweredAtOnce() {
        // n1 commits index 6 through entries first; a chunk of a snapshot at 6 is then covered (ADR-0020's rule).
        var cluster = follower(new RaftNode(PROMPT, THREE), List.of(
                new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                        entries("a=1", "b=2", "c=3", "d=4", "e=5", RaftNode.NOOP), 6)),
                send(3, FIVE_KEYS, 0, 2, false)));
        run(cluster, 6);
        assertEquals(List.of(
                "t=3 AppendReply[term=1, success=true, matchIndex=6]",
                "t=5 AppendReply[term=1, success=true, matchIndex=6]"), received(cluster, N2));
        assertTrue(cluster.subject().snapshot().isEmpty());
        assertEquals(6, cluster.subject().log().size());
    }

    private void aTransferKeepsItsSnapshotOnceThePeerHoldsPartOfIt() {
        // As in the first test, but n1 is handed f=6 at t=12 (index 7), which n2 acknowledges at t=13: n1 commits and
        // compacts at 7 at t=14, while n3 holds two records of the snapshot at 6. The transfer keeps that snapshot;
        // once n3 has it all and its next index (7) is the new snapshot's, a transfer of 7 starts from record 0.
        var subject = new RaftNode(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2), THREE,
                entries("a=1", "b=2", "c=3", "d=4", "e=5"));
        var cluster = cluster(3, subject, Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(8, N1, new RaftMessage.AppendReply(1, true, 6)),
                        new Planned(13, N1, new RaftMessage.AppendReply(1, true, 7))),
                N3, List.of(new Planned(12, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                        new Planned(16, N1, new RaftMessage.SnapshotReply(1, 6, 4)),
                        new Planned(18, N1, new RaftMessage.AppendReply(1, true, 6)))));
        cluster.network().scheduleInput(new SimTime(12), N1, new ClientCommand("f=6"));
        run(cluster, 24);
        assertEquals(List.of("t=9 SnapshotTaken[index=6, term=1]", "t=14 SnapshotTaken[index=7, term=1]"),
                observed(cluster, SnapshotTaken.class));
        var seven = Snapshot.of(7, 1, Map.of("a", "1", "b", "2", "c", "3", "d", "4", "e", "5", "f", "6"), Map.of(), 7);
        // t=12: the new entry's broadcast repeats records 0-1 (n3 holds nothing yet, and the snapshot is still 6).
        assertEquals(List.of(
                "t=12 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=13 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=14 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=16 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=18 " + chunk(FIVE_KEYS, 4, 5, true),
                "t=20 " + chunk(FIVE_KEYS, 4, 5, true),
                "t=20 " + chunk(seven, 0, 2, false),
                "t=24 " + chunk(seven, 0, 2, false)), receivedOfKind(cluster, N3, "InstallSnapshot"));
    }

    /**
     * n1 to n3 are members and n4 a spare; n1 leads from t=7 and compacts at 6 at t=9, as in {@link #leader}; n4
     * sends what {@code n4} plans.
     */
    private static Cluster withSpare(RaftConfig config, List<Planned> n4) {
        return withSpare(config, List.of(), n4);
    }

    /** As {@link #withSpare(RaftConfig, List)}, with {@code n2More} planned for n2 after its vote and acknowledgement. */
    private static Cluster withSpare(RaftConfig config, List<Planned> n2More, List<Planned> n4) {
        var subject = new RaftNode(config, List.of(N1, N2, N3, N4), Membership.of(THREE),
                entries("a=1", "b=2", "c=3", "d=4", "e=5"));
        var n2 = new ArrayList<Planned>(List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                new Planned(8, N1, new RaftMessage.AppendReply(1, true, 6))));
        n2.addAll(n2More);
        return cluster(4, subject, Map.of(N2, n2, N4, n4));
    }

    private void aLearnersChunksAreProgressForItsAddition() {
        // AddServer(n4) at t=10 starts the catch-up (its timer due at t=16, the minimum election timeout later) with
        // the snapshot's first chunk. n4 stores two records by t=14 and four by t=19: each reply restarts the timer, so
        // the addition is not aborted at t=16, and once n4 holds the snapshot the next round is ready at once.
        var cluster = withSpare(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2), List.of(
                new Planned(14, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                new Planned(19, N1, new RaftMessage.SnapshotReply(1, 6, 4)),
                new Planned(24, N1, new RaftMessage.AppendReply(1, true, 6))));
        cluster.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        run(cluster, 26);
        assertEquals(List.of(), observed(cluster, MembershipChangeAborted.class));
        assertEquals(List.of("t=25 EntryAppended[index=7, term=1, command=config, membership=n1,n2,n3,n4]"),
                observed(cluster, EntryAppended.class).stream().filter(note -> note.contains("config")).toList());
        // Records 0-1 at t=11 (the change's start) and t=12 (the heartbeat of t=11); at t=15 the heartbeat comes
        // before n4's reply in the same tick, so records 0-1 again, then 2-3; likewise at t=19 and t=20.
        assertEquals(List.of(
                "t=11 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=12 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=16 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=16 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=20 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=21 " + chunk(FIVE_KEYS, 4, 5, true),
                "t=24 " + chunk(FIVE_KEYS, 4, 5, true)), receivedOfKind(cluster, N4, "InstallSnapshot"));
    }

    private void aJointChangeWaitsOnItsSlowestLearnersChunks() {
        // As above, but a joint change to n1-n5 at t=10 makes n4 and n5 learners. n4 stores chunks, n5 never answers:
        // the slowest learner makes no progress, so the timer set at t=10 aborts the change at t=16 (ADR-0032).
        var subject = new RaftNode(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2), List.of(N1, N2, N3, N4, N5),
                Membership.of(THREE), entries("a=1", "b=2", "c=3", "d=4", "e=5"));
        var cluster = cluster(5, subject, Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(8, N1, new RaftMessage.AppendReply(1, true, 6))),
                N4, List.of(new Planned(12, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                        new Planned(14, N1, new RaftMessage.SnapshotReply(1, 6, 4)))));
        cluster.network().scheduleInput(new SimTime(10), N1,
                new JointChange(Membership.of(List.of(N1, N2, N3, N4, N5))));
        run(cluster, 18);
        assertEquals(1, observed(cluster, MembershipChangeAborted.class).size());
        assertTrue(observed(cluster, MembershipChangeAborted.class).getFirst().startsWith("t=16 "));
        // The slowest learner's own chunks count, whatever the others hold (the build audit's BA1): n4 acknowledges the
        // whole log at once (t=12; match 6, so n5, at 0, is the slowest learner), while n5 holds two records at t=15
        // and four at t=20. Each answer restarts the timer (for t=21, then t=26); n5's acknowledgement (t=25) ends
        // round 1 late (15 ticks), and round 2, with the same target, at once: C_old,new is appended at 7 at t=25.
        // Counting n4's records (none, since its match grew) among the slowest would abort the change at t=16.
        var joint = cluster(5, new RaftNode(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2),
                List.of(N1, N2, N3, N4, N5), Membership.of(THREE), entries("a=1", "b=2", "c=3", "d=4", "e=5")), Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(8, N1, new RaftMessage.AppendReply(1, true, 6))),
                N4, List.of(new Planned(11, N1, new RaftMessage.AppendReply(1, true, 6))),
                N5, List.of(new Planned(14, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                        new Planned(19, N1, new RaftMessage.SnapshotReply(1, 6, 4)),
                        new Planned(24, N1, new RaftMessage.AppendReply(1, true, 6)))));
        joint.network().scheduleInput(new SimTime(10), N1, new JointChange(Membership.of(List.of(N1, N2, N3, N4, N5))));
        run(joint, 26);
        assertEquals(List.of(), observed(joint, MembershipChangeAborted.class));
        assertEquals(List.of("t=25 index=7"), observed(joint, EntryAppended.class).stream()
                .filter(note -> note.contains("command=config"))
                .map(note -> note.substring(0, note.indexOf(' ')) + " " + note.substring(note.indexOf("index="),
                        note.indexOf(','))).toList());
    }

    private void aFollowerOneReplyBehindGetsEntriesAnchoredAtTheSnapshot() {
        RaftConfig anchoring = PROMPT.withSnapshotThreshold(1).withSnapshotAnchor(true);
        String whole = new RaftMessage.InstallSnapshot(1, FIVE_KEYS).toString();
        // n1 sent n3 the no-op at 6 at t=7, and leads from t=7, so n3 counts as heard from until t=13. At the
        // heartbeat of t=11 its next index (6) is the snapshot's: an AppendEntries anchored at 6 instead of the
        // snapshot. By the heartbeat of t=15, n3 has been silent for 8 ticks: the snapshot.
        var silent = leader(anchoring, List.of());
        run(silent, 17);
        assertEquals(List.of(
                "t=7 RequestVote[term=1, lastLogIndex=5, lastLogTerm=1]",
                "t=8 AppendEntries[term=1, prevLogIndex=5, prevLogTerm=1, entries=[LogEntry[term=1, command=noop]], "
                        + "leaderCommit=0]",
                "t=12 AppendEntries[term=1, prevLogIndex=6, prevLogTerm=1, entries=[], leaderCommit=6]",
                "t=16 " + whole), received(silent, N3));
        // A refusal shows n3 lacks what n1 sent it: the snapshot goes at once, and again with the next heartbeat.
        var refusing = leader(anchoring, List.of(new Planned(12, N1, new RaftMessage.AppendReply(1, false, 0))));
        run(refusing, 17);
        assertEquals(List.of(
                "t=7 RequestVote[term=1, lastLogIndex=5, lastLogTerm=1]",
                "t=8 AppendEntries[term=1, prevLogIndex=5, prevLogTerm=1, entries=[LogEntry[term=1, command=noop]], "
                        + "leaderCommit=0]",
                "t=12 AppendEntries[term=1, prevLogIndex=6, prevLogTerm=1, entries=[], leaderCommit=6]",
                "t=14 " + whole, "t=16 " + whole), received(refusing, N3));
        // Without the anchor, the heartbeat of t=11 already sends the snapshot.
        var plain = leader(PROMPT.withSnapshotThreshold(1), List.of());
        run(plain, 13);
        assertEquals(List.of("t=12 " + whole), receivedOfKind(plain, N3, "InstallSnapshot"));
    }

    private void chunksAnchorsAndBandwidthStaySafeUnderFaults() {
        // Five servers and a writer (x1=1 ... x30=30, a key per write, every 10 ticks from t=40, exactly once,
        // timeout 20), latency 2. The follower after the leader at t=60 crashes for 60 ticks; at t=125, while it catches
        // up, the leader is asked for an automatic transfer (ADR-0033); on even seeds the leader is cut off alone at
        // t=200 for 30. Every PreVote/CheckQuorum configuration, thresholds 2 and 5, chunks of 2, the anchor on and off,
        // bandwidth 2, jitter 0-1, loss 0 or 100: no violation, final states included; every loss-free run converges.
        int runs = 0;
        int chunked = 0;
        for (RaftConfig base : List.of(new RaftConfig(20, 40, 8), new RaftConfig(20, 40, 8).withPreVote(true),
                new RaftConfig(20, 40, 8).withCheckQuorum(true),
                new RaftConfig(20, 40, 8).withPreVote(true).withCheckQuorum(true))) {
            for (int threshold : List.of(2, 5)) {
                for (boolean anchor : List.of(false, true)) {
                    for (long seed = 1; seed <= 4; seed++) {
                        RaftConfig config = base.withSnapshotThreshold(threshold).withSnapshotChunk(2)
                                .withSnapshotAnchor(anchor);
                        var conditions = new NetworkConditions(seed, seed % 2, seed % 3 == 0 ? 100 : 0, 0, 2);
                        RaftCluster cluster = faultyRun(config, conditions, seed);
                        assertEquals(List.of(), cluster.violations());
                        if (conditions.lossPerMille() == 0) {
                            assertTrue(cluster.converged());
                        }
                        for (TraceEvent event : cluster.network().trace()) {
                            if (event instanceof TraceEvent.Sent(SimTime time, chronos.network.Message message)
                                    && message.body() instanceof RaftMessage.InstallSnapshot install && !install.done()) {
                                chunked++;
                            }
                        }
                        runs++;
                    }
                }
            }
        }
        assertEquals(64, runs);
        assertTrue(chunked > 0);
    }

    private static RaftCluster faultyRun(RaftConfig config, NetworkConditions conditions, long seed) {
        var servers = List.of(N1, N2, N3, N4, N5);
        NodeId writer = new NodeId(6);
        var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), config, conditions,
                Map.of(writer, new RaftClient(servers, List.of(), RaftClient.Mode.EXACTLY_ONCE, 40, 20)));
        var network = cluster.network();
        for (int write = 1; write <= 30; write++) {
            network.scheduleInput(new SimTime(30 + 10L * write), writer, new ClientCommand("x" + write + "=" + write));
        }
        network.runUntil(new SimTime(60), 100_000);
        NodeId leader = cluster.currentLeader().orElse(N1);
        NodeId crashed = servers.get((servers.indexOf(leader) + 1) % servers.size());
        network.scheduleCrash(new SimTime(60), crashed);
        network.scheduleRecover(new SimTime(120), crashed);
        network.runUntil(new SimTime(124), 100_000);
        network.scheduleInput(new SimTime(125), cluster.currentLeader().orElse(N1), new AutoTransfer());
        if (seed % 2 == 0) {
            network.runUntil(new SimTime(200), 100_000);
            NodeId cut = cluster.currentLeader().orElse(N1);
            network.schedulePartition(new SimTime(200), List.of(cut));
            network.scheduleHeal(new SimTime(230));
        }
        network.runUntil(new SimTime(600), 200_000);
        return cluster;
    }

    private void aChunkOfTheSameIndexButAnotherTermIsAnotherSnapshot() {
        // Two snapshots at index 6 of terms 1 and 2 cannot both be committed, so this pins the rule rather than a path a
        // run can take: a part belongs to the same snapshot only with the same index and term. A scripted leader n2 of
        // term 2 sends n1 records 0-1 of the first (t=1), records 0-1 of the second (t=3: another snapshot's first chunk
        // replaces the part), and records 2-3 of the second (t=5: appended).
        Snapshot second = Snapshot.of(6, 2, FIVE_KEYS.values(), Map.of(), 6);
        var cluster = follower(new RaftNode(PROMPT, THREE), List.of(
                new Planned(1, N1, new RaftMessage.InstallSnapshot(2, FIVE_KEYS.slice(0, 2), 0, false)),
                new Planned(3, N1, new RaftMessage.InstallSnapshot(2, second.slice(0, 2), 0, false)),
                new Planned(5, N1, new RaftMessage.InstallSnapshot(2, second.slice(2, 4), 2, false))));
        run(cluster, 8);
        assertEquals(List.of(
                "t=3 SnapshotReply[term=2, index=6, received=2]",
                "t=5 SnapshotReply[term=2, index=6, received=2]",
                "t=7 SnapshotReply[term=2, index=6, received=4]"), received(cluster, N2));
    }

    private void aChunkAnswerReopensTheAnchorsWindow() {
        // The anchor with chunks of 2. As in the anchor test, the heartbeat of t=11 is anchored at 6 and that of t=15
        // is the snapshot's first chunk (n3 silent for 8 ticks). n3's answer to it (sent t=16, holding 2 records) is
        // hearing from it (ADR-0034 item 7): at t=17 n3 qualifies again, so instead of records 2-3 n1 sends an
        // AppendEntries anchored at 6, and again with the heartbeat of t=19.
        var cluster = leader(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2).withSnapshotAnchor(true),
                List.of(new Planned(16, N1, new RaftMessage.SnapshotReply(1, 6, 2))));
        run(cluster, 21);
        String anchored = "AppendEntries[term=1, prevLogIndex=6, prevLogTerm=1, entries=[], leaderCommit=6]";
        assertEquals(List.of(
                "t=7 RequestVote[term=1, lastLogIndex=5, lastLogTerm=1]",
                "t=8 AppendEntries[term=1, prevLogIndex=5, prevLogTerm=1, entries=[LogEntry[term=1, command=noop]], "
                        + "leaderCommit=0]",
                "t=12 " + anchored,
                "t=16 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=18 " + anchored,
                "t=20 " + anchored), received(cluster, N3));
    }

    private void aNewLeadershipStartsItsTransfersFromTheFirstRecord() {
        // Chunks of 2, as in the first test: n3 holds two records at t=12, so records 2-3 go at t=13 and again with the
        // heartbeat of t=15. n2's AppendEntries of term 2 (sent t=14) makes n1 a follower at t=15 (after that
        // heartbeat, scheduled earlier); with no more contact n1 stands at t=21 for term 3, n2's vote (sent t=22)
        // elects it at t=23, and its no-op's broadcast (next index 7) meets n3's refusal (sent t=24): next index 6, the
        // snapshot. A new leadership starts every transfer from record 0 (ADR-0034), so records 0-1, of term 3, at
        // t=25.
        var subject = new RaftNode(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2), THREE,
                entries("a=1", "b=2", "c=3", "d=4", "e=5"));
        var cluster = cluster(3, subject, Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(8, N1, new RaftMessage.AppendReply(1, true, 6)),
                        new Planned(14, N1, new RaftMessage.AppendEntries(2, 6, 1, List.of(), 6)),
                        new Planned(22, N1, new RaftMessage.VoteReply(3, true))),
                N3, List.of(new Planned(12, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                        new Planned(24, N1, new RaftMessage.AppendReply(3, false, 0)))));
        run(cluster, 27);
        assertEquals(new RaftState(3, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(List.of(
                "t=12 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=14 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=16 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=26 " + new RaftMessage.InstallSnapshot(3, FIVE_KEYS.slice(0, 2), 0, false)),
                receivedOfKind(cluster, N3, "InstallSnapshot"));
    }

    private void aLearnerThatKeepsLosingItsPartIsAbortedOnTime() {
        // The plan audit's case (its m2): n4 answers every 2 ticks from t=14 that it holds two records, then none (it
        // lost its part), then two again, and so on. AddServer(n4) at t=10 sets the catch-up timer for t=16. n4's first
        // answer (sent t=14) raises its high-water mark from 0 to 2: progress, so the timer restarts at t=15 for t=21.
        // Its later answers move the transfer's offset between 0 and 2 but never past the mark, so nothing restarts the
        // timer again, and it aborts the addition at t=21 (scheduled at t=15, before n4's answer sent at t=20 arrives
        // in that tick). Counting each regain as progress, the addition would stay pending for ever.
        var plan = new ArrayList<Planned>();
        for (long tick = 14; tick <= 40; tick += 2) {
            plan.add(new Planned(tick, N1, new RaftMessage.SnapshotReply(1, 6, (tick - 14) % 4 == 0 ? 2 : 0)));
        }
        var cluster = withSpare(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2), plan);
        cluster.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        run(cluster, 40);
        assertEquals(List.of("t=21 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=TIMEOUT]"),
                observed(cluster, MembershipChangeAborted.class));
        assertEquals(new RaftState(1, Role.LEADER, N1, N1), cluster.subject().state());
        // The transfer still followed every answer: records 2-3 after each "two", records 0-1 after each "none".
        assertEquals(List.of(
                "t=11 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=12 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=16 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=16 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=18 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=20 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=20 " + chunk(FIVE_KEYS, 2, 4, false)), receivedOfKind(cluster, N4, "InstallSnapshot"));
    }

    private void anAdditionWhoseLearnerKeepsCrashingEnds() {
        // The plan audit's real cluster (its m2): n1-n3 members and n4 a spare, a writer n5 with a key per write every
        // 5 ticks from t=40 (60 writes), a threshold of 1, so the snapshot grows to about 60 records, sent in chunks of
        // 4. AddServer(n4) at t=400 while n4 is down for one tick every 40 ticks from t=403: each crash loses its part,
        // and a transfer of the whole snapshot takes longer than 40 ticks. Without the high-water mark every regained
        // chunk restarted the catch-up timer, and at t=1200 the addition was neither committed nor aborted. With it: n4's
        // answer that it holds 40 records of the snapshot at 46 arrives at t=443 (the leader is n3) and restarts the
        // timer for t=463 (the minimum election timeout is 20); the crash at t=443 loses that part, and n4 then holds 4,
        // 8, and 12 records of the newer snapshots at 51 and 52, never past 40. Nothing restarts the timer, which aborts
        // the addition at t=463, before n4's answers that arrive in that tick.
        var config = new RaftConfig(20, 40, 8).withSnapshotThreshold(1).withSnapshotChunk(4);
        NodeId writer = new NodeId(5);
        var servers = List.of(N1, N2, N3, N4);
        var cluster = RaftCluster.withSpares(Topology.fullMesh(5, 2), config, new NetworkConditions(1, 0, 0),
                Map.of(writer, new RaftClient(servers, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 20))),
                List.of(N4));
        var network = cluster.network();
        for (int write = 0; write < 60; write++) {
            network.scheduleInput(new SimTime(40 + 5L * write), writer,
                    new ClientCommand(String.format(java.util.Locale.ROOT, "k%03d=%d", write, write)));
        }
        for (long tick = 403; tick < 1200; tick += 40) {
            network.scheduleCrash(new SimTime(tick), N4);
            network.scheduleRecover(new SimTime(tick + 1), N4);
        }
        network.runUntil(new SimTime(399), 1_000_000);
        NodeId leader = cluster.currentLeader().orElseThrow();
        network.scheduleInput(new SimTime(400), leader, new AddServer(N4));
        network.runUntil(new SimTime(1200), 4_000_000);
        var outcomes = new ArrayList<String>();
        for (var event : network.trace()) {
            if (event instanceof TraceEvent.Observed(SimTime time, NodeId node, Observation observation)
                    && (observation instanceof MembershipChangeAborted
                            || observation instanceof MembershipChangeCommitted)) {
                outcomes.add("t=" + time.ticks() + " " + observation.getClass().getSimpleName());
            }
        }
        assertEquals(List.of("t=463 MembershipChangeAborted"), outcomes);
        assertEquals(List.of(), cluster.violations());
    }

    private void aChunkAnswerOfAnEarlierTermIsNotHearing() {
        // The plan audit's mutant X4: n1 stands for term 1 at t=6 and, with no vote, for term 2 at t=12; n2's vote
        // (sent t=12) elects it at t=13. n3 then answers only with SnapshotReplies of term 1 (sent t=14 and t=16), as to
        // chunks of an earlier leadership delivered late. They are not hearing from n3 in term 2. With CheckQuorum (its
        // timer started at t=13), the check of t=19 finds only n1 and steps it down.
        List<Planned> lateAnswers = List.of(new Planned(14, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                new Planned(16, N1, new RaftMessage.SnapshotReply(1, 6, 4)));
        var checking = cluster(3, new RaftNode(PROMPT.withCheckQuorum(true), THREE), Map.of(
                N2, List.of(new Planned(12, N1, new RaftMessage.VoteReply(2, true))), N3, lateAnswers));
        run(checking, 18);
        assertEquals(new RaftState(2, Role.LEADER, N1, N1), checking.subject().state());
        run(checking, 20);
        assertEquals(new RaftState(2, Role.FOLLOWER, N1, null), checking.subject().state());
        // Without CheckQuorum, an automatic transfer at t=20 finds nobody heard from within 6 ticks: n2 never answered
        // since the election (t=13, 7 ticks before), and n3's answers are of term 1.
        var choosing = cluster(3, new RaftNode(PROMPT, THREE), Map.of(
                N2, List.of(new Planned(12, N1, new RaftMessage.VoteReply(2, true))), N3, lateAnswers));
        choosing.network().scheduleInput(new SimTime(20), N1, new AutoTransfer());
        run(choosing, 21);
        assertEquals(List.of("t=20 AutoTransferRejected[reason=NO_TARGET]"), observed(choosing, AutoTransferRejected.class));
    }

    private void anAutomaticTransferMayChooseAMemberInTheMiddleOfAChunkedInstall() {
        // ADR-0034 item 7 and its limit: n1 leads from t=7 and compacts at 6 at t=9; n2 then falls silent (its last
        // answer arrived at t=9), while n3 answers the chunks (t=13: two records, t=17: four). At t=18 an automatic
        // transfer finds n2 silent for 9 ticks and n3 heard 1 tick ago: n3, holding part of the snapshot and none of
        // the log, is chosen. The transfer sends it the last chunk at once (received t=19), and n1 takes no command
        // meanwhile.
        RaftConfig chunks = PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2);
        List<Planned> answers = List.of(new Planned(12, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                new Planned(16, N1, new RaftMessage.SnapshotReply(1, 6, 4)));
        var completing = new ArrayList<>(answers);
        completing.add(new Planned(19, N1, new RaftMessage.AppendReply(1, true, 6)));
        var cluster = leader(chunks, completing);
        cluster.network().scheduleInput(new SimTime(18), N1, new AutoTransfer());
        cluster.network().scheduleInput(new SimTime(19), N1, new ClientCommand("f=6"));
        run(cluster, 22);
        assertEquals(List.of("t=18 TransferStarted[term=1, target=n3]"), observed(cluster, TransferStarted.class));
        assertEquals(List.of("t=19 CommandRejected[command=f=6, leaderHint=n3]"), observed(cluster, CommandRejected.class));
        // Chunks as in the first test until t=18; then the transfer's own send (t=19) and the heartbeat of t=19 (t=20).
        // n3's acknowledgement of the snapshot (sent t=19) shows it caught up at t=20: TimeoutNow, received at t=21.
        assertEquals(List.of(
                "t=12 " + chunk(FIVE_KEYS, 0, 2, false),
                "t=14 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=16 " + chunk(FIVE_KEYS, 2, 4, false),
                "t=18 " + chunk(FIVE_KEYS, 4, 5, true),
                "t=19 " + chunk(FIVE_KEYS, 4, 5, true),
                "t=20 " + chunk(FIVE_KEYS, 4, 5, true)), receivedOfKind(cluster, N3, "InstallSnapshot"));
        assertEquals(List.of("t=21 TimeoutNow[term=1]"), receivedOfKind(cluster, N3, "TimeoutNow"));
        // If n3 falls silent too, the transfer aborts after the minimum election timeout (t=24), and n1 takes commands
        // again: f=6 at t=25 is appended at 7.
        var stalled = leader(chunks, answers);
        stalled.network().scheduleInput(new SimTime(18), N1, new AutoTransfer());
        stalled.network().scheduleInput(new SimTime(25), N1, new ClientCommand("f=6"));
        run(stalled, 26);
        assertEquals(List.of("t=18 TransferStarted[term=1, target=n3]"), observed(stalled, TransferStarted.class));
        assertEquals(List.of("t=24 TransferAborted[term=1, target=n3]"), observed(stalled, TransferAborted.class));
        assertEquals(List.of("t=25 EntryAppended[index=7, term=1, command=f=6]"), observed(stalled, EntryAppended.class)
                .stream().filter(note -> note.contains("f=6")).toList());
    }

    private void aLearnersProgressCountsAfreshOnceItsMatchIndexGrows() {
        // As in aLearnersChunksAreProgressForItsAddition (n4 holds two and four records of the snapshot at 6 and installs
        // it with the AppendReply of t=24), but n1 is handed f=6 at t=20 (index 7), which n2 acknowledges at t=21: n1
        // commits 7 and compacts at 7 at t=22. n4's acknowledgement of 6 (t=25) ends round 1 too late (15 ticks after
        // its start), so round 2 starts with target 7, and the grown match restarts the timer for t=31. n4 now needs the
        // snapshot at 7 and holds two of its records at t=27 (received t=28): progress, since its match grew and its
        // high-water mark starts again from 0, so the timer restarts for t=34. Nothing else arrives: the addition is
        // aborted at t=34. Keeping the mark of the snapshot at 6 (four records) would have counted no progress and
        // aborted it at t=31.
        var cluster = withSpare(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2),
                List.of(new Planned(21, N1, new RaftMessage.AppendReply(1, true, 7))), List.of(
                new Planned(14, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                new Planned(19, N1, new RaftMessage.SnapshotReply(1, 6, 4)),
                new Planned(24, N1, new RaftMessage.AppendReply(1, true, 6)),
                new Planned(27, N1, new RaftMessage.SnapshotReply(1, 7, 2))));
        cluster.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        cluster.network().scheduleInput(new SimTime(20), N1, new ClientCommand("f=6"));
        run(cluster, 36);
        assertEquals(List.of("t=9 SnapshotTaken[index=6, term=1]", "t=22 SnapshotTaken[index=7, term=1]"),
                observed(cluster, SnapshotTaken.class));
        assertEquals(List.of("t=34 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=TIMEOUT]"),
                observed(cluster, MembershipChangeAborted.class));
    }

    private void aServerRemovedAndAddedAgainIsSentTheSnapshot() {
        // The build audit's BA4, with the anchor and a threshold of 3 (n1 compacts at 6 at t=9 and not again): n4 is
        // added at t=10 and sent the snapshot then and with the heartbeat of t=11 (received t=11 and t=12),
        // acknowledges it (t=12), and is a member once C(n1-n4) at 7 commits (t=14, with n2's
        // and n4's acknowledgements; n1 sent n4 entry 7 at t=12). RemoveServer(n4) at t=15 forgets n4 and appends
        // C(n1-n3) at 8, which n2's acknowledgement commits at t=17. AddServer(n4) at t=18: n4's next index is 1 again
        // and n1 sent it nothing reaching 6 since it started replicating to it anew, so the snapshot goes (received
        // t=19), though n4 answered 4 ticks before. Entries anchored at 6 on what n1 sent n4 as a member would follow
        // only if n1 kept that.
        var subject = new RaftNode(PROMPT.withSnapshotThreshold(3).withSnapshotAnchor(true), List.of(N1, N2, N3, N4),
                Membership.of(THREE), entries("a=1", "b=2", "c=3", "d=4", "e=5"));
        var cluster = cluster(4, subject, Map.of(
                N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(8, N1, new RaftMessage.AppendReply(1, true, 6)),
                        new Planned(13, N1, new RaftMessage.AppendReply(1, true, 7)),
                        new Planned(16, N1, new RaftMessage.AppendReply(1, true, 8))),
                N4, List.of(new Planned(11, N1, new RaftMessage.AppendReply(1, true, 6)),
                        new Planned(13, N1, new RaftMessage.AppendReply(1, true, 7)))));
        cluster.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        cluster.network().scheduleInput(new SimTime(15), N1, new RemoveServer(N4));
        cluster.network().scheduleInput(new SimTime(18), N1, new AddServer(N4));
        run(cluster, 19);
        assertEquals(List.of("t=9 SnapshotTaken[index=6, term=1]"), observed(cluster, SnapshotTaken.class));
        assertEquals(3, observed(cluster, MembershipChangeStarted.class).size());
        assertEquals(2, observed(cluster, MembershipChangeCommitted.class).size());
        String whole = new RaftMessage.InstallSnapshot(1, subject.snapshot().orElseThrow()).toString();
        assertEquals(List.of("t=11 " + whole, "t=12 " + whole, "t=19 " + whole),
                receivedOfKind(cluster, N4, "InstallSnapshot"));
        assertFalse(received(cluster, N4).contains("t=19 AppendEntries[term=1, prevLogIndex=6, prevLogTerm=1, "
                + "entries=[LogEntry[term=1, command=config, membership=n1,n2,n3,n4], "
                + "LogEntry[term=1, command=config, membership=n1,n2,n3]], leaderCommit=8]"));
    }

    private void anAbortedLearnerAddedAgainStartsItsProgressAfresh() {
        // AddServer(n4) at t=10 (timer due t=16); n4 holds two records at t=11 (received t=12): progress, the timer
        // restarts for t=18, and n4 then falls silent: aborted at t=18, and n1 forgets n4. AddServer(n4) again at t=20
        // (timer due t=26) starts a new transfer from record 0; n4 holds two records at t=22 (received t=23). Its
        // high-water mark was forgotten with it, so this is progress: the timer restarts for t=29, and the second
        // addition is aborted at t=29. A mark kept from the first attempt (two) would have counted none: aborted at t=26.
        var cluster = withSpare(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2), List.of(
                new Planned(11, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                new Planned(22, N1, new RaftMessage.SnapshotReply(1, 6, 2))));
        cluster.network().scheduleInput(new SimTime(10), N1, new AddServer(N4));
        cluster.network().scheduleInput(new SimTime(20), N1, new AddServer(N4));
        run(cluster, 31);
        String aborted = " MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=TIMEOUT]";
        assertEquals(List.of("t=18" + aborted, "t=29" + aborted), observed(cluster, MembershipChangeAborted.class));
    }

    private void aNewLeadershipForgetsTheRecordsPeersHeld() {
        // n1 leads term 1 from t=7 and compacts at 6 at t=9; it catches the spare n4 up ahead from t=10 (ADR-0032),
        // and n4 holds two, then four records (answers sent t=11 and t=13). n2's AppendEntries of term 2 (sent t=14)
        // makes n1 a follower at t=15, which ends the catch-up; n1 stands at t=21 for term 3 and n2's vote (sent t=22)
        // elects it at t=23. AddServer(n4) at t=24 (timer due t=30) starts a transfer of the snapshot at 6 from record 0;
        // n4 holds two records at t=25 (received t=26): progress in this leadership, which starts with no marks, so the
        // timer restarts for t=32, where the addition is aborted. A mark kept from term 1 (four) would have counted
        // none: aborted at t=30.
        var cluster = withSpare(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2), List.of(
                new Planned(14, N1, new RaftMessage.AppendEntries(2, 6, 1, List.of(), 6)),
                new Planned(22, N1, new RaftMessage.VoteReply(3, true))), List.of(
                new Planned(11, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                new Planned(13, N1, new RaftMessage.SnapshotReply(1, 6, 4)),
                new Planned(25, N1, new RaftMessage.SnapshotReply(3, 6, 2))));
        cluster.network().scheduleInput(new SimTime(10), N1, new CatchUp(N4));
        cluster.network().scheduleInput(new SimTime(24), N1, new AddServer(N4));
        run(cluster, 34);
        assertEquals(new RaftState(3, Role.LEADER, N1, N1), cluster.subject().state());
        assertEquals(List.of("t=32 MembershipChangeAborted[term=3, change=AddServer[server=n4], reason=TIMEOUT]"),
                observed(cluster, MembershipChangeAborted.class));
        // In one leadership the mark n4 reached while caught up ahead counts (the build audit's BA8): n4 holds two,
        // then four records (t=12, t=14); AddServer(n4) at t=16 (timer due t=22) keeps its transfer, and n4's answer
        // that it holds two (t=18, after losing its part) is not past four: no progress, aborted at t=22.
        var ahead = withSpare(PROMPT.withSnapshotThreshold(1).withSnapshotChunk(2), List.of(
                new Planned(11, N1, new RaftMessage.SnapshotReply(1, 6, 2)),
                new Planned(13, N1, new RaftMessage.SnapshotReply(1, 6, 4)),
                new Planned(17, N1, new RaftMessage.SnapshotReply(1, 6, 2))));
        ahead.network().scheduleInput(new SimTime(10), N1, new CatchUp(N4));
        ahead.network().scheduleInput(new SimTime(16), N1, new AddServer(N4));
        run(ahead, 24);
        assertEquals(List.of("t=22 MembershipChangeAborted[term=1, change=AddServer[server=n4], reason=TIMEOUT]"),
                observed(ahead, MembershipChangeAborted.class));
        // A new leadership also forgets what it sent each peer (the probe's AN7, which the build audit found
        // observable): with the anchor, n1 catches n4 up ahead in term 1 (the snapshot at t=10 and with the heartbeat
        // of t=11, n4's acknowledgement at t=12), and its heartbeat of t=15 reaches 6 for n4. In term 3 (leading from
        // t=23, as above) AddServer(n4) at t=24 sends n4 the snapshot (received t=25): this leadership sent n4 nothing
        // yet, so no AppendEntries is anchored at 6, although n1 counts n4 as heard from within its first 6 ticks.
        var anchoring = withSpare(PROMPT.withSnapshotThreshold(1).withSnapshotAnchor(true), List.of(
                new Planned(14, N1, new RaftMessage.AppendEntries(2, 6, 1, List.of(), 6)),
                new Planned(22, N1, new RaftMessage.VoteReply(3, true))), List.of(
                new Planned(11, N1, new RaftMessage.AppendReply(1, true, 6))));
        anchoring.network().scheduleInput(new SimTime(10), N1, new CatchUp(N4));
        anchoring.network().scheduleInput(new SimTime(24), N1, new AddServer(N4));
        run(anchoring, 26);
        assertEquals(new RaftState(3, Role.LEADER, N1, N1), anchoring.subject().state());
        Snapshot six = anchoring.subject().snapshot().orElseThrow();
        assertEquals(List.of("t=11 " + new RaftMessage.InstallSnapshot(1, six),
                "t=12 " + new RaftMessage.InstallSnapshot(1, six), "t=25 " + new RaftMessage.InstallSnapshot(3, six)),
                receivedOfKind(anchoring, N4, "InstallSnapshot"));
        assertTrue(received(anchoring, N4).contains(
                "t=16 AppendEntries[term=1, prevLogIndex=6, prevLogTerm=1, entries=[], leaderCommit=6]"));
        assertFalse(received(anchoring, N4).stream().anyMatch(line -> line.startsWith("t=25 AppendEntries")));
    }
}
