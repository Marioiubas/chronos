package chronos.consensus;

import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import chronos.testing.TestSupport.TestCase;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.function.UnaryOperator;
import static chronos.consensus.RaftNodeTest.cluster;
import static chronos.consensus.RaftNodeTest.observed;
import static chronos.consensus.RaftNodeTest.received;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0038: a disk whose writes take a few ticks to sync, a crash that loses (or tears) the writes not yet synced, the
 * rule that a server persists before it answers, and what breaks without it. One real RaftNode (n1) with scripted
 * peers, as in {@link RaftNodeTest}, every link latency 1; the {@link Disk} itself; hand-built traces for the monitor;
 * and real clusters losing power.
 */
public final class DiskTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    private static final List<NodeId> SERVERS = List.of(N1, N2, N3);
    /** n1 never times out within these tests; its disk takes 3 ticks to sync. */
    private static final RaftConfig PATIENT = new RaftConfig(50, 50, 4).withDiskDelay(3);
    /** n1 times out exactly 6 ticks after any reset; its disk takes 3 ticks to sync. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4).withDiskDelay(3);

    public static List<TestCase> cases() {
        var suite = new DiskTest();
        return List.of(
                new TestCase("DiskTest.aFollowerAnswersOnlyOnceItsWritesAreSynced", suite::aFollowerAnswersOnlyOnceItsWritesAreSynced),
                new TestCase("DiskTest.aCrashLosesTheWritesNotYetSynced", suite::aCrashLosesTheWritesNotYetSynced),
                new TestCase("DiskTest.aTornCrashKeepsAPrefixDrawnFromTheDiskStream", suite::aTornCrashKeepsAPrefixDrawnFromTheDiskStream),
                new TestCase("DiskTest.answeringEarlyForgetsWhatItAcknowledged", suite::answeringEarlyForgetsWhatItAcknowledged),
                new TestCase("DiskTest.aLostVoteIsGrantedTwiceOnlyWhenAnsweredEarly", suite::aLostVoteIsGrantedTwiceOnlyWhenAnsweredEarly),
                new TestCase("DiskTest.aLeaderCountsItselfOnlyForEntriesItHasSynced", suite::aLeaderCountsItselfOnlyForEntriesItHasSynced),
                new TestCase("DiskTest.aLoneCandidateCountsItsOwnVoteOnlyOnceSynced", suite::aLoneCandidateCountsItsOwnVoteOnlyOnceSynced),
                new TestCase("DiskTest.aServerAnsweringEarlyHaltsWhereOthersFail", suite::aServerAnsweringEarlyHaltsWhereOthersFail),
                new TestCase("DiskTest.aFollowerAskedToTruncateAnAppliedEntryHalts", suite::aFollowerAskedToTruncateAnAppliedEntryHalts),
                new TestCase("DiskTest.everyOtherFailureStillFailsTheRunWhenAnsweringEarly", suite::everyOtherFailureStillFailsTheRunWhenAnsweringEarly),
                new TestCase("DiskTest.aLostWriteCanReachATransferCheckThatFailsTheRun", suite::aLostWriteCanReachATransferCheckThatFailsTheRun),
                new TestCase("DiskTest.theDiskReplaysItsWritesAndRefusesAnUnwrittenChange", suite::theDiskReplaysItsWritesAndRefusesAnUnwrittenChange),
                new TestCase("DiskTest.theMonitorChecksARestoredServerFromWhatItsDiskKept", suite::theMonitorChecksARestoredServerFromWhatItsDiskKept),
                new TestCase("DiskTest.aDiskNeedsADelayForItsOptions", suite::aDiskNeedsADelayForItsOptions),
                new TestCase("DiskTest.persistingFirstKeepsEveryInvariantWhenThePowerFails", suite::persistingFirstKeepsEveryInvariantWhenThePowerFails),
                new TestCase("DiskTest.heldMessagesLeaveInTheOrderTheyWereSent", suite::heldMessagesLeaveInTheOrderTheyWereSent),
                new TestCase("DiskTest.truncationsAndSnapshotsAreWritesToo", suite::truncationsAndSnapshotsAreWritesToo),
                new TestCase("DiskTest.aLostConfigurationEntryIsForgottenOnRecovery", suite::aLostConfigurationEntryIsForgottenOnRecovery),
                new TestCase("DiskTest.aCrashedServersLogIsWhatItsDiskHolds", suite::aCrashedServersLogIsWhatItsDiskHolds),
                new TestCase("DiskTest.aHaltedServerStaysHaltedThroughARecovery", suite::aHaltedServerStaysHaltedThroughARecovery),
                new TestCase("DiskTest.aRepeatedGrantWritesNothing", suite::aRepeatedGrantWritesNothing),
                new TestCase("DiskTest.aLeadersInputWaitsForItsSyncToo", suite::aLeadersInputWaitsForItsSyncToo)
        );
    }

    /** n2's AppendEntries of term 1 with entries a and b and commit 0, sent at t=1. */
    private static Map<NodeId, List<Planned>> twoEntries() {
        return Map.of(N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                List.of(new LogEntry(1, "a"), new LogEntry(1, "b")), 0))));
    }

    private void aFollowerAnswersOnlyOnceItsWritesAreSynced() {
        // t=2: n1 adopts term 1 (write 1, the sync due at 2 + 3 = 5) and appends a and b (writes 2 and 3); its reply
        // waits. t=5: the sync makes all three durable and the reply leaves, reaching n2 at t=6.
        var first = cluster(3, new RaftNode(PATIENT, SERVERS), twoEntries());
        first.network().runUntil(new SimTime(3), 1000);
        assertEquals(3, first.subject().unsyncedWrites());
        assertEquals(1, first.subject().heldMessages());
        assertEquals(List.of(), first.subject().storedLog());
        first.network().runUntil(new SimTime(6), 1000);
        assertEquals(0, first.subject().unsyncedWrites());
        assertEquals(0, first.subject().heldMessages());
        assertEquals(List.of(new LogEntry(1, "a"), new LogEntry(1, "b")), first.subject().storedLog());
        assertEquals(List.of("t=6 AppendReply[term=1, success=true, matchIndex=2]"), received(first, N2));
        // Without a disk, and when answering early, the reply leaves at t=2 and arrives at t=3.
        for (RaftConfig config : List.of(new RaftConfig(50, 50, 4), PATIENT.withPersistLater(true))) {
            var other = cluster(3, new RaftNode(config, SERVERS), twoEntries());
            other.network().runUntil(new SimTime(6), 1000);
            assertEquals(List.of("t=3 AppendReply[term=1, success=true, matchIndex=2]"), received(other, N2));
        }
    }

    private void aCrashLosesTheWritesNotYetSynced() {
        // A crash at t=4, before the sync due at t=5: the three writes are lost and the held reply never leaves.
        var cluster = cluster(3, new RaftNode(PATIENT, SERVERS), twoEntries());
        cluster.network().scheduleCrash(new SimTime(4), N1);
        cluster.network().scheduleRecover(new SimTime(6), N1);
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=6 DiskRestored[kept=0, lost=3, term=0, vote=null, lastIndex=0]"),
                observed(cluster, DiskRestored.class));
        assertEquals(new RaftState(0, Role.FOLLOWER, null, null), cluster.subject().state());
        assertEquals(List.of(), cluster.subject().log());
        assertEquals(List.of(), received(cluster, N2));
        // Its term went from 1 back to 0, but it had told nobody: the monitor checks it from what its disk kept.
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 3));
        // A crash at t=5, the sync's own tick, scheduled before the run, comes first and loses them too; one at t=6,
        // after the sync, loses nothing and is not observed.
        var same = cluster(3, new RaftNode(PATIENT, SERVERS), twoEntries());
        same.network().scheduleCrash(new SimTime(5), N1);
        same.network().scheduleRecover(new SimTime(6), N1);
        same.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=6 DiskRestored[kept=0, lost=3, term=0, vote=null, lastIndex=0]"),
                observed(same, DiskRestored.class));
        var later = cluster(3, new RaftNode(PATIENT, SERVERS), twoEntries());
        later.network().scheduleCrash(new SimTime(6), N1);
        later.network().scheduleRecover(new SimTime(7), N1);
        later.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of(), observed(later, DiskRestored.class));
        assertEquals(List.of(new LogEntry(1, "a"), new LogEntry(1, "b")), later.subject().log());
    }

    private void aTornCrashKeepsAPrefixDrawnFromTheDiskStream() {
        // With torn writes, recovery keeps the first k of the 3 unsynced writes, k uniform in 0..3: the first draw of
        // SplitMix64.stream(seed 0, domain 4, node 1) with bound 4 is 1, so n1 keeps its term and loses both entries.
        assertEquals(1L, chronos.simulation.SplitMix64.stream(0, 4, 1).nextLong(4));
        var cluster = cluster(3, new RaftNode(PATIENT.withTornWrites(true), SERVERS), twoEntries());
        cluster.network().scheduleCrash(new SimTime(4), N1);
        cluster.network().scheduleRecover(new SimTime(6), N1);
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=6 DiskRestored[kept=1, lost=2, term=1, vote=null, lastIndex=0]"),
                observed(cluster, DiskRestored.class));
        assertEquals(new RaftState(1, Role.FOLLOWER, null, null), cluster.subject().state());
        assertEquals(List.of(), cluster.subject().log());
        // One draw more than the same run without torn writes: the tear's, on the disk stream.
        var lost = cluster(3, new RaftNode(PATIENT, SERVERS), twoEntries());
        lost.network().scheduleCrash(new SimTime(4), N1);
        lost.network().scheduleRecover(new SimTime(6), N1);
        lost.network().runUntil(new SimTime(10), 1000);
        assertEquals(lost.network().draws() + 1, cluster.network().draws());
    }

    private void answeringEarlyForgetsWhatItAcknowledged() {
        // persist=later: the reply leaves at t=2 (n2 hears matchIndex 2 at t=3), and the crash at t=4 still loses both
        // entries, so n1 holds nothing it acknowledged.
        var cluster = cluster(3, new RaftNode(PATIENT.withPersistLater(true), SERVERS), twoEntries());
        cluster.network().scheduleCrash(new SimTime(4), N1);
        cluster.network().scheduleRecover(new SimTime(6), N1);
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=3 AppendReply[term=1, success=true, matchIndex=2]"), received(cluster, N2));
        assertEquals(List.of(), cluster.subject().log());
        assertEquals(List.of("t=6 DiskRestored[kept=0, lost=3, term=0, vote=null, lastIndex=0]"),
                observed(cluster, DiskRestored.class));
    }

    private void aLostVoteIsGrantedTwiceOnlyWhenAnsweredEarly() {
        // n3 asks for n1's vote in term 1 (sent at 1, at n1 at 2: writes term 1, then the vote), n1 crashes at t=4 and
        // recovers at t=6 with neither, and n2 asks in term 1 at t=7 (at n1 at 8).
        var plans = Map.of(N3, List.of(new Planned(1, N1, new RaftMessage.RequestVote(1, 0, 0))),
                N2, List.of(new Planned(7, N1, new RaftMessage.RequestVote(1, 0, 0))));
        // Persisting first: n3's grant waited for the sync at t=5 and was lost with the crash; n2's leaves at the sync
        // of t=8 + 3 = 11 and arrives at t=12. One grant in term 1.
        var first = cluster(3, new RaftNode(PATIENT, SERVERS), plans);
        first.network().scheduleCrash(new SimTime(4), N1);
        first.network().scheduleRecover(new SimTime(6), N1);
        first.network().runUntil(new SimTime(13), 1000);
        assertEquals(List.of(), received(first, N3));
        assertEquals(List.of("t=12 VoteReply[term=1, granted=true]"), received(first, N2));
        assertEquals(List.of("t=6 DiskRestored[kept=0, lost=2, term=0, vote=null, lastIndex=0]"),
                observed(first, DiskRestored.class));
        // Answering early: n3 hears its grant at t=3, and n2 at t=9: two candidates granted in one term.
        var later = cluster(3, new RaftNode(PATIENT.withPersistLater(true), SERVERS), plans);
        later.network().scheduleCrash(new SimTime(4), N1);
        later.network().scheduleRecover(new SimTime(6), N1);
        later.network().runUntil(new SimTime(13), 1000);
        assertEquals(List.of("t=3 VoteReply[term=1, granted=true]"), received(later, N3));
        assertEquals(List.of("t=9 VoteReply[term=1, granted=true]"), received(later, N2));
        assertEquals(2, grants(later.network().trace(), N1, 1));
        // The monitor follows n1's disk: neither vote is a violation by itself; a second leader would be.
        assertEquals(List.of(), RaftInvariants.violations(later.network().trace(), 3));
    }

    /** How many distinct candidates {@code voter} sent a granted VoteReply of {@code term} to. */
    private static long grants(List<TraceEvent> trace, NodeId voter, long term) {
        return trace.stream().filter(event -> event instanceof TraceEvent.Sent(_, Message message)
                && message.source().equals(voter) && message.body() instanceof RaftMessage.VoteReply reply
                && reply.granted() && reply.term() == term).map(event -> ((TraceEvent.Sent) event).message().destination())
                .distinct().count();
    }

    private void aLeaderCountsItselfOnlyForEntriesItHasSynced() {
        // A one-member cluster (n1 alone; n2 a silent node outside it): n1 times out at t=6 and votes for itself (a
        // write, the sync due at 6 + 3 = 9). Persisting first, its vote counts only once synced (plan audit M1), so it
        // leads at t=9 and appends its no-op (a write, the sync due at 12); it counts itself for the no-op only once its
        // disk holds it (Ongaro 2014, §10.2.1), and applies it at t=12. Without a disk, or answering early, all at t=6.
        var first = cluster(2, new RaftNode(PROMPT, List.of(N1)), Map.of());
        first.network().runUntil(new SimTime(13), 1000);
        assertEquals(List.of("t=9 RaftState[term=1, role=LEADER, votedFor=n1, leader=n1]"),
                observed(first, RaftState.class).stream().filter(note -> note.contains("LEADER")).toList());
        assertEquals(List.of("t=12 EntryApplied[index=1, term=1, command=noop]"), observed(first, EntryApplied.class));
        for (RaftConfig config : List.of(new RaftConfig(6, 6, 4), PROMPT.withPersistLater(true))) {
            var other = cluster(2, new RaftNode(config, List.of(N1)), Map.of());
            other.network().runUntil(new SimTime(13), 1000);
            assertEquals(List.of("t=6 EntryApplied[index=1, term=1, command=noop]"), observed(other, EntryApplied.class));
        }
    }

    private void aLoneCandidateCountsItsOwnVoteOnlyOnceSynced() {
        // n1 alone in its membership stands for term 1 at t=6 (its term and vote a write, the sync due at 9) and crashes
        // at t=7, before the sync: back at t=9 its disk holds term 0, and it never led on the term it lost. It stands
        // for term 1 again at 9 + 6 = 15, leads it at the sync of 18, and applies its no-op at the sync of 21: one
        // leadership of term 1, no violation. Counting its vote at once, it would have led term 1 at t=6 on a term its
        // disk did not hold, and led it again at t=15 (plan audit M1).
        var cluster = cluster(2, new RaftNode(PROMPT, List.of(N1)), Map.of());
        cluster.network().scheduleCrash(new SimTime(7), N1);
        cluster.network().scheduleRecover(new SimTime(9), N1);
        cluster.network().runUntil(new SimTime(22), 1000);
        assertEquals(List.of("t=9 DiskRestored[kept=0, lost=1, term=0, vote=null, lastIndex=0]"),
                observed(cluster, DiskRestored.class));
        assertEquals(List.of("t=18 RaftState[term=1, role=LEADER, votedFor=n1, leader=n1]"),
                observed(cluster, RaftState.class).stream().filter(note -> note.contains("LEADER")).toList());
        assertEquals(List.of("t=21 EntryApplied[index=1, term=1, command=noop]"), observed(cluster, EntryApplied.class));
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 1));
    }

    private void aServerAnsweringEarlyHaltsWhereOthersFail() {
        // n1 times out at t=6 and stands for term 1; n2's grant (sent at 7) makes it leader at t=8; n3's AppendEntries of
        // term 1 (sent at 9) reaches it at t=10: two leaders in one term, a state Raft rules out.
        var plans = Map.of(N2, List.of(new Planned(7, N1, new RaftMessage.VoteReply(1, true)),
                        new Planned(11, N1, new RaftMessage.AppendReply(1, true, 1))),
                N3, List.of(new Planned(9, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0))));
        var later = cluster(3, new RaftNode(PROMPT.withPersistLater(true), SERVERS), plans);
        later.network().runUntil(new SimTime(20), 1000);
        assertFalse(later.network().failed());
        assertTrue(later.subject().halted());
        assertEquals(List.of("t=10 Halted[reason=Two leaders in term 1: n1 and n3]"), observed(later, Halted.class));
        assertEquals(new RaftState(1, Role.FOLLOWER, N1, null), later.subject().state());
        // Its last state note is the follower it became, for the monitor, the timeline, and the laboratory.
        var states = observed(later, RaftState.class);
        assertEquals("t=10 RaftState[term=1, role=FOLLOWER, votedFor=n1, leader=null]", states.getLast());
        // Halted, it times nothing and answers nothing: no timer of n1 fires after t=10, and nothing it sends after.
        assertTrue(later.network().trace().stream().noneMatch(event -> event.time().ticks() > 10
                && (event instanceof TraceEvent.TimerFired(_, NodeId node, _) && node.equals(N1)
                || event instanceof TraceEvent.Sent(_, Message message) && message.source().equals(N1))));
        assertEquals(List.of("t=10 n1: halted: Two leaders in term 1: n1 and n3"),
                RaftInvariants.violations(later.network().trace(), 3).stream().filter(line -> line.contains("halted")).toList());
        // Persisting first, or without a disk, the same state fails the run: there it would be a bug.
        for (RaftConfig config : List.of(PROMPT, new RaftConfig(6, 6, 4))) {
            var failing = cluster(3, new RaftNode(config, SERVERS), plans);
            assertThrows(IllegalStateException.class, () -> failing.network().runUntil(new SimTime(20), 1000));
            assertTrue(failing.network().failed());
        }
    }

    private void aFollowerAskedToTruncateAnAppliedEntryHalts() {
        // n2, leading term 1, sends a with commit 1 at t=1: n1 appends and applies it at t=2. n3, claiming term 2, sends
        // 2:x at index 1 at t=3: at t=4 n1 adopts term 2 and is asked to truncate the entry it applied, a state Raft rules
        // out (a leader of a later term holds every committed entry). Answering early, n1 halts with the check's message.
        var plans = Map.of(N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "a")), 1))),
                N3, List.of(new Planned(3, N1, new RaftMessage.AppendEntries(2, 0, 0, List.of(new LogEntry(2, "x")), 0))));
        var later = cluster(3, new RaftNode(PATIENT.withPersistLater(true), SERVERS), plans);
        later.network().runUntil(new SimTime(10), 1000);
        assertFalse(later.network().failed());
        assertTrue(later.subject().halted());
        assertEquals(List.of("t=2 EntryApplied[index=1, term=1, command=a]"), observed(later, EntryApplied.class));
        assertEquals(List.of("t=4 Halted[reason=Refusing to truncate committed entry 1]"), observed(later, Halted.class));
        assertEquals(new RaftState(2, Role.FOLLOWER, null, null), later.subject().state());
        assertEquals(List.of("t=4 n1: halted: Refusing to truncate committed entry 1"),
                RaftInvariants.violations(later.network().trace(), 3).stream().filter(line -> line.contains("halted")).toList());
        // Persisting first, or without a disk, the same state fails the run.
        for (RaftConfig config : List.of(PATIENT, new RaftConfig(50, 50, 4))) {
            var failing = cluster(3, new RaftNode(config, SERVERS), plans);
            assertThrows(IllegalStateException.class, () -> failing.network().runUntil(new SimTime(10), 1000));
            assertTrue(failing.network().failed());
        }
    }

    private void everyOtherFailureStillFailsTheRunWhenAnsweringEarly() {
        // Only the two named checks halt a server answering early (plan audit M2). A leader told to time out (n1 leads
        // term 1 at t=8; n3's TimeoutNow of term 1 reaches it at t=10) fails the run, as does a Raft message from n4,
        // which is not a server (at t=2): neither is counted as a halt. (A TimeoutNow of its own term reaches a leader
        // only from a second leader of that term, which lost writes can make; such a state fails the run all the same,
        // as aLostWriteCanReachATransferCheckThatFailsTheRun shows for a candidate.)
        var leader = cluster(3, new RaftNode(PROMPT.withPersistLater(true), SERVERS), Map.of(
                N2, List.of(new Planned(7, N1, new RaftMessage.VoteReply(1, true))),
                N3, List.of(new Planned(9, N1, new RaftMessage.TimeoutNow(1)))));
        assertThrows(IllegalStateException.class, () -> leader.network().runUntil(new SimTime(20), 1000));
        assertTrue(leader.network().failed());
        assertFalse(leader.subject().halted());
        assertEquals(List.of(), observed(leader, Halted.class));
        var stranger = cluster(4, new RaftNode(PATIENT.withPersistLater(true), SERVERS), Map.of(
                N4, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0)))));
        assertThrows(IllegalArgumentException.class, () -> stranger.network().runUntil(new SimTime(10), 1000));
        assertTrue(stranger.network().failed());
        assertFalse(stranger.subject().halted());
    }

    private void aLostWriteCanReachATransferCheckThatFailsTheRun() {
        // Answering early (build audit B27-m1): n2, leading term 1, sends a at t=1; at t=2 n1 adopts term 1 (write 1, the
        // sync due at 5), appends a (write 2), and acknowledges at once: n2 hears matchIndex 1 at t=3, so to n2 n1 is
        // caught up. n1 crashes at t=3 and recovers at t=4 with term 0 (both writes lost). n2's heartbeats do not reach
        // it (a partition, here n2 simply sends none), so n1 stands for term 1 at 4 + 6 = 10 and asks n2 for its vote at
        // 11. n2, still leading term 1, is asked to hand over to n1, caught up by its match index, and sends TimeoutNow of
        // term 1 at t=11: at t=12 n1, a candidate of term 1, is told to time out. That check is not one of the two that
        // halt, so the run fails, though a lost write led there.
        var plans = Map.of(N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0,
                List.of(new LogEntry(1, "a")), 0)), new Planned(11, N1, new RaftMessage.TimeoutNow(1))));
        var later = cluster(3, new RaftNode(PROMPT.withPersistLater(true), SERVERS), plans);
        later.network().scheduleCrash(new SimTime(3), N1);
        later.network().scheduleRecover(new SimTime(4), N1);
        var failure = assertThrows(IllegalStateException.class, () -> later.network().runUntil(new SimTime(20), 1000));
        assertEquals("A CANDIDATE of term 1 was told to time out", failure.getMessage());
        assertTrue(later.network().failed());
        assertFalse(later.subject().halted());
        assertEquals(List.of("t=3 AppendReply[term=1, success=true, matchIndex=1]",
                "t=11 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]"), received(later, N2));
        assertEquals(List.of("t=4 DiskRestored[kept=0, lost=2, term=0, vote=null, lastIndex=0]"),
                observed(later, DiskRestored.class));
        // Persisting first, n1's acknowledgement waits for the sync and dies with the crash, and its RequestVotes wait
        // for the sync of t=13: by t=11 n2 has heard nothing from n1, so a leader would never take it for caught up.
        var first = cluster(3, new RaftNode(PROMPT, SERVERS), plans);
        first.network().scheduleCrash(new SimTime(3), N1);
        first.network().scheduleRecover(new SimTime(4), N1);
        first.network().runUntil(new SimTime(11), 1000);
        assertEquals(List.of(), received(first, N2));
    }

    private void theDiskReplaysItsWritesAndRefusesAnUnwrittenChange() {
        var a = new LogEntry(1, "a");
        var b = new LogEntry(1, "b");
        var c = new LogEntry(2, "c");
        var disk = new Disk(new Disk.Image(0, null, null, List.of()));
        assertTrue(disk.write(new Disk.TermAndVote(1, N2)));
        assertFalse(disk.write(new Disk.Append(a))); // only the first write since a sync starts one
        disk.write(new Disk.Append(b));
        disk.write(new Disk.Truncate(2));
        disk.write(new Disk.TermAndVote(2, null));
        disk.write(new Disk.Append(c));
        assertEquals(6, disk.pending());
        // A change made without a write fails the sync, explicitly.
        var wrong = new Disk.Image(2, null, null, List.of(a, b));
        assertThrows(IllegalStateException.class, () -> disk.sync(wrong));
        var right = new Disk.Image(2, null, null, List.of(a, c));
        disk.sync(right);
        assertFalse(disk.dirty());
        assertEquals(right, disk.synced());
        // A snapshot of a prefix the log holds keeps the entries after it; one the log contradicts drops the log.
        var snapshotA = Snapshot.of(1, 1, Map.of("a", "1"), Map.of(), 1);
        disk.write(new Disk.Install(snapshotA));
        assertEquals(new Disk.Image(2, null, snapshotA, List.of(c)), disk.synced().after(List.of(new Disk.Install(snapshotA))));
        var snapshotOther = Snapshot.of(2, 3, Map.of(), Map.of(), 0);
        assertEquals(new Disk.Image(2, null, snapshotOther, List.of()),
                disk.synced().after(List.of(new Disk.Install(snapshotOther))));
        // A crash keeping no unsynced write leaves the synced state; keeping one leaves that write applied.
        assertEquals(right, disk.restore(0));
        disk.write(new Disk.Append(new LogEntry(2, "d")));
        disk.write(new Disk.TermAndVote(3, N3));
        assertEquals(new Disk.Image(2, null, null, List.of(a, c, new LogEntry(2, "d"))), disk.restore(1));
        assertThrows(IllegalArgumentException.class, () -> disk.restore(1));
    }

    private void theMonitorChecksARestoredServerFromWhatItsDiskKept() {
        // n1 leads term 2 with n2's vote, crashes, and its disk had kept term 1 only. It may vote again in term 2, but a
        // second leader of term 2 is a violation, and so is n1 leading term 2 again.
        var trace = new ArrayList<TraceEvent>();
        trace.add(note(1, N2, new RaftState(2, Role.FOLLOWER, N1, null)));
        trace.add(note(2, N1, new RaftState(2, Role.LEADER, N1, N1)));
        trace.add(new TraceEvent.Crashed(new SimTime(3), N1));
        trace.add(new TraceEvent.Recovered(new SimTime(5), N1));
        trace.add(note(5, N1, new DiskRestored(0, 2, 1, null, 0)));
        trace.add(note(5, N1, new RaftState(1, Role.FOLLOWER, null, null)));
        trace.add(note(6, N1, new RaftState(2, Role.FOLLOWER, N3, null)));
        assertEquals(List.of(), RaftInvariants.violations(trace, 3));
        var split = new ArrayList<>(trace);
        split.add(note(7, N3, new RaftState(2, Role.LEADER, N3, N3)));
        assertEquals(List.of("t=7 n3: second leader in term 2 (first: n1)"), RaftInvariants.violations(split, 3));
        var again = new ArrayList<>(trace.subList(0, 6));
        again.add(note(6, N2, new RaftState(2, Role.FOLLOWER, N1, null)));
        again.add(note(7, N1, new RaftState(2, Role.LEADER, N1, N1)));
        assertEquals(List.of("t=7 n1: leads term 2 again after its leadership of that term ended"),
                RaftInvariants.violations(again, 3));
        // Without the restore note, the same term going back is a violation, as before ADR-0038.
        var noDisk = new ArrayList<>(trace);
        noDisk.remove(4);
        assertTrue(RaftInvariants.violations(noDisk, 3).contains("t=5 n1: term decreased from 2 to 1"));
        // A torn restore that kept n1's term 2 but not its vote for n2 lets it vote n3 in term 2 without a violation.
        var torn = List.<TraceEvent>of(note(1, N1, new RaftState(2, Role.FOLLOWER, N2, null)),
                new TraceEvent.Crashed(new SimTime(3), N1), new TraceEvent.Recovered(new SimTime(5), N1),
                note(5, N1, new DiskRestored(1, 1, 2, null, 0)), note(5, N1, new RaftState(2, Role.FOLLOWER, null, null)),
                note(6, N1, new RaftState(2, Role.FOLLOWER, N3, null)));
        assertEquals(List.of(), RaftInvariants.violations(torn, 3));
        // A halt is a violation.
        assertEquals(List.of("t=1 n2: halted: Two leaders in term 1: n1 and n3"),
                RaftInvariants.violations(List.of(note(1, N2, new Halted("Two leaders in term 1: n1 and n3"))), 3));
    }

    private static TraceEvent note(long at, NodeId node, chronos.network.Observation observation) {
        return new TraceEvent.Observed(new SimTime(at), node, observation);
    }

    private void aDiskNeedsADelayForItsOptions() {
        var plain = new RaftConfig(20, 40, 8);
        assertThrows(IllegalArgumentException.class, () -> plain.withPersistLater(true));
        assertThrows(IllegalArgumentException.class, () -> plain.withTornWrites(true));
        assertThrows(IllegalArgumentException.class, () -> plain.withDiskDelay(-1));
        var disk = plain.withDiskDelay(4).withPersistLater(true).withTornWrites(true);
        assertEquals(4, disk.diskDelay());
        assertThrows(IllegalArgumentException.class, () -> disk.withDiskDelay(0));
        assertEquals(plain, plain.withDiskDelay(0));
        // Every one of the thirteen withers keeps the disk, its rule, and its tears (plan audit M3), and given a
        // field's own value returns the same configuration, so no wither drops any other field either.
        var full = disk.withPreVote(true);
        var withers = List.<UnaryOperator<RaftConfig>>of(
                config -> config.withPreVote(false), config -> config.withCheckQuorum(true),
                config -> config.withSnapshotThreshold(5), config -> config.withVoteLease(true),
                config -> config.withSessionTimeout(60), config -> config.withLeaseBound(1100),
                config -> config.withBatchReads(true), config -> config.withMaxSessions(2),
                config -> config.withSnapshotChunk(3), config -> config.withSnapshotAnchor(true));
        for (UnaryOperator<RaftConfig> wither : withers) {
            assertEquals(List.of(4, true, true), disk(wither.apply(full)));
        }
        assertEquals(List.of(5, true, true), disk(full.withDiskDelay(5)));
        assertEquals(List.of(4, false, true), disk(full.withPersistLater(false)));
        assertEquals(List.of(4, true, false), disk(full.withTornWrites(false)));
        var identities = List.<UnaryOperator<RaftConfig>>of(
                config -> config.withPreVote(config.preVote()), config -> config.withCheckQuorum(config.checkQuorum()),
                config -> config.withSnapshotThreshold(config.snapshotThreshold()),
                config -> config.withVoteLease(config.voteLease()),
                config -> config.withSessionTimeout(config.sessionTimeout()),
                config -> config.withLeaseBound(config.leaseBound()), config -> config.withBatchReads(config.batchReads()),
                config -> config.withMaxSessions(config.maxSessions()),
                config -> config.withSnapshotChunk(config.snapshotChunk()),
                config -> config.withSnapshotAnchor(config.snapshotAnchor()),
                config -> config.withDiskDelay(config.diskDelay()),
                config -> config.withPersistLater(config.persistLater()),
                config -> config.withTornWrites(config.tornWrites()));
        assertEquals(13, identities.size());
        var every = full.withCheckQuorum(true).withSnapshotThreshold(5).withVoteLease(true).withSessionTimeout(60)
                .withLeaseBound(1100).withBatchReads(true).withMaxSessions(2).withSnapshotChunk(3).withSnapshotAnchor(true);
        for (RaftConfig config : List.of(full, every)) {
            for (UnaryOperator<RaftConfig> identity : identities) {
                assertEquals(config, identity.apply(config));
            }
        }
    }

    /** The disk's three fields of {@code config}: its delay, whether it answers early, and whether crashes tear. */
    private static List<Object> disk(RaftConfig config) {
        return List.of(config.diskDelay(), config.persistLater(), config.tornWrites());
    }

    private void persistingFirstKeepsEveryInvariantWhenThePowerFails() {
        // Five servers and a writer on full meshes of latency 2, all servers crashing at once at t=63 and recovering at
        // t=83, disk 4: persisting first, no seed of 1-10 gives a violation, lost or torn; answering early some do.
        int unsafe = 0;
        for (long seed = 1; seed <= 10; seed++) {
            for (boolean torn : List.of(false, true)) {
                RaftConfig config = new RaftConfig(20, 40, 8).withDiskDelay(4).withTornWrites(torn);
                assertEquals(List.of(), powerLoss(config, seed).violations());
                unsafe += powerLoss(config.withPersistLater(true), seed).violations().isEmpty() ? 0 : 1;
            }
        }
        assertTrue(unsafe > 0);
        // A server alone in its membership (plan audit M1): a one-server cluster, and three servers removed down to one
        // member, with crashes aimed at every election (a candidate, or a leader new at that tick, crashes the next tick
        // and recovers 3 ticks later). Persisting first, no seed of 1-10 gives a violation, lost or torn, and some of the
        // crashes hit a lone candidate whose vote was not synced yet, in both clusters.
        int loneSingle = 0;
        int loneShrunk = 0;
        for (long seed = 1; seed <= 10; seed++) {
            for (boolean torn : List.of(false, true)) {
                RaftConfig config = new RaftConfig(20, 40, 8).withDiskDelay(4).withTornWrites(torn);
                var single = new RaftCluster(Topology.fullMesh(1, 2), config, new NetworkConditions(seed, 1, 0));
                loneSingle += aimAtElections(single, 300, 4, false);
                assertEquals(List.of(), single.violations());
                var shrinking = RaftCluster.withClients(Topology.fullMesh(4, 2), config, new NetworkConditions(seed, 1, 0),
                        Map.of(N4, new RaftClient(SERVERS, List.of("x=1", "x=2", "x=3", "x=4", "x=5", "x=6"),
                                RaftClient.Mode.EXACTLY_ONCE, 40, 20)));
                loneShrunk += aimAtElections(shrinking, 400, 4, true);
                assertEquals(List.of(), shrinking.violations());
            }
        }
        assertTrue(loneSingle > 0 && loneShrunk > 0);
    }

    /**
     * Runs {@code cluster} to {@code horizon} tick by tick, crashing a server observed as a candidate, or as a leader new
     * at that tick, at the next tick and recovering it 3 ticks later, {@code cuts} times at most. With {@code shrink},
     * from t=60 the leader is asked every 10 ticks to remove the highest other member of its membership until it is
     * alone in it; then it crashes and recovers 5 ticks later, so that it stands again alone, and only then are crashes
     * aimed. Returns how many of the crashes hit a candidate alone in its membership with unsynced writes.
     */
    private static int aimAtElections(RaftCluster cluster, long horizon, int cuts, boolean shrink) {
        var network = cluster.network();
        var leading = new TreeMap<NodeId, Long>();
        long aimFrom = shrink ? Long.MAX_VALUE : 0;
        int left = cuts;
        int lone = 0;
        for (long tick = 1; tick <= horizon; tick++) {
            network.runUntil(new SimTime(tick), 100_000);
            var leader = cluster.currentLeader();
            if (shrink && aimFrom == Long.MAX_VALUE && tick >= 60 && tick % 10 == 0 && leader.isPresent()) {
                var others = new ArrayList<>(cluster.node(leader.get()).membership().members());
                others.remove(leader.get());
                if (others.isEmpty()) {
                    network.scheduleCrash(new SimTime(tick + 1), leader.get());
                    network.scheduleRecover(new SimTime(tick + 6), leader.get());
                    aimFrom = tick + 6;
                } else {
                    network.scheduleInput(new SimTime(tick + 1), leader.get(), new RemoveServer(others.getLast()));
                }
            }
            for (NodeId server : cluster.members()) {
                RaftNode node = cluster.node(server);
                RaftState state = node.state();
                boolean newLeader = state.role() == Role.LEADER && !Long.valueOf(state.term()).equals(leading.get(server));
                if (state.role() == Role.LEADER) {
                    leading.put(server, state.term());
                } else {
                    leading.remove(server);
                }
                if (tick < aimFrom || left == 0 || network.isCrashed(server)
                        || !(state.role() == Role.CANDIDATE || newLeader)) {
                    continue;
                }
                network.scheduleCrash(new SimTime(tick + 1), server);
                network.scheduleRecover(new SimTime(tick + 4), server);
                leading.remove(server);
                left--;
                if (state.role() == Role.CANDIDATE && node.membership().size() == 1 && node.unsyncedWrites() > 0) {
                    lone++;
                }
            }
        }
        return lone;
    }

    private void heldMessagesLeaveInTheOrderTheyWereSent() {
        // n2's first AppendEntries reaches n1 at t=2 (three writes, the sync due at 5); its second, with entry c after b,
        // at t=3, while the disk is dirty: one more write, no new sync, a second held reply. Both leave at t=5, in order.
        var cluster = cluster(3, new RaftNode(PATIENT, SERVERS), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(new LogEntry(1, "a"), new LogEntry(1, "b")), 0)),
                new Planned(2, N1, new RaftMessage.AppendEntries(1, 2, 1, List.of(new LogEntry(1, "c")), 0)))));
        cluster.network().runUntil(new SimTime(4), 1000);
        assertEquals(4, cluster.subject().unsyncedWrites());
        assertEquals(2, cluster.subject().heldMessages());
        cluster.network().runUntil(new SimTime(8), 1000);
        assertEquals(List.of("t=6 AppendReply[term=1, success=true, matchIndex=2]",
                "t=6 AppendReply[term=1, success=true, matchIndex=3]"), received(cluster, N2));
        assertEquals(1L, cluster.network().trace().stream().filter(event -> event instanceof TraceEvent.TimerFired(_,
                NodeId node, String timer) && node.equals(N1) && timer.equals(RaftNode.SYNC_TIMER)).count());
    }

    private void truncationsAndSnapshotsAreWritesToo() {
        // n1 starts with 1:a, 1:b (durable). n2, leading term 2, sends 2:c after a at t=1: n1 adopts term 2, truncates b,
        // appends c, and, with commit 2 and a threshold of 2, applies a and c and compacts them into a snapshot at 2:
        // four writes, synced at t=5 against what n1 holds (a change without a write would fail there).
        var config = PATIENT.withSnapshotThreshold(2);
        var cluster = cluster(3, new RaftNode(config, SERVERS, List.of(new LogEntry(1, "a"), new LogEntry(1, "b"))),
                Map.of(N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(2, 1, 1, List.of(new LogEntry(2, "c")), 2)))));
        cluster.network().runUntil(new SimTime(3), 1000);
        assertEquals(4, cluster.subject().unsyncedWrites());
        assertEquals(List.of(new LogEntry(1, "a"), new LogEntry(1, "b")), cluster.subject().storedLog());
        cluster.network().runUntil(new SimTime(6), 1000);
        assertFalse(cluster.network().failed());
        assertEquals(2L, cluster.subject().storedSnapshotIndex());
        assertEquals(List.of(), cluster.subject().storedLog());
        assertEquals(List.of("t=6 AppendReply[term=2, success=true, matchIndex=2]"), received(cluster, N2));
        // A crash before the sync restores a and b in term 0, without the snapshot.
        var crashed = cluster(3, new RaftNode(config, SERVERS, List.of(new LogEntry(1, "a"), new LogEntry(1, "b"))),
                Map.of(N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(2, 1, 1, List.of(new LogEntry(2, "c")), 2)))));
        crashed.network().scheduleCrash(new SimTime(4), N1);
        crashed.network().scheduleRecover(new SimTime(6), N1);
        crashed.network().runUntil(new SimTime(7), 1000);
        assertEquals(List.of("t=6 DiskRestored[kept=0, lost=4, term=0, vote=null, lastIndex=2]"),
                observed(crashed, DiskRestored.class));
        assertEquals(List.of(new LogEntry(1, "a"), new LogEntry(1, "b")), crashed.subject().log());
        assertEquals(0L, crashed.subject().snapshotIndex());
    }

    private void aLostConfigurationEntryIsForgottenOnRecovery() {
        // n2, leading term 1, sends a configuration entry {n1, n2} at t=1: n1 adopts it at t=2 (MembershipAdopted), crashes
        // at t=4 before its sync, and recovers at t=6 without it: back to its bootstrap {n1, n2, n3}, observed again.
        var removal = LogEntry.configuration(1, Membership.of(List.of(N1, N2)));
        var cluster = cluster(3, new RaftNode(PATIENT, SERVERS), Map.of(N2, List.of(
                new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(removal), 0)))));
        cluster.network().scheduleCrash(new SimTime(4), N1);
        cluster.network().scheduleRecover(new SimTime(6), N1);
        cluster.network().runUntil(new SimTime(3), 1000);
        assertEquals(Membership.of(List.of(N1, N2)), cluster.subject().membership());
        cluster.network().runUntil(new SimTime(7), 1000);
        assertEquals(Membership.of(SERVERS), cluster.subject().membership());
        assertEquals(List.of("t=2 MembershipAdopted[index=1, membership=" + Membership.of(List.of(N1, N2)) + "]",
                "t=6 MembershipAdopted[index=0, membership=" + Membership.of(SERVERS) + "]"),
                observed(cluster, MembershipAdopted.class));
    }

    private void aCrashedServersLogIsWhatItsDiskHolds() {
        // The power fails at t=63 and stays off: the cluster reports each crashed server's log as its disk holds it, and
        // in some server the log in memory had an entry more.
        var config = new RaftConfig(20, 40, 8).withDiskDelay(4).withPersistLater(true);
        var cluster = poweredOff(config, 63);
        boolean differs = false;
        for (NodeId server : cluster.members()) {
            assertEquals(cluster.node(server).storedLog(), cluster.logs().get(server));
            differs |= !cluster.node(server).storedLog().equals(cluster.node(server).log());
        }
        assertTrue(differs);
        // So with its snapshot index (plan audit m9, X2): compacting after every applied entry, with the power cut at t=65,
        // some server crashes holding a compaction its disk has not synced, and the cluster reports the snapshot index
        // its disk holds.
        var compacting = poweredOff(config.withSnapshotThreshold(1), 65);
        boolean unsynced = false;
        for (NodeId server : compacting.members()) {
            RaftNode node = compacting.node(server);
            assertEquals(node.storedSnapshotIndex(), (long) compacting.snapshotIndexes().get(server));
            assertEquals(node.storedLog(), compacting.logs().get(server));
            unsynced |= node.storedSnapshotIndex() != node.snapshotIndex();
        }
        assertTrue(unsynced);
    }

    /** Five servers and a writer (n6) of four commands, seed 1; every server crashes at {@code at} and stays down. */
    private static RaftCluster poweredOff(RaftConfig config, long at) {
        var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), config, new NetworkConditions(1, 0, 0),
                Map.of(new NodeId(6), new RaftClient(List.of(N1, N2, N3, N4, new NodeId(5)),
                        List.of("x=1", "x=2", "x=3", "x=4"), RaftClient.Mode.EXACTLY_ONCE, 40, 20)));
        for (NodeId server : cluster.members()) {
            cluster.network().scheduleCrash(new SimTime(at), server);
        }
        cluster.network().runUntil(new SimTime(at + 7), 100_000);
        return cluster;
    }

    private void aHaltedServerStaysHaltedThroughARecovery() {
        // As in aServerAnsweringEarlyHaltsWhereOthersFail; then n1 crashes at t=12 and recovers at t=14: it stays halted
        // and notes nothing.
        var plans = Map.of(N2, List.of(new Planned(7, N1, new RaftMessage.VoteReply(1, true))),
                N3, List.of(new Planned(9, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0))));
        var cluster = cluster(3, new RaftNode(PROMPT.withPersistLater(true), SERVERS), plans);
        cluster.network().scheduleCrash(new SimTime(12), N1);
        cluster.network().scheduleRecover(new SimTime(14), N1);
        cluster.network().runUntil(new SimTime(30), 1000);
        assertTrue(cluster.subject().halted());
        assertTrue(cluster.network().trace().stream().noneMatch(event -> event.time().ticks() >= 14
                && event instanceof TraceEvent.Observed(_, NodeId node, _) && node.equals(N1)));
    }

    private void aLeadersInputWaitsForItsSyncToo() {
        // Persisting first, an input is answered through the gate like a message (build audit, mutant BA2). n1 stands
        // for term 1 at t=6 (its term and vote a write, the sync due at 9, its RequestVotes held until then); n2's grant,
        // sent at 10, makes it leader at 11 (its no-op a write, the sync due at 14, its heartbeats held). A client
        // command handed to it as an input at t=12 joins that batch: its AppendEntries wait too, so n2 has none
        // at t=13 (two unsynced writes); the sync at 14 releases the heartbeat held at 11 and then the input's AppendEntries,
        // which reach n2 at 15 in that order, both entries on n1's disk.
        var cluster = cluster(3, new RaftNode(PROMPT, SERVERS),
                Map.of(N2, List.of(new Planned(10, N1, new RaftMessage.VoteReply(1, true)))));
        cluster.network().scheduleInput(new SimTime(12), N1, new ClientCommand("x=1"));
        cluster.network().runUntil(new SimTime(13), 1000);
        assertEquals(List.of("t=10 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]"), received(cluster, N2));
        assertEquals(2, cluster.subject().unsyncedWrites());
        cluster.network().runUntil(new SimTime(15), 1000);
        assertEquals(List.of("t=10 RequestVote[term=1, lastLogIndex=0, lastLogTerm=0]",
                "t=15 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[LogEntry[term=1, command=noop]], leaderCommit=0]",
                "t=15 AppendEntries[term=1, prevLogIndex=0, prevLogTerm=0, entries=[LogEntry[term=1, command=noop], "
                        + "LogEntry[term=1, command=x=1]], leaderCommit=0]"), received(cluster, N2));
        assertEquals(List.of(new LogEntry(1, RaftNode.NOOP), new LogEntry(1, "x=1")),
                cluster.subject().storedLog().stream().map(entry -> new LogEntry(entry.term(), entry.command())).toList());
    }

    private void aRepeatedGrantWritesNothing() {
        // n3 asks for n1's vote in term 1 at t=1 and again at t=7. The first grant (two writes at t=2) leaves with the sync
        // at t=5 (at n3 at 6); the second changes nothing, writes nothing, and leaves at once at t=8 (at n3 at 9).
        var cluster = cluster(3, new RaftNode(PATIENT, SERVERS), Map.of(N3, List.of(
                new Planned(1, N1, new RaftMessage.RequestVote(1, 0, 0)), new Planned(7, N1, new RaftMessage.RequestVote(1, 0, 0)))));
        cluster.network().runUntil(new SimTime(10), 1000);
        assertEquals(List.of("t=6 VoteReply[term=1, granted=true]", "t=9 VoteReply[term=1, granted=true]"),
                received(cluster, N3));
    }

    /** Five servers and an exactly-once writer (n6); every server loses power at t=63 and gets it back at t=83. */
    private static RaftCluster powerLoss(RaftConfig config, long seed) {
        var servers = List.of(N1, N2, N3, N4, new NodeId(5));
        var client = new NodeId(6);
        var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), config, new NetworkConditions(seed, 1, 0),
                Map.of(client, new RaftClient(servers, List.of("x=1", "x=2", "x=3", "x=4", "x=5", "x=6"),
                        RaftClient.Mode.EXACTLY_ONCE, 40, 20)));
        for (NodeId server : servers) {
            cluster.network().scheduleCrash(new SimTime(63), server);
            cluster.network().scheduleRecover(new SimTime(83), server);
        }
        cluster.network().runUntil(new SimTime(300), 100_000);
        return cluster;
    }
}
