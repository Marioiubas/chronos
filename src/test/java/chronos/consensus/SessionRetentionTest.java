package chronos.consensus;

import chronos.consensus.RaftNodeTest.Cluster;
import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Observation;
import chronos.network.TraceEvent;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;
import chronos.testing.TestSupport.TestCase;
import static chronos.consensus.RaftNodeTest.cluster;
import static chronos.consensus.RaftNodeTest.observed;
import static chronos.consensus.RaftNodeTest.receivedOfKind;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0030: registrations that are not run twice while their session is open, and a bound on open
 * sessions that evicts the least recently used, on one real RaftNode (n1) that leads alone, with
 * scripted clients and latency 1: a message sent at t arrives at t+1, where n1 appends, commits, and
 * applies it at once, and its answer arrives at t+2. The monitor's registration and eviction rules are
 * checked over hand-built traces.
 */
public final class SessionRetentionTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    private static final NodeId N4 = new NodeId(4);
    /** n1 times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);

    public static List<TestCase> cases() {
        var suite = new SessionRetentionTest();
        return List.of(
                new TestCase("SessionRetentionTest.aCopyOfARegistrationOpensNothingWhileItsSessionIsOpen", suite::aCopyOfARegistrationOpensNothingWhileItsSessionIsOpen),
                new TestCase("SessionRetentionTest.aCopyAfterItsSessionExpiredOpensAnother", suite::aCopyAfterItsSessionExpiredOpensAnother),
                new TestCase("SessionRetentionTest.theBoundEvictsTheLeastRecentlyUsedSession", suite::theBoundEvictsTheLeastRecentlyUsedSession),
                new TestCase("SessionRetentionTest.snapshotsKeepRegistrationsAndRecency", suite::snapshotsKeepRegistrationsAndRecency),
                new TestCase("SessionRetentionTest.anInstalledSnapshotCountsTowardThePeak", suite::anInstalledSnapshotCountsTowardThePeak),
                new TestCase("SessionRetentionTest.aTimeoutThatMakesRoomEvictsNothing", suite::aTimeoutThatMakesRoomEvictsNothing),
                new TestCase("SessionRetentionTest.aCopyIsActivityInItsSession", suite::aCopyIsActivityInItsSession),
                new TestCase("SessionRetentionTest.monitorChecksRegistrationsAndEvictions", suite::monitorChecksRegistrationsAndEvictions),
                new TestCase("SessionRetentionTest.valuesPrintOnlyWhatIsSetAndRejectWhatCannotBe", suite::valuesPrintOnlyWhatIsSetAndRejectWhatCannotBe)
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

    /** A scripted client's registration with number {@code sequence}, sent to n1 at {@code at}. */
    private static Planned register(long at, long sequence) {
        return new Planned(at, N1, new RegisterClient(sequence));
    }

    /** A scripted client's request in {@code session}, sent to n1 at {@code at}. */
    private static Planned request(long at, long sequence, String command, long session) {
        return new Planned(at, N1, new ClientRequest(sequence, command, 0, session));
    }

    private static void run(Cluster cluster, long until) {
        cluster.network().runUntil(new SimTime(until), 10_000);
    }

    /** n1's applied entries, without their times. */
    private static List<String> applied(Cluster cluster) {
        return observed(cluster, EntryApplied.class).stream().map(line -> line.substring(line.indexOf(' ') + 1)).toList();
    }

    private static TraceEvent at(long tick, int node, Observation observation) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(node), observation);
    }

    private void aCopyOfARegistrationOpensNothingWhileItsSessionIsOpen() {
        // n1 leads alone from t=6 (no-op at index 1). n2's registration 1 reaches it at t=8 (index 2: session 2); a
        // copy with the same number at t=10 (index 3) opens nothing, and n1 answers it with session 2. n2's
        // registration 2 is a new one (index 4), and n3's number 1 is n3's own (index 5; n2's timer was started
        // first, so its message of t=11 goes first). n2's write in session 2 runs (index 6).
        var cluster = cluster(4, new RaftNode(PROMPT, List.of(N1)), plans(
                N2, List.of(register(7, 1), register(9, 1), register(11, 2), request(13, 3, "x=1", 2)),
                N3, List.of(register(11, 1))));
        run(cluster, 20);
        assertEquals(List.of(
                "EntryApplied[index=1, term=1, command=noop]",
                "EntryApplied[index=2, term=1, command=register, request=n2#1, duplicate=false]",
                "EntryApplied[index=3, term=1, command=register, request=n2#1, duplicate=true]",
                "EntryApplied[index=4, term=1, command=register, request=n2#2, duplicate=false]",
                "EntryApplied[index=5, term=1, command=register, request=n3#1, duplicate=false]",
                "EntryApplied[index=6, term=1, command=x=1, request=n2#3, session=2, duplicate=false]"), applied(cluster));
        assertEquals(List.of("t=9 RegisterReply[sequence=1, session=2, leaderHint=n1]",
                "t=11 RegisterReply[sequence=1, session=2, leaderHint=n1]",
                "t=13 RegisterReply[sequence=2, session=4, leaderHint=n1]"), receivedOfKind(cluster, N2, "RegisterReply"));
        assertEquals(List.of("t=13 RegisterReply[sequence=1, session=5, leaderHint=n1]"),
                receivedOfKind(cluster, N3, "RegisterReply"));
        assertEquals(3, cluster.subject().liveSessions());
        assertEquals(3, cluster.subject().peakSessions());
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 1));
    }

    private void aCopyAfterItsSessionExpiredOpensAnother() {
        // A timeout of 20: session 2 opens at time 8. A copy of the same registration reaches n1 at t=41 (index 3,
        // time 41): session 2 expires first (8 < 41 - 20), so the copy opens session 3, and n1 answers with it. The
        // monitor accepts it: no session of that registration was open.
        var cluster = cluster(3, new RaftNode(PROMPT.withSessionTimeout(20), List.of(N1)), plans(
                N2, List.of(register(7, 1), register(40, 1))));
        run(cluster, 45);
        assertEquals("EntryApplied[index=3, term=1, command=register, request=n2#1, duplicate=false, time=41]",
                applied(cluster).get(2));
        assertEquals(List.of("t=41 SessionExpired[index=3, client=n2, session=2]"), observed(cluster, SessionExpired.class));
        assertEquals(List.of("t=9 RegisterReply[sequence=1, session=2, leaderHint=n1]",
                "t=42 RegisterReply[sequence=1, session=3, leaderHint=n1]"), receivedOfKind(cluster, N2, "RegisterReply"));
        assertEquals(1, cluster.subject().liveSessions());
        assertEquals(1, cluster.subject().peakSessions());
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 1));
    }

    private void theBoundEvictsTheLeastRecentlyUsedSession() {
        // At most 2 sessions. n2 (index 2) and n3 (index 3) register; n2 writes (index 4), so when n4's registration
        // applies (index 5) session 2's latest entry is 4 and session 3's is 3: session 3 is evicted first. n3's write
        // in it (index 6) is answered as expired. A copy of n2's registration (index 7) opens nothing but uses
        // session 2 (latest 7), so n3's new registration, number 3 (index 8), evicts n4's session 5 (latest 5), not
        // n2's.
        var cluster = cluster(5, new RaftNode(PROMPT.withMaxSessions(2), List.of(N1)), plans(
                N2, List.of(register(7, 1), request(9, 2, "x=1", 2), register(15, 1)),
                N3, List.of(register(8, 1), request(13, 2, "y=1", 3), register(17, 3)),
                N4, List.of(register(11, 1))));
        run(cluster, 25);
        assertEquals(List.of("t=12 SessionExpired[index=5, client=n3, session=3, evicted=true]",
                "t=18 SessionExpired[index=8, client=n4, session=5, evicted=true]"), observed(cluster, SessionExpired.class));
        assertEquals("EntryApplied[index=6, term=1, command=y=1, request=n3#2, session=3, duplicate=false, expired=true]",
                applied(cluster).get(5));
        assertEquals(List.of("t=15 ClientReply[sequence=2, applied=false, leaderHint=n1, expired=true]"),
                receivedOfKind(cluster, N3, "ClientReply"));
        assertEquals(List.of("t=9 RegisterReply[sequence=1, session=2, leaderHint=n1]",
                "t=17 RegisterReply[sequence=1, session=2, leaderHint=n1]"), receivedOfKind(cluster, N2, "RegisterReply"));
        assertEquals(List.of("t=10 RegisterReply[sequence=1, session=3, leaderHint=n1]",
                "t=19 RegisterReply[sequence=3, session=8, leaderHint=n1]"), receivedOfKind(cluster, N3, "RegisterReply"));
        assertEquals(2, cluster.subject().liveSessions());
        assertEquals(2, cluster.subject().peakSessions());
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 1));
    }

    private void snapshotsKeepRegistrationsAndRecency() {
        // At most 2 sessions; a threshold of 4: n1 compacts after index 4, n2's write, which made session 2 more
        // recently used than session 3. The snapshot keeps each session's registration and latest entry. A crash at
        // t=12 and a recovery at t=13 restore it; n1 leads term 2 at t=19 (no-op, index 5). n4's registration (index
        // 6) then evicts n3's session, as a server that never crashed would. A copy of n2's registration after the
        // restore is still a copy (index 7).
        var config = PROMPT.withMaxSessions(2).withSnapshotThreshold(4);
        var cluster = cluster(5, new RaftNode(config, List.of(N1)), plans(
                N2, List.of(register(7, 1), request(9, 2, "x=1", 2), register(30, 1)),
                N3, List.of(register(8, 1)),
                N4, List.of(register(24, 1))));
        cluster.network().scheduleCrash(new SimTime(12), N1);
        cluster.network().scheduleRecover(new SimTime(13), N1);
        run(cluster, 11);
        assertEquals("Snapshot[index=4, term=1, values={x=1}, sessions={}, registered={2=n2#1:2 last=4, 3=n3#1: last=3}, "
                + "executed=4]", cluster.subject().snapshot().orElseThrow().toString());
        run(cluster, 35);
        assertEquals(List.of("t=25 SessionExpired[index=6, client=n3, session=3, evicted=true]"),
                observed(cluster, SessionExpired.class));
        assertEquals(List.of("EntryApplied[index=5, term=2, command=noop]",
                "EntryApplied[index=6, term=2, command=register, request=n4#1, duplicate=false]",
                "EntryApplied[index=7, term=2, command=register, request=n2#1, duplicate=true]"),
                applied(cluster).subList(4, 7));
        assertEquals(List.of("t=32 RegisterReply[sequence=1, session=2, leaderHint=n1]"),
                receivedOfKind(cluster, N2, "RegisterReply").subList(1, 2));
        assertEquals(2, cluster.subject().liveSessions());
        assertEquals(2, cluster.subject().peakSessions());
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 1));
    }

    private void anInstalledSnapshotCountsTowardThePeak() {
        // A follower that has applied nothing installs a snapshot of index 3 holding two registered sessions: it has
        // them open, so its peak is 2, though it applied no registration itself.
        var n5 = new NodeId(5);
        var offered = Snapshot.of(3, 1, Map.of(), Map.of(), Map.of(), Map.of(
                2L, new RegisteredSession(N4, 1, new TreeSet<>(), 0, 0, 2),
                3L, new RegisteredSession(n5, 1, new TreeSet<>(), 0, 0, 3)), 3, null);
        var cluster = cluster(3, new RaftNode(new RaftConfig(50, 60, 10), List.of(N1, N2, N3)), plans(
                N2, List.of(new Planned(1, N1, new RaftMessage.InstallSnapshot(1, offered)))));
        run(cluster, 5);
        assertEquals(List.of("t=2 SnapshotInstalled[index=3, term=1]"), observed(cluster, SnapshotInstalled.class));
        assertEquals(2, cluster.subject().liveSessions());
        assertEquals(2, cluster.subject().peakSessions());
    }

    private void aTimeoutThatMakesRoomEvictsNothing() {
        // ADR-0030 item 8: time expiry first, then the eviction. At most 2 sessions, a timeout of 20. n2 registers at 7
        // (index 2, time 8), n3 at 20 (index 3, time 21: 8 is not before 21 - 20, so both stay open, at the bound). n4's
        // registration at 30 (index 4, time 31) first expires session 2 by time (8 < 31 - 20); one session is then open,
        // below the bound, so nothing is evicted and session 4 opens. Evicting first would have evicted session 2.
        var cluster = cluster(5, new RaftNode(PROMPT.withSessionTimeout(20).withMaxSessions(2), List.of(N1)), plans(
                N2, List.of(register(7, 1)),
                N3, List.of(register(20, 1)),
                N4, List.of(register(30, 1))));
        run(cluster, 35);
        assertEquals(List.of("t=31 SessionExpired[index=4, client=n2, session=2]"), observed(cluster, SessionExpired.class));
        assertEquals("EntryApplied[index=4, term=1, command=register, request=n4#1, duplicate=false, time=31]",
                applied(cluster).get(3));
        assertEquals(2, cluster.subject().liveSessions());
        assertEquals(2, cluster.subject().peakSessions());
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 1));
    }

    private void aCopyIsActivityInItsSession() {
        // ADR-0030 item 2: a copy of a registration whose session is open is activity there, like a duplicate request
        // (ADR-0023, item 7). A timeout of 20: n2 registers at 7 (index 2, time 8) and sends a copy at 20 (index 3, time
        // 21). n3's registration at 35 (index 4, time 36) then expires nothing: session 2 was last active at 21, not
        // before 36 - 20 = 16. Had the copy not counted, session 2 (active at 8) would expire there.
        var cluster = cluster(4, new RaftNode(PROMPT.withSessionTimeout(20), List.of(N1)), plans(
                N2, List.of(register(7, 1), register(20, 1)),
                N3, List.of(register(35, 1))));
        run(cluster, 40);
        assertEquals("EntryApplied[index=3, term=1, command=register, request=n2#1, duplicate=true, time=21]",
                applied(cluster).get(2));
        assertEquals("EntryApplied[index=4, term=1, command=register, request=n3#1, duplicate=false, time=36]",
                applied(cluster).get(3));
        assertEquals(List.of(), observed(cluster, SessionExpired.class));
        assertEquals(2, cluster.subject().liveSessions());
        assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 1));
    }

    private void monitorChecksRegistrationsAndEvictions() {
        // The traces: the no-op at 1; n6 registers at 2 (session 2), n7 at 3 (session 3); n6 writes in session 2 at 4;
        // a copy of n6's registration at 5 (session 2's latest entry is now 5); n8 registers at 6.
        var noop = new EntryApplied(1, 1, RaftNode.NOOP);
        var n6 = new NodeId(6);
        var n7 = new NodeId(7);
        var register6 = new EntryApplied(2, 1, RaftNode.REGISTER, new RequestId(n6, 1), false);
        var register7 = new EntryApplied(3, 1, RaftNode.REGISTER, new RequestId(n7, 1), false);
        var write6 = new EntryApplied(4, 1, "x=1", new RequestId(n6, 2, 0, 2), false);
        var copy = new EntryApplied(5, 1, RaftNode.REGISTER, new RequestId(n6, 1), true);
        var register8 = new EntryApplied(6, 1, RaftNode.REGISTER, new RequestId(new NodeId(8), 1), false);
        // Fine: the copy is a duplicate while session 2 is open; session 3, the least recently used, is evicted just
        // before a registration that opens a session.
        var fine = List.of(at(1, 1, noop), at(2, 1, register6), at(3, 1, register7), at(4, 1, write6), at(5, 1, copy),
                at(6, 1, new SessionExpired(6, n7, 3, true)), at(6, 1, register8));
        assertEquals(List.of(), RaftInvariants.violations(fine, 3));
        // A second session for one registration while the first is open.
        var reopened = new EntryApplied(5, 1, RaftNode.REGISTER, new RequestId(n6, 1), false);
        assertEquals(List.of("t=5 n1: opened session 5 for registration n6#1 while session 2, which it opened, was open"),
                RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register6), at(3, 1, register7), at(4, 1, write6),
                        at(5, 1, reopened)), 3));
        // A registration ignored as a copy with no session of it open.
        assertEquals(List.of("t=3 n1: ignored registration n7#1 at index 3 with no session it opened open"),
                RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register6),
                        at(3, 1, new EntryApplied(3, 1, RaftNode.REGISTER, new RequestId(n7, 1), true))), 3));
        // Evicting session 2 (latest 5) while session 3 (latest 3) is open.
        assertEquals(List.of("t=6 n1: evicted session 2 before index 6 while session 3 was less recently used"),
                RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register6), at(3, 1, register7), at(4, 1, write6),
                        at(5, 1, copy), at(6, 1, new SessionExpired(6, n6, 2, true)), at(6, 1, register8)), 3));
        // Evicting before an entry that opens no session.
        assertEquals(List.of("t=6 n1: evicted sessions [3] before index 6, which opens no session"),
                RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register6), at(3, 1, register7), at(4, 1, write6),
                        at(5, 1, copy), at(6, 1, new SessionExpired(6, n7, 3, true)),
                        at(6, 1, new EntryApplied(6, 1, "y=1"))), 3));
        // Evicting before a copy of a registration, which opens no session either.
        assertEquals(List.of("t=5 n1: evicted sessions [3] before index 5, which opens no session"),
                RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register6), at(3, 1, register7), at(4, 1, write6),
                        at(5, 1, new SessionExpired(5, n7, 3, true)), at(5, 1, copy)), 3));
        // A registration answered as expired: a registration names no session, so it is never expired.
        assertEquals(List.of("t=3 n1: answered registration n7#1 at index 3 as expired"),
                RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register6), at(3, 1,
                        new EntryApplied(3, 1, RaftNode.REGISTER, new RequestId(n7, 1), false, null, true, 0))), 3));
        // A server restored past a copy: the copy's index names no session. n2 restores index 4 and then runs a request
        // in "session 3", the copy's index; only session 2 is open.
        var copyAt3 = new EntryApplied(3, 1, RaftNode.REGISTER, new RequestId(n6, 1), true);
        assertEquals(List.of("t=6 n2: executed request n6#2, session=3 at index 5 in session 3, which was not open"),
                RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register6), at(3, 1, copyAt3),
                        at(4, 1, new EntryApplied(4, 1, "y=1")), at(5, 2, new SnapshotRestored(4, 1)),
                        at(6, 2, new EntryApplied(5, 1, "x=1", new RequestId(n6, 2, 0, 3), false))), 3));
        // Two servers deciding differently on one registration: n1 expired session 2 by time and opened another for
        // n6#1 at index 5; n2 expired it too, but ignored the same entry as a copy.
        assertEquals(List.of("t=12 n2: ignored registration n6#1 at index 5 with no session it opened open",
                "t=12 n2: ignored registration n6#1 at index 5 where the first node to apply it opened one"),
                RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register6), at(3, 1, register7), at(4, 1, write6),
                        at(5, 1, new SessionExpired(5, n6, 2)), at(5, 1, reopened),
                        at(8, 2, noop), at(9, 2, register6), at(10, 2, register7), at(11, 2, write6),
                        at(12, 2, new SessionExpired(5, n6, 2)), at(12, 2, copy)), 3));
        // Two servers removing one session before one index, n1 evicting it and n2 expiring it by time.
        assertEquals(List.of("t=12 n2: expired sessions [3] before index 6 where [3 (evicted)] were expired before"),
                RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register6), at(3, 1, register7), at(4, 1, write6),
                        at(5, 1, copy), at(6, 1, new SessionExpired(6, n7, 3, true)), at(6, 1, register8),
                        at(7, 2, noop), at(8, 2, register6), at(9, 2, register7), at(10, 2, write6), at(11, 2, copy),
                        at(12, 2, new SessionExpired(6, n7, 3)), at(12, 2, register8)), 3));
    }

    private void valuesPrintOnlyWhatIsSetAndRejectWhatCannotBe() {
        var n6 = new NodeId(6);
        assertEquals("SessionExpired[index=5, client=n6, session=2]", new SessionExpired(5, n6, 2).toString());
        assertEquals(new SessionExpired(5, n6, 2, false), new SessionExpired(5, n6, 2));
        assertEquals("SessionExpired[index=5, client=n6, session=2, evicted=true]",
                new SessionExpired(5, n6, 2, true).toString());
        assertEquals("n6#4:<2,2-3@9 last=12", new RegisteredSession(n6, 4, new TreeSet<>(List.of(2L, 3L)), 2, 9, 12)
                .toString());
        assertEquals(0, new RaftConfig(6, 6, 4).maxSessions());
        assertEquals(0, new RaftConfig(6, 6, 4, false, false, 0, false, 0, 0, false).maxSessions());
        assertEquals(4, new RaftConfig(6, 6, 4).withMaxSessions(4).withPreVote(true).withCheckQuorum(true)
                .withSnapshotThreshold(3).withVoteLease(true).withSessionTimeout(9).withLeaseBound(1100).withBatchReads(true)
                .maxSessions());
        assertThrows(IllegalArgumentException.class, () -> new RaftConfig(6, 6, 4).withMaxSessions(-1));
        assertEquals(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP, false),
                new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP));
        assertTrue(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP).withRetries(true).retried());
        assertFalse(new SessionPolicy(5, SessionPolicy.AfterExpiry.STOP, true).withRetries(false).retried());
        // A session's latest entry lies between its registration and the snapshot's index: not past index 3, and not
        // before session 3's own registration.
        assertThrows(IllegalArgumentException.class, () -> Snapshot.of(3, 1, Map.of(), Map.of(), Map.of(),
                Map.of(2L, new RegisteredSession(n6, 1, new TreeSet<>(), 0, 0, 4)), 0, null));
        assertThrows(IllegalArgumentException.class, () -> Snapshot.of(4, 1, Map.of(), Map.of(), Map.of(),
                Map.of(3L, new RegisteredSession(n6, 1, new TreeSet<>(), 0, 0, 2)), 0, null));
        assertEquals(3L, Snapshot.of(4, 1, Map.of(), Map.of(), Map.of(),
                Map.of(3L, new RegisteredSession(n6, 1, new TreeSet<>(), 0, 0, 3)), 0, null).registered().get(3L).lastIndex());
    }
}
