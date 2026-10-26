package chronos.consensus;

import chronos.consensus.RaftNodeTest.Cluster;
import chronos.consensus.RaftNodeTest.Planned;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Observation;
import chronos.network.TraceEvent;
import java.util.ArrayList;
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
 * ADR-0023: registered sessions and their expiry by the log's time, on one real RaftNode (n1) with
 * scripted clients and peers, and the monitor's session checks over hand-built traces.
 */
public final class SessionExpiryTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);
    /** n1 times out exactly 6 ticks after any reset and heartbeats every 4 ticks as leader. */
    private static final RaftConfig PROMPT = new RaftConfig(6, 6, 4);
    /** n1 times out after 50 ticks at the earliest: it follows a scripted leader. */
    private static final RaftConfig FOLLOWING = new RaftConfig(50, 60, 10);

    public static List<TestCase> cases() {
        var suite = new SessionExpirySuite();
        return List.of(
                new TestCase("SessionExpiryTest.registeredSessionsRunOnlyWhileOpenAndExpireByTheLogsTime", suite::registeredSessionsRunOnlyWhileOpenAndExpireByTheLogsTime),
                new TestCase("SessionExpiryTest.withoutATimeoutEntriesHaveNoTimeAndNoSessionExpires", suite::withoutATimeoutEntriesHaveNoTimeAndNoSessionExpires),
                new TestCase("SessionExpiryTest.aFollowerExpiresByTheEntriesTimesNotItsOwnClock", suite::aFollowerExpiresByTheEntriesTimesNotItsOwnClock),
                new TestCase("SessionExpiryTest.nonLeadersRefuseRegistrationsWithTheirHint", suite::nonLeadersRefuseRegistrationsWithTheirHint),
                new TestCase("SessionExpiryTest.snapshotsKeepRegisteredSessionsAndTheirActivity", suite::snapshotsKeepRegisteredSessionsAndTheirActivity),
                new TestCase("SessionExpiryTest.sessionsExpireTogetherAndKeepTheirNumbers", suite::sessionsExpireTogetherAndKeepTheirNumbers),
                new TestCase("SessionExpiryTest.monitorChecksSessionRecords", suite::monitorChecksSessionRecords),
                new TestCase("SessionExpiryTest.sessionValuesPrintOnlyWhatIsSetAndRejectWhatCannotBe", suite::sessionValuesPrintOnlyWhatIsSetAndRejectWhatCannotBe)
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

    /** n1 as the only member: it leads from t=6 and commits each entry as it appends it. */
    private static RaftNode alone(RaftConfig config) {
        return new RaftNode(config, List.of(N1));
    }

    private static Planned request(long at, long sequence, String command, long session) {
        return new Planned(at, N1, new ClientRequest(sequence, command, 0, session));
    }

    private static void run(Cluster cluster, long until) {
        cluster.network().runUntil(new SimTime(until), 10_000);
    }

    /** n1's applied entries, rendered without their time of observation. */
    private static List<String> applied(Cluster cluster) {
        return observed(cluster, EntryApplied.class).stream().map(line -> line.substring(line.indexOf(' ') + 1)).toList();
    }

    private static TraceEvent at(long tick, int node, Observation observation) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(node), observation);
    }

    /** The scripted clients of the first two cases: n2 registers and works, n3 borrows and invents sessions. */
    private static Map<NodeId, List<Planned>> clients() {
        return plans(
                N2, List.of(new Planned(7, N1, new RegisterClient(1)),
                        request(9, 2, "x=1", 2),
                        request(11, 2, "x=1", 2),
                        request(20, 3, RaftNode.KEEPALIVE, 2),
                        request(43, 4, "w=1", 2)),
                N3, List.of(request(13, 1, "y=1", 2),
                        request(15, 2, "y=2", 7),
                        request(40, 3, "z=1", 0),
                        request(41, 4, "z=2", 0)));
    }

    private static final class SessionExpirySuite {
        private void registeredSessionsRunOnlyWhileOpenAndExpireByTheLogsTime() {
            // n1 leads alone from t=6 (no-op at index 1). n2's registration reaches it at t=8: index 2 opens session
            // 2, at time 8. Its x=1 (index 3, t=10) runs, and its copy (index 4, t=12) is a duplicate, which still
            // counts as activity. n3 cannot use n2's session (index 5) or one never opened (index 6). n2's
            // keep-alive at t=21 (index 7) runs, changes nothing, and makes 21 its last activity. With a timeout of
            // 20, the entry of time 41 (index 8) expires nothing; the one of time 42 (index 9) expires session 2
            // first, so n2's w=1 (index 10) does not run, and n1 says so.
            var cluster = cluster(3, alone(PROMPT.withSessionTimeout(20)), clients());
            run(cluster, 41);
            assertEquals(1, cluster.subject().liveSessions());
            run(cluster, 50);
            assertEquals(List.of(
                    "EntryApplied[index=1, term=1, command=noop, time=6]",
                    "EntryApplied[index=2, term=1, command=register, request=n2#1, duplicate=false, time=8]",
                    "EntryApplied[index=3, term=1, command=x=1, request=n2#2, session=2, duplicate=false, time=10]",
                    "EntryApplied[index=4, term=1, command=x=1, request=n2#2, session=2, duplicate=true, time=12]",
                    "EntryApplied[index=5, term=1, command=y=1, request=n3#1, session=2, duplicate=false, expired=true, time=14]",
                    "EntryApplied[index=6, term=1, command=y=2, request=n3#2, session=7, duplicate=false, expired=true, time=16]",
                    "EntryApplied[index=7, term=1, command=keepalive, request=n2#3, session=2, duplicate=false, time=21]",
                    "EntryApplied[index=8, term=1, command=z=1, request=n3#3, duplicate=false, time=41]",
                    "EntryApplied[index=9, term=1, command=z=2, request=n3#4, duplicate=false, time=42]",
                    "EntryApplied[index=10, term=1, command=w=1, request=n2#4, session=2, duplicate=false, expired=true, time=44]"),
                    applied(cluster));
            assertEquals(List.of("t=42 SessionExpired[index=9, client=n2, session=2]"),
                    observed(cluster, SessionExpired.class));
            assertEquals(0, cluster.subject().liveSessions());
            assertEquals(List.of("t=9 RegisterReply[sequence=1, session=2, leaderHint=n1]"),
                    receivedOfKind(cluster, N2, "RegisterReply"));
            assertEquals(List.of("t=11 ClientReply[sequence=2, applied=true, leaderHint=n1]",
                    "t=13 ClientReply[sequence=2, applied=true, leaderHint=n1]",
                    "t=22 ClientReply[sequence=3, applied=true, leaderHint=n1]",
                    "t=45 ClientReply[sequence=4, applied=false, leaderHint=n1, expired=true]"),
                    receivedOfKind(cluster, N2, "ClientReply"));
            assertEquals(List.of("t=15 ClientReply[sequence=1, applied=false, leaderHint=n1, expired=true]",
                    "t=17 ClientReply[sequence=2, applied=false, leaderHint=n1, expired=true]",
                    "t=42 ClientReply[sequence=3, applied=true, leaderHint=n1]",
                    "t=43 ClientReply[sequence=4, applied=true, leaderHint=n1]"),
                    receivedOfKind(cluster, N3, "ClientReply"));
            // Only what ran is in the state machine: the keep-alive too, which sets no key.
            assertEquals(List.of(RaftNode.NOOP, RaftNode.REGISTER, "x=1", RaftNode.KEEPALIVE, "z=1", "z=2"),
                    cluster.subject().appliedCommands());
            assertEquals("1", cluster.subject().value("x"));
            assertEquals(null, cluster.subject().value("y"));
            assertEquals(null, cluster.subject().value("w"));
            assertEquals("LogEntry[term=1, command=register, request=n2#1, time=8]",
                    cluster.subject().log().get(1).toString());
            assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 1));
        }

        private void withoutATimeoutEntriesHaveNoTimeAndNoSessionExpires() {
            // The same clients without a timeout: no entry has a time, nothing expires, and w=1 runs in session 2.
            // Registration and the session checks work all the same.
            var cluster = cluster(3, alone(PROMPT), clients());
            run(cluster, 50);
            assertEquals(List.of(), observed(cluster, SessionExpired.class));
            List<String> applied = applied(cluster);
            assertEquals("EntryApplied[index=2, term=1, command=register, request=n2#1, duplicate=false]",
                    applied.get(1));
            assertEquals("EntryApplied[index=5, term=1, command=y=1, request=n3#1, session=2, duplicate=false, "
                    + "expired=true]", applied.get(4));
            assertEquals("EntryApplied[index=10, term=1, command=w=1, request=n2#4, session=2, duplicate=false]",
                    applied.get(9));
            assertEquals(1, cluster.subject().liveSessions());
            assertEquals("LogEntry[term=1, command=register, request=n2#1]", cluster.subject().log().get(1).toString());
            assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 1));
        }

        private void aFollowerExpiresByTheEntriesTimesNotItsOwnClock() {
            // n2 leads term 1 and sends n1, at t=1, entries stamped by its own clock: n3's registration at time 2, a
            // write of n3's at time 5, and an entry of time 16. Committed at t=31, they apply at once, long after
            // n1's own clock passed 16: with a timeout of 10, session 2 lasts until the entry of time 16 (5 < 6).
            var entries = List.of(new LogEntry(1, RaftNode.NOOP).at(1),
                    new LogEntry(1, RaftNode.REGISTER, new RequestId(N3, 1)).at(2),
                    new LogEntry(1, "a=1", new RequestId(N3, 2, 0, 2)).at(5),
                    new LogEntry(1, "b=1").at(15),
                    new LogEntry(1, "c=1").at(16),
                    new LogEntry(1, "d=1", new RequestId(N3, 3, 0, 2)).at(17));
            var cluster = cluster(3, new RaftNode(FOLLOWING.withSessionTimeout(10), List.of(N1, N2)), plans(
                    N2, List.of(new Planned(1, N1, new RaftMessage.AppendEntries(1, 0, 0, entries, 0)),
                            new Planned(30, N1, new RaftMessage.AppendEntries(1, 6, 1, List.of(), 6)))));
            run(cluster, 35);
            assertEquals(List.of("t=31 SessionExpired[index=5, client=n3, session=2]"),
                    observed(cluster, SessionExpired.class));
            assertEquals("EntryApplied[index=6, term=1, command=d=1, request=n3#3, session=2, duplicate=false, "
                    + "expired=true, time=17]", applied(cluster).get(5));
            // Only the leader that appended an entry answers its client: n1 sends n3 nothing.
            assertEquals(List.of(), receivedOfKind(cluster, N3, "ClientReply"));
            assertEquals(List.of(), receivedOfKind(cluster, N3, "RegisterReply"));
        }

        private void nonLeadersRefuseRegistrationsWithTheirHint() {
            // A follower of n2 refuses with n2 as the hint; before it knows a leader, with none.
            var cluster = cluster(4, new RaftNode(FOLLOWING, List.of(N1, N2)), plans(
                    N2, List.of(new Planned(5, N1, new RaftMessage.AppendEntries(1, 0, 0, List.of(), 0))),
                    N3, List.of(new Planned(2, N1, new RegisterClient(1)), new Planned(7, N1, new RegisterClient(2)))));
            run(cluster, 10);
            assertEquals(List.of("t=4 RegisterReply[sequence=1, session=0, leaderHint=null]",
                    "t=9 RegisterReply[sequence=2, session=0, leaderHint=n2]"),
                    receivedOfKind(cluster, N3, "RegisterReply"));
            // A transferring leader refuses too, with its target as the hint.
            var transferring = cluster(3, new RaftNode(PROMPT, List.of(N1, N2)), plans(
                    N2, List.of(new Planned(6, N1, new RaftMessage.VoteReply(1, true))),
                    N3, List.of(new Planned(8, N1, new RegisterClient(1)))));
            transferring.network().scheduleInput(new SimTime(8), N1, new TransferLeadership(N2));
            run(transferring, 11);
            assertEquals(List.of("t=10 RegisterReply[sequence=1, session=0, leaderHint=n2]"),
                    receivedOfKind(transferring, N3, "RegisterReply"));
            // A server never registers: that is a programming error, not a client to answer.
            var confused = cluster(2, new RaftNode(PROMPT, List.of(N1, N2)), plans(
                    N2, List.of(new Planned(1, N1, new RegisterClient(1)))));
            assertThrows(IllegalArgumentException.class, () -> run(confused, 3));
        }

        private void snapshotsKeepRegisteredSessionsAndTheirActivity() {
            // With a threshold of 3, n1 compacts after index 3 (n2's write at time 10): the snapshot keeps session 2,
            // its number, and its last activity. A crash at t=12 and recovery at t=13 restore it; n1 leads again
            // at t=19 and appends a no-op of time 19, which expires nothing (10 >= 19 - 20). n2's request at t=40
            // (time 41) expires the session first.
            var config = PROMPT.withSessionTimeout(20).withSnapshotThreshold(3);
            var cluster = cluster(3, alone(config), plans(
                    N2, List.of(new Planned(7, N1, new RegisterClient(1)), request(9, 2, "x=1", 2),
                            request(40, 3, "y=1", 2))));
            cluster.network().scheduleCrash(new SimTime(12), N1);
            cluster.network().scheduleRecover(new SimTime(13), N1);
            run(cluster, 9);
            assertEquals(java.util.Optional.empty(), cluster.subject().snapshot());
            run(cluster, 45);
            Snapshot snapshot = cluster.subject().snapshot().orElseThrow();
            // The snapshot keeps the time of its last entry, x=1's (ADR-0024).
            assertEquals("Snapshot[index=3, term=1, values={x=1}, sessions={}, registered={2=n2#1:2@10 last=3}, "
                    + "executed=3, time=10]", snapshot.toString());
            assertEquals(List.of("t=13 SnapshotRestored[index=3, term=1]"), observed(cluster, SnapshotRestored.class));
            assertEquals(List.of("t=41 SessionExpired[index=5, client=n2, session=2]"),
                    observed(cluster, SessionExpired.class));
            assertEquals(List.of(), RaftInvariants.violations(cluster.network().trace(), 1));
            // Without a snapshot, a recovery forgets the sessions and opens them again as it applies the log.
            var replayed = cluster(3, alone(PROMPT.withSessionTimeout(20)), plans(
                    N2, List.of(new Planned(7, N1, new RegisterClient(1)), request(9, 2, "x=1", 2))));
            replayed.network().scheduleCrash(new SimTime(12), N1);
            replayed.network().scheduleRecover(new SimTime(13), N1);
            run(replayed, 30);
            assertEquals(1, replayed.subject().liveSessions());
            assertEquals(List.of(), RaftInvariants.violations(replayed.network().trace(), 1));
        }

        private void sessionsExpireTogetherAndKeepTheirNumbers() {
            var n6 = new NodeId(6);
            var n7 = new NodeId(7);
            var sessions = new Sessions();
            sessions.open(3, new RequestId(n6, 1), 10);
            sessions.open(5, new RequestId(n7, 1), 12);
            assertEquals(Sessions.Verdict.RUNS, sessions.execute(new RequestId(n6, 2, 0, 3), 14, 6));
            assertEquals(Sessions.Verdict.DUPLICATE, sessions.execute(new RequestId(n6, 2, 0, 3), 15, 7));
            assertEquals(Sessions.Verdict.RUNS, sessions.execute(new RequestId(n6, 4, 3, 3), 16, 8));
            assertEquals("{3=n6#1:<3,4@16 last=8, 5=n7#1:@12 last=5}", sessions.registered().toString());
            assertEquals(2, sessions.live());
            assertEquals(1, sessions.largest());
            // The same client in the implicit session is another session.
            assertEquals(Sessions.Verdict.RUNS, sessions.execute(new RequestId(n6, 2), 17, 9));
            // A timeout of 0 never expires; otherwise, sessions last active before time - timeout go, in order.
            assertEquals(Map.of(), sessions.expire(1000, 0));
            assertEquals(Map.of(), sessions.expire(22, 10));
            assertEquals("{5=n7}", sessions.expire(23, 10).toString());
            assertEquals(Sessions.Verdict.EXPIRED, sessions.execute(new RequestId(n7, 1, 0, 5), 23, 10));
            assertEquals(Sessions.Verdict.EXPIRED, sessions.execute(new RequestId(n7, 1, 0, 3), 23, 11));
            assertThrows(IllegalStateException.class, () -> sessions.open(3, new RequestId(n7, 2), 23));
            // A duplicate is activity too (ADR-0023, item 7): last active at 30, the session outlives time 40.
            var active = new Sessions();
            active.open(3, new RequestId(n6, 1), 10);
            assertEquals(Sessions.Verdict.RUNS, active.execute(new RequestId(n6, 2, 0, 3), 14, 4));
            assertEquals(Sessions.Verdict.DUPLICATE, active.execute(new RequestId(n6, 2, 0, 3), 30, 5));
            assertEquals(Map.of(), active.expire(40, 10));
            assertEquals("{3=n6}", active.expire(41, 10).toString());
            var snapshot = Snapshot.of(9, 1, Map.of(), sessions.executed(), sessions.floors(), sessions.registered(), 6,
                    null);
            var loaded = new Sessions();
            loaded.load(snapshot);
            assertEquals(sessions.registered(), loaded.registered());
            assertEquals(Sessions.Verdict.DUPLICATE, loaded.execute(new RequestId(n6, 4, 0, 3), 30, 12));
            assertEquals("{3=n6}", loaded.expire(41, 10).toString());
            loaded.clear();
            assertEquals(0, loaded.live());
            assertEquals(Map.of(), loaded.executed());
            // Clearing forgets registered sessions too: the same one may open again.
            var cleared = new Sessions();
            cleared.open(2, new RequestId(n6, 1), 1);
            cleared.clear();
            assertEquals(0, cleared.live());
            cleared.open(2, new RequestId(n6, 1), 1);
            assertEquals(1, cleared.live());
        }

        private void monitorChecksSessionRecords() {
            var register = new EntryApplied(2, 1, RaftNode.REGISTER, new RequestId(new NodeId(6), 1), false);
            var inSession = new EntryApplied(3, 1, "x=1", new RequestId(new NodeId(6), 2, 0, 2), false);
            var expired = EntryApplied.of(3, new LogEntry(1, "x=1", new RequestId(new NodeId(6), 2, 0, 2)), false, true);
            var noop = new EntryApplied(1, 1, RaftNode.NOOP);
            // Fine: open, run, then expire just before index 4, on two servers alike.
            var fine = List.of(at(1, 1, noop), at(2, 1, register), at(3, 1, inSession),
                    at(4, 1, new SessionExpired(4, new NodeId(6), 2)), at(4, 1, new EntryApplied(4, 1, "y=1")),
                    at(5, 2, noop), at(5, 2, register), at(5, 2, inSession),
                    at(6, 2, new SessionExpired(4, new NodeId(6), 2)), at(6, 2, new EntryApplied(4, 1, "y=1")));
            assertEquals(List.of(), RaftInvariants.violations(fine, 3));
            // A request run in a session never opened, and one answered as expired in an open session.
            assertEquals(List.of("t=3 n1: executed request n6#2, session=2 at index 3 in session 2, which was not open"),
                    RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, new EntryApplied(2, 1, "y=1")),
                            at(3, 1, inSession)), 3));
            assertEquals(List.of("t=3 n1: answered request n6#2, session=2 at index 3 as expired in open session 2"),
                    RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register), at(3, 1, expired)), 3));
            // A session is open only for the client that registered it.
            var borrowed = new EntryApplied(3, 1, "x=1", new RequestId(new NodeId(7), 2, 0, 2), false);
            assertEquals(List.of("t=3 n1: executed request n7#2, session=2 at index 3 in session 2, which was not open"),
                    RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register), at(3, 1, borrowed)), 3));
            // A request run after its session expired there; an implicit request answered as expired.
            var afterExpiry = List.of(at(1, 1, noop), at(2, 1, register), at(3, 1, new SessionExpired(3, new NodeId(6), 2)),
                    at(3, 1, inSession));
            assertEquals(List.of("t=3 n1: executed request n6#2, session=2 at index 3 in session 2, which was not open"),
                    RaftInvariants.violations(afterExpiry, 3));
            var implicit = EntryApplied.of(2, new LogEntry(1, "x=1", new RequestId(new NodeId(6), 1)), false, true);
            assertEquals(List.of("t=2 n1: answered request n6#1 at index 2 as expired in its implicit session"),
                    RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, implicit)), 3));
            // Two servers expiring different sessions at one index, and an expiry of a session not open there.
            var differ = List.of(at(1, 1, noop), at(2, 1, register), at(3, 1, new SessionExpired(3, new NodeId(6), 2)),
                    at(3, 1, new EntryApplied(3, 1, "y=1")),
                    at(4, 2, noop), at(4, 2, register), at(5, 2, new EntryApplied(3, 1, "y=1")));
            assertEquals(List.of("t=5 n2: expired sessions [] before index 3 where [2] were expired before"),
                    RaftInvariants.violations(differ, 3));
            assertEquals(List.of("t=2 n1: expired session 1, which was not open"),
                    RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, new SessionExpired(2, new NodeId(6), 1)),
                            at(2, 1, new EntryApplied(2, 1, "y=1"))), 3));
            assertEquals(List.of("t=2 n1: expired session 2 before index 5 but its next index was 3"),
                    RaftInvariants.violations(List.of(at(1, 1, noop), at(2, 1, register),
                            at(2, 1, new SessionExpired(5, new NodeId(6), 2))), 3));
            // A recovery forgets the node's sessions; a restored snapshot reopens those registered up to it and
            // not expired there.
            var recovered = new ArrayList<TraceEvent>(List.of(at(1, 1, noop), at(2, 1, register)));
            recovered.add(new TraceEvent.Recovered(new SimTime(3), new NodeId(1)));
            recovered.add(at(4, 1, new SnapshotRestored(2, 1)));
            recovered.add(at(5, 1, inSession));
            assertEquals(List.of(), RaftInvariants.violations(recovered, 3));
            // Without a snapshot the recovered node has opened nothing until it applies the registration again.
            var replayed = new ArrayList<TraceEvent>(recovered.subList(0, 3));
            replayed.add(at(4, 1, noop));
            replayed.add(at(5, 1, new EntryApplied(2, 1, "x=1", new RequestId(new NodeId(6), 2, 0, 2), false)));
            assertEquals(List.of("t=5 n1: executed request n6#2, session=2 at index 2 in session 2, which was not open",
                    "t=5 n1: applied LogEntry[term=1, command=x=1, request=n6#2, session=2] at index 2 where "
                            + "LogEntry[term=1, command=register, request=n6#1] was applied before"),
                    RaftInvariants.violations(replayed, 3));
            var restoredAfterExpiry = new ArrayList<TraceEvent>(afterExpiry.subList(0, 3));
            restoredAfterExpiry.add(at(3, 1, new EntryApplied(3, 1, "y=1")));
            restoredAfterExpiry.add(new TraceEvent.Recovered(new SimTime(4), new NodeId(1)));
            restoredAfterExpiry.add(at(5, 1, new SnapshotRestored(3, 1)));
            restoredAfterExpiry.add(at(6, 1, new EntryApplied(4, 1, "z=1", new RequestId(new NodeId(6), 3, 0, 2), false)));
            // A server restored past an expiry has nothing pending before the next index, like the one that expired
            // the session and then applied that index: n1 expires session 2 before index 3, n2 restores at 3.
            var pastExpiry = new ArrayList<TraceEvent>(afterExpiry.subList(0, 3));
            pastExpiry.add(at(3, 1, new EntryApplied(3, 1, "y=1")));
            pastExpiry.add(at(4, 1, new EntryApplied(4, 1, "z=1")));
            pastExpiry.add(at(5, 2, new SnapshotRestored(3, 1)));
            pastExpiry.add(at(6, 2, new EntryApplied(4, 1, "z=1")));
            assertEquals(List.of(), RaftInvariants.violations(pastExpiry, 3));
            assertEquals(List.of("t=6 n1: executed request n6#3, session=2 at index 4 in session 2, which was not open"),
                    RaftInvariants.violations(restoredAfterExpiry, 3));
        }

        private void sessionValuesPrintOnlyWhatIsSetAndRejectWhatCannotBe() {
            var n6 = new NodeId(6);
            assertEquals("n6#3, session=2, floor=1", new RequestId(n6, 3, 1, 2).toString());
            assertEquals("n6#3, session=2", new RequestId(n6, 3, 1, 2).identity().toString());
            assertTrue(new RequestId(n6, 3, 0, 1).compareTo(new RequestId(n6, 2, 0, 2)) < 0);
            assertEquals("ClientRequest[sequence=4, command=keepalive, session=2, floor=1]",
                    new ClientRequest(4, RaftNode.KEEPALIVE, 1, 2).toString());
            assertEquals("ClientRequest[sequence=4, command=x=1]", new ClientRequest(4, "x=1").toString());
            assertEquals("ClientReply[sequence=4, applied=false, leaderHint=n1, expired=true]",
                    ClientReply.sessionExpired(4, N1).toString());
            assertEquals("ClientReply[sequence=4, applied=true, leaderHint=n1]", new ClientReply(4, true, N1).toString());
            assertTrue(new RegisterReply(1, 5, N1).registered());
            assertFalse(new RegisterReply(1, 0, null).registered());
            assertEquals("LogEntry[term=2, command=x=1, time=7]", new LogEntry(2, "x=1").at(7).toString());
            assertEquals(0, new RaftConfig(6, 6, 4).sessionTimeout());
            assertEquals(30, new RaftConfig(6, 6, 4).withSessionTimeout(30).withPreVote(true).withCheckQuorum(true)
                    .withSnapshotThreshold(3).withVoteLease(true).sessionTimeout());
            assertEquals("n6#1:<2,2-3@9 last=4", new RegisteredSession(n6, 1, new TreeSet<>(List.of(2L, 3L)), 2, 9, 4)
                    .toString());
            assertEquals("n6#1: last=2", new RegisteredSession(n6, 1, new TreeSet<>(), 0, 0, 2).toString());
            assertTrue(RaftNode.serverMade(RaftNode.NOOP) && RaftNode.serverMade(RaftNode.CONFIG)
                    && RaftNode.serverMade(RaftNode.REGISTER));
            assertFalse(RaftNode.serverMade(RaftNode.KEEPALIVE) || RaftNode.serverMade("x=1"));
            // What cannot be.
            assertThrows(IllegalArgumentException.class, () -> new RequestId(n6, 1, 0, -1));
            assertThrows(IllegalArgumentException.class, () -> new ClientRequest(1, "x=1", 0, -1));
            assertThrows(IllegalArgumentException.class, () -> new ClientRequest(1, RaftNode.KEEPALIVE));
            assertThrows(IllegalArgumentException.class, () -> new ClientRequest(1, RaftNode.REGISTER, 0, 2));
            assertThrows(IllegalArgumentException.class, () -> new ClientRequest(1, RaftNode.NOOP));
            assertThrows(IllegalArgumentException.class, () -> new ClientRequest(1, RaftNode.CONFIG));
            assertThrows(IllegalArgumentException.class, () -> new ClientReply(1, true, N1, true));
            assertThrows(IllegalArgumentException.class, () -> new ClientReply(1, false, null, true));
            assertThrows(IllegalArgumentException.class, () -> new RegisterClient(0));
            assertThrows(IllegalArgumentException.class, () -> new RegisterReply(0, 1, N1));
            assertThrows(IllegalArgumentException.class, () -> new RegisterReply(1, -1, N1));
            assertThrows(IllegalArgumentException.class, () -> new RegisterReply(1, 2, null));
            assertThrows(IllegalArgumentException.class, () -> new LogEntry(1, RaftNode.REGISTER));
            assertThrows(IllegalArgumentException.class, () -> new LogEntry(1, RaftNode.REGISTER,
                    new RequestId(n6, 1, 0, 2)));
            assertThrows(IllegalArgumentException.class, () -> new LogEntry(1, RaftNode.KEEPALIVE, new RequestId(n6, 1)));
            assertThrows(IllegalArgumentException.class, () -> new LogEntry(1, "x=1").at(-1));
            assertThrows(IllegalArgumentException.class, () -> new EntryApplied(1, 1, "x=1", null, false, null, true, 0));
            assertThrows(IllegalArgumentException.class, () -> new EntryApplied(1, 1, "x=1", new RequestId(n6, 1), true,
                    null, true, 0));
            assertThrows(IllegalArgumentException.class, () -> new EntryApplied(1, 1, "x=1", null, false, null, false, -1));
            assertThrows(IllegalArgumentException.class, () -> new SessionExpired(3, n6, 3));
            assertThrows(IllegalArgumentException.class, () -> new SessionExpired(3, n6, 0));
            assertThrows(NullPointerException.class, () -> new SessionExpired(3, null, 2));
            assertThrows(IllegalArgumentException.class, () -> new RaftConfig(6, 6, 4).withSessionTimeout(-1));
            assertThrows(IllegalArgumentException.class, () -> new RegisteredSession(n6, 1, new TreeSet<>(List.of(1L)), 2, 0,
                    2));
            assertThrows(IllegalArgumentException.class, () -> new RegisteredSession(n6, 1, new TreeSet<>(List.of(0L)), 0, 0,
                    2));
            assertThrows(IllegalArgumentException.class, () -> new RegisteredSession(n6, 1, new TreeSet<>(), 0, -1, 2));
            assertThrows(IllegalArgumentException.class, () -> new RegisteredSession(n6, 0, new TreeSet<>(), 0, 0, 2));
            assertThrows(IllegalArgumentException.class, () -> new RegisteredSession(n6, 1, new TreeSet<>(), 0, 0, 0));
            // A session named beyond the snapshot is refused as such, before its latest entry is looked at (the v1.19
            // probe: V20, which ADR-0030's check on the latest entry made silent).
            assertEquals("A registered session is named by an index the snapshot covers, not 4",
                    assertThrows(IllegalArgumentException.class, () -> Snapshot.of(3, 1, Map.of(), Map.of(), Map.of(),
                            Map.of(4L, new RegisteredSession(n6, 1, new TreeSet<>(), 0, 0, 4)), 0, null)).getMessage());
        }
    }
}
