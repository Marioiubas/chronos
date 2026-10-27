package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class RaftValuesTest {
    public static List<TestCase> cases() {
        var suite = new RaftValuesTest();
        return List.of(
                new TestCase("RaftValuesTest.logPositionImplementsTheUpToDateRule", suite::logPositionImplementsTheUpToDateRule),
                new TestCase("RaftValuesTest.valuesRejectInvalidFields", suite::valuesRejectInvalidFields),
                new TestCase("RaftValuesTest.monitorAcceptsALegitimateElection", suite::monitorAcceptsALegitimateElection),
                new TestCase("RaftValuesTest.monitorReportsEachFabricatedViolation", suite::monitorReportsEachFabricatedViolation),
                new TestCase("RaftValuesTest.monitorAcceptsOrderedApplyAndRestartAfterRecovery", suite::monitorAcceptsOrderedApplyAndRestartAfterRecovery),
                new TestCase("RaftValuesTest.monitorReportsStateMachineAndApplyOrderViolations", suite::monitorReportsStateMachineAndApplyOrderViolations),
                new TestCase("RaftValuesTest.logMonitorAcceptsConsistentFinalLogs", suite::logMonitorAcceptsConsistentFinalLogs),
                new TestCase("RaftValuesTest.logMonitorReportsEachFabricatedViolation", suite::logMonitorReportsEachFabricatedViolation),
                new TestCase("RaftValuesTest.clientValuesValidateAndPrintAsBeforeWithoutARequest", suite::clientValuesValidateAndPrintAsBeforeWithoutARequest),
                new TestCase("RaftValuesTest.monitorChecksExactlyOnceExecutionPerIncarnation", suite::monitorChecksExactlyOnceExecutionPerIncarnation),
                new TestCase("RaftValuesTest.readValuesValidateAndProbesPrintOnlyWhenSet", suite::readValuesValidateAndProbesPrintOnlyWhenSet),
                new TestCase("RaftValuesTest.readsAreJudgedAgainstAcknowledgedWrites", suite::readsAreJudgedAgainstAcknowledgedWrites),
                new TestCase("RaftValuesTest.transferValuesValidate", suite::transferValuesValidate),
                new TestCase("RaftValuesTest.monitorChecksTransferDiscipline", suite::monitorChecksTransferDiscipline),
                new TestCase("RaftValuesTest.monitorChecksTransferTargets", suite::monitorChecksTransferTargets),
                new TestCase("RaftValuesTest.transfersAreDecidedByWhatHappensFirst", suite::transfersAreDecidedByWhatHappensFirst),
                new TestCase("RaftValuesTest.snapshotValuesValidateCopyAndPrintRanges", suite::snapshotValuesValidateCopyAndPrintRanges),
                new TestCase("RaftValuesTest.monitorChecksSnapshots", suite::monitorChecksSnapshots),
                new TestCase("RaftValuesTest.logMonitorComparesOnlyWhatBothLogsKeep", suite::logMonitorComparesOnlyWhatBothLogsKeep),
                new TestCase("RaftValuesTest.membershipsCountOnlyMembersAndChangeByOneServer", suite::membershipsCountOnlyMembersAndChangeByOneServer),
                new TestCase("RaftValuesTest.membershipValuesValidateAndPrintOnlyWhenSet", suite::membershipValuesValidateAndPrintOnlyWhenSet),
                new TestCase("RaftValuesTest.monitorCountsVotesOverTheLeadersOwnMembership", suite::monitorCountsVotesOverTheLeadersOwnMembership),
                new TestCase("RaftValuesTest.monitorChecksConfigurationDiscipline", suite::monitorChecksConfigurationDiscipline),
                new TestCase("RaftValuesTest.monitorChecksJointConfigurations", suite::monitorChecksJointConfigurations),
                new TestCase("RaftValuesTest.monitorHoldsCNewToItsTermAndFinalLogsToBothHalves", suite::monitorHoldsCNewToItsTermAndFinalLogsToBothHalves),
                new TestCase("RaftValuesTest.logMonitorCountsTheLatestCommittedMembership", suite::logMonitorCountsTheLatestCommittedMembership),
                new TestCase("RaftValuesTest.sessionsCountEverythingBelowTheirFloorAsExecuted", suite::sessionsCountEverythingBelowTheirFloorAsExecuted),
                new TestCase("RaftValuesTest.snapshotsKeepFloorsAndPrintThemFirst", suite::snapshotsKeepFloorsAndPrintThemFirst)
        );
    }

    private void logPositionImplementsTheUpToDateRule() {
        var empty = LogPosition.EMPTY;
        var shortOld = new LogPosition(1, 1);
        var longOld = new LogPosition(5, 1);
        var shortNew = new LogPosition(1, 2);
        assertTrue(empty.isAtLeastAsUpToDateAs(empty));
        assertTrue(shortOld.isAtLeastAsUpToDateAs(empty));
        assertFalse(empty.isAtLeastAsUpToDateAs(shortOld));
        assertTrue(shortNew.isAtLeastAsUpToDateAs(longOld));
        assertFalse(longOld.isAtLeastAsUpToDateAs(shortNew));
        assertTrue(longOld.isAtLeastAsUpToDateAs(shortOld));
        assertFalse(shortOld.isAtLeastAsUpToDateAs(longOld));
        assertTrue(longOld.isAtLeastAsUpToDateAs(new LogPosition(5, 1)));
        assertEquals(empty, LogPosition.lastOf(List.of()));
        assertEquals(new LogPosition(2, 3), LogPosition.lastOf(List.of(new LogEntry(1, "a"), new LogEntry(3, "b"))));
    }

    private void valuesRejectInvalidFields() {
        assertThrows(IllegalArgumentException.class, () -> new LogPosition(0, 1));
        assertThrows(IllegalArgumentException.class, () -> new LogPosition(1, 0));
        assertThrows(IllegalArgumentException.class, () -> new LogPosition(-1, -1));
        assertThrows(IllegalArgumentException.class, () -> new LogEntry(0, "x"));
        assertThrows(NullPointerException.class, () -> new LogEntry(1, null));
        assertThrows(IllegalArgumentException.class, () -> new RaftConfig(10, 20, 10));
        assertThrows(IllegalArgumentException.class, () -> new RaftConfig(10, 9, 5));
        assertThrows(IllegalArgumentException.class, () -> new RaftConfig(10, 20, 0));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.RequestVote(0, 0, 0));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.RequestVote(1, 2, 0));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.VoteReply(-1, true));
        assertThrows(IllegalArgumentException.class,
                () -> new RaftMessage.AppendEntries(1, 0, 0, List.of(), -1));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.AppendReply(1, true, -1));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.PreVote(0, 0, 0));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.PreVote(1, 2, 0));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.PreVoteReply(-1, false));
        assertThrows(IllegalArgumentException.class, () -> new RaftConfig(10, 20, 10, true, true));
        assertEquals(new RaftConfig(10, 20, 5, false, false), new RaftConfig(10, 20, 5));
        // Each switch changes only itself, so the four combinations are independent.
        assertEquals(new RaftConfig(10, 20, 5, true, false), new RaftConfig(10, 20, 5).withPreVote(true));
        assertEquals(new RaftConfig(10, 20, 5, false, true), new RaftConfig(10, 20, 5).withCheckQuorum(true));
        assertEquals(new RaftConfig(10, 20, 5, true, true),
                new RaftConfig(10, 20, 5).withCheckQuorum(true).withPreVote(true));
        assertEquals(new RaftConfig(10, 20, 5, true, false),
                new RaftConfig(10, 20, 5, true, true).withCheckQuorum(false));
        assertThrows(IllegalArgumentException.class, () -> new RaftState(-1, Role.FOLLOWER, null, null));
        var mutable = new ArrayList<LogEntry>(List.of(new LogEntry(1, "a")));
        var append = new RaftMessage.AppendEntries(1, 0, 0, mutable, 0);
        mutable.clear();
        assertEquals(1, append.entries().size());
        var members = List.of(new NodeId(1), new NodeId(2));
        var config = new RaftConfig(10, 20, 5);
        assertThrows(IllegalArgumentException.class, () -> new RaftNode(config, List.of()));
        assertThrows(IllegalArgumentException.class, () -> new RaftNode(config, List.of(new NodeId(1), new NodeId(1))));
        assertThrows(IllegalArgumentException.class,
                () -> new RaftNode(config, members, List.of(new LogEntry(2, "a"), new LogEntry(1, "b"))));
        assertThrows(IllegalArgumentException.class, () -> new EntryApplied(0, 1, "a"));
        assertThrows(IllegalArgumentException.class, () -> new EntryApplied(1, 0, "a"));
        assertThrows(NullPointerException.class, () -> new EntryApplied(1, 1, null));
        assertThrows(IllegalArgumentException.class, () -> new EntryAppended(0, 1, "a"));
        assertThrows(IllegalArgumentException.class, () -> new EntryAppended(1, 0, "a"));
        assertThrows(NullPointerException.class, () -> new ClientCommand(null));
        assertThrows(NullPointerException.class, () -> new CommandRejected(null, null));
    }

    private void monitorAcceptsOrderedApplyAndRestartAfterRecovery() {
        var trace = List.of(
                applied(1, 1, 1, 1, "a"),
                applied(2, 2, 1, 1, "a"),
                applied(3, 1, 2, 1, "b"),
                new TraceEvent.Recovered(new SimTime(4), new NodeId(1)),
                applied(5, 1, 1, 1, "a"),
                applied(6, 1, 2, 1, "b"));
        assertEquals(List.of(), RaftInvariants.violations(trace, 3));
    }

    private void monitorReportsStateMachineAndApplyOrderViolations() {
        assertSingleViolation("applied LogEntry[term=1, command=z] at index 1 where LogEntry[term=1, command=a]",
                List.of(applied(1, 1, 1, 1, "a"), applied(2, 2, 1, 1, "z")));
        assertSingleViolation("applied LogEntry[term=2, command=a] at index 1 where LogEntry[term=1, command=a]",
                List.of(applied(1, 1, 1, 1, "a"), applied(2, 2, 1, 2, "a")));
        assertSingleViolation("applied index 2 but its next index was 1", List.of(applied(1, 1, 2, 1, "b")));
        assertSingleViolation("applied index 1 but its next index was 2",
                List.of(applied(1, 1, 1, 1, "a"), applied(2, 1, 1, 1, "a")));
        // A recovery of another node does not restart this one.
        assertSingleViolation("applied index 1 but its next index was 2", List.of(applied(1, 1, 1, 1, "a"),
                new TraceEvent.Recovered(new SimTime(2), new NodeId(2)), applied(3, 1, 1, 1, "a")));
    }

    private void logMonitorAcceptsConsistentFinalLogs() {
        var logs = logs(List.of(e(1, "a"), e(1, "b")), List.of(e(1, "a"), e(1, "b")), List.of(e(1, "a"), e(2, "x")));
        var trace = List.of(
                state(1, 1, 1, Role.LEADER, 1, 1),
                applied(2, 1, 1, 1, "a"),
                applied(3, 2, 2, 1, "b"));
        // n3 holds an uncommitted entry x after the shared prefix [a]: allowed, since
        // b is still on a majority (n1, n2) and in the last leader's log (n1).
        assertEquals(List.of(), RaftInvariants.logViolations(logs, trace));
    }

    private void logMonitorReportsEachFabricatedViolation() {
        var leader = state(1, 1, 1, Role.LEADER, 1, 1);
        var mismatch = RaftInvariants.logViolations(
                logs(List.of(e(1, "a"), e(2, "b")), List.of(e(1, "x"), e(2, "b")), List.of()), List.of(leader));
        assertEquals(List.of("logs of n1 and n2 have the same term at index 2 but different entries up to it"), mismatch);
        var minority = RaftInvariants.logViolations(
                logs(List.of(e(1, "a")), List.of(), List.of()), List.of(leader, applied(2, 1, 1, 1, "a")));
        assertEquals(List.of("applied entry 1 LogEntry[term=1, command=a] is stored on only 1 of 3 logs"), minority);
        // Half of an even cluster is not a majority.
        var tie = RaftInvariants.logViolations(
                logs(List.of(e(1, "a")), List.of(e(1, "a")), List.of(), List.of()), List.of(leader, applied(2, 1, 1, 1, "a")));
        assertEquals(List.of("applied entry 1 LogEntry[term=1, command=a] is stored on only 2 of 4 logs"), tie);
        // A log holds an entry only if the entry itself matches, not just the log's length.
        var overwritten = RaftInvariants.logViolations(
                logs(List.of(e(1, "a")), List.of(e(1, "x")), List.of(e(1, "x"))),
                List.of(state(1, 2, 1, Role.LEADER, 2, 2), applied(2, 1, 1, 1, "a")));
        assertEquals(List.of(
                "logs of n1 and n2 have the same term at index 1 but different entries up to it",
                "logs of n1 and n3 have the same term at index 1 but different entries up to it",
                "applied entry 1 LogEntry[term=1, command=a] is stored on only 1 of 3 logs",
                "applied entry 1 LogEntry[term=1, command=a] is missing from the log of n2, leader of term 1"),
                overwritten);
        var missingFromLeader = RaftInvariants.logViolations(
                logs(List.of(), List.of(e(1, "a")), List.of(e(1, "a"))), List.of(leader, applied(2, 2, 1, 1, "a")));
        assertEquals(List.of("applied entry 1 LogEntry[term=1, command=a] is missing from the log of n1, leader of term 1"),
                missingFromLeader);
        var withoutLeaderLog = new TreeMap<NodeId, List<LogEntry>>();
        withoutLeaderLog.put(new NodeId(2), List.of());
        assertThrows(IllegalArgumentException.class, () -> RaftInvariants.logViolations(withoutLeaderLog, List.of(leader)));
    }

    private static LogEntry e(long term, String command) {
        return new LogEntry(term, command);
    }

    /** Final logs of n1, n2, n3, ... in argument order. */
    @SafeVarargs
    private static TreeMap<NodeId, List<LogEntry>> logs(List<LogEntry>... logs) {
        var byNode = new TreeMap<NodeId, List<LogEntry>>();
        for (int i = 0; i < logs.length; i++) {
            byNode.put(new NodeId(i + 1), logs[i]);
        }
        return byNode;
    }

    private static TraceEvent applied(long tick, int node, long index, long term, String command) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(node), new EntryApplied(index, term, command));
    }

    /** n{@code node} applies request n9#{@code sequence} ("a") at {@code index}, executed or ignored. */
    private static TraceEvent request(long tick, int node, long index, long sequence, boolean duplicate) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(node),
                new EntryApplied(index, 1, "a", new RequestId(new NodeId(9), sequence), duplicate));
    }

    private void clientValuesValidateAndPrintAsBeforeWithoutARequest() {
        var n6 = new NodeId(6);
        var request = new RequestId(n6, 3);
        assertEquals("n6#3", request.toString());
        assertThrows(IllegalArgumentException.class, () -> new RequestId(n6, 0));
        assertThrows(NullPointerException.class, () -> new RequestId(null, 1));
        assertTrue(new RequestId(n6, 2).compareTo(request) < 0);
        assertTrue(new RequestId(new NodeId(7), 1).compareTo(request) > 0);
        // Without a request, entries and applied notes print exactly as before ADR-0016.
        assertEquals("LogEntry[term=1, command=x]", new LogEntry(1, "x").toString());
        assertEquals("LogEntry[term=1, command=x, request=n6#3]", new LogEntry(1, "x", request).toString());
        assertEquals(new LogEntry(1, "x"), new LogEntry(1, "x", null));
        assertFalse(new LogEntry(1, "x").equals(new LogEntry(1, "x", request)));
        assertEquals("EntryApplied[index=2, term=1, command=x]", new EntryApplied(2, 1, "x").toString());
        assertEquals("EntryApplied[index=2, term=1, command=x, request=n6#3, duplicate=false]",
                new EntryApplied(2, 1, "x", request, false).toString());
        assertEquals("EntryApplied[index=2, term=1, command=x, request=n6#3, duplicate=true]",
                new EntryApplied(2, 1, "x", request, true).toString());
        assertTrue(new EntryApplied(2, 1, "x").executed());
        assertFalse(new EntryApplied(2, 1, "x", request, true).executed());
        assertThrows(IllegalArgumentException.class, () -> new EntryApplied(2, 1, "x", null, true));
        // Messages and client notes check their fields.
        assertThrows(IllegalArgumentException.class, () -> new ClientRequest(0, "x"));
        assertThrows(NullPointerException.class, () -> new ClientRequest(1, null));
        assertThrows(IllegalArgumentException.class, () -> new ClientReply(0, false, null));
        assertThrows(IllegalArgumentException.class, () -> new ClientReply(1, true, null));
        assertEquals("ClientReply[sequence=1, applied=false, leaderHint=null]", new ClientReply(1, false, null).toString());
        assertThrows(IllegalArgumentException.class, () -> new CommandCompleted("x", 0));
        assertThrows(NullPointerException.class, () -> new CommandCompleted(null, 1));
        assertThrows(NullPointerException.class, () -> new CommandAbandoned(null));
        for (RaftClient.Mode mode : RaftClient.Mode.values()) {
            assertEquals(mode, RaftClient.Mode.parse(mode.label()));
        }
        assertEquals("exactly-once", RaftClient.Mode.EXACTLY_ONCE.label());
        assertThrows(IllegalArgumentException.class, () -> RaftClient.Mode.parse("EXACTLY_ONCE"));
    }

    private void monitorChecksExactlyOnceExecutionPerIncarnation() {
        // Executed once, then ignored as a duplicate: fine, also on another node.
        assertEquals(List.of(), RaftInvariants.violations(List.of(request(1, 1, 1, 1, false), request(2, 1, 2, 1, true),
                request(3, 2, 1, 1, false), request(4, 2, 2, 1, true)), 3));
        // A recovery starts again: the node executes its log anew.
        assertEquals(List.of(), RaftInvariants.violations(List.of(request(1, 1, 1, 1, false),
                new TraceEvent.Recovered(new SimTime(2), new NodeId(1)), request(3, 1, 1, 1, false)), 3));
        // Another sequence number is another request.
        assertEquals(List.of(), RaftInvariants.violations(List.of(request(1, 1, 1, 1, false), request(2, 1, 2, 2, false)), 3));
        assertSingleViolation("t=2 n1: executed request n9#1 again at index 2",
                List.of(request(1, 1, 1, 1, false), request(2, 1, 2, 1, false)));
        assertSingleViolation("t=1 n1: ignored request n9#1 at index 1 without having executed it",
                List.of(request(1, 1, 1, 1, true)));
        // Another node's history, or another node's recovery, does not count for this one.
        assertSingleViolation("t=2 n2: ignored request n9#1 at index 1 without having executed it",
                List.of(request(1, 1, 1, 1, false), request(2, 2, 1, 1, true)));
        assertSingleViolation("t=4 n1: executed request n9#1 again at index 2", List.of(request(1, 1, 1, 1, false),
                new TraceEvent.Recovered(new SimTime(2), new NodeId(2)), request(4, 1, 2, 1, false)));
        // The state-machine check compares the request too.
        assertSingleViolation("applied LogEntry[term=1, command=a, request=n9#2] at index 1",
                List.of(request(1, 1, 1, 1, false), request(2, 2, 1, 2, false)));
    }

    private void monitorAcceptsALegitimateElection() {
        var trace = List.of(
                state(1, 1, 1, Role.CANDIDATE, 1, 0),
                state(2, 2, 1, Role.FOLLOWER, 1, 0),
                state(2, 3, 1, Role.FOLLOWER, 1, 0),
                state(3, 1, 1, Role.LEADER, 1, 1),
                state(4, 2, 1, Role.FOLLOWER, 1, 1));
        assertEquals(List.of(), RaftInvariants.violations(trace, 5));
        var expected = new TreeMap<Long, NodeId>();
        expected.put(1L, new NodeId(1));
        assertEquals(expected, RaftInvariants.leaders(trace));
    }

    private void monitorReportsEachFabricatedViolation() {
        var legitimate = List.of(
                state(1, 1, 1, Role.CANDIDATE, 1, 0),
                state(2, 2, 1, Role.FOLLOWER, 1, 0),
                state(2, 3, 1, Role.FOLLOWER, 1, 0),
                state(3, 1, 1, Role.LEADER, 1, 1));
        assertSingleViolation("second leader in term 1", append(legitimate, state(4, 4, 1, Role.LEADER, 4, 4)));
        assertSingleViolation("term decreased from 1 to 0", append(legitimate, state(4, 2, 0, Role.FOLLOWER, 0, 0)));
        assertSingleViolation("changed its term-1 vote from n1 to n4",
                append(legitimate, state(4, 3, 1, Role.FOLLOWER, 4, 0)));
        // PreVote (ADR-0012): a pre-candidate keeps the term of its previous state.
        assertEquals(List.of(), RaftInvariants.violations(append(legitimate, state(4, 2, 1, Role.PRE_CANDIDATE, 1, 0)), 5));
        assertSingleViolation("became a pre-candidate in term 2 after term 1",
                append(legitimate, state(4, 2, 2, Role.PRE_CANDIDATE, 0, 0)));
        assertSingleViolation("became a pre-candidate in term 1 without an earlier state",
                append(legitimate, state(4, 4, 1, Role.PRE_CANDIDATE, 0, 0)));
        // CheckQuorum (ADR-0013): a leader may step down in its own term, but never lead it again,
        // not even after a crash and recovery.
        var steppedDown = append(legitimate, state(4, 1, 1, Role.FOLLOWER, 1, 0));
        assertEquals(List.of(), RaftInvariants.violations(steppedDown, 5));
        assertSingleViolation("leads term 1 again after its leadership of that term ended",
                append(steppedDown, state(5, 1, 1, Role.LEADER, 1, 1)));
        var recovered = append(append(legitimate, new TraceEvent.Recovered(new SimTime(4), new NodeId(1))),
                state(4, 1, 1, Role.FOLLOWER, 1, 0));
        assertSingleViolation("leads term 1 again after its leadership of that term ended",
                append(recovered, state(5, 1, 1, Role.LEADER, 1, 1)));
        // Leading the next term after an election is fine.
        assertEquals(List.of(), RaftInvariants.violations(List.of(
                state(1, 1, 1, Role.CANDIDATE, 1, 0), state(2, 2, 1, Role.FOLLOWER, 1, 0),
                state(2, 3, 1, Role.FOLLOWER, 1, 0), state(3, 1, 1, Role.LEADER, 1, 1),
                state(4, 1, 1, Role.FOLLOWER, 1, 0), state(5, 1, 2, Role.CANDIDATE, 1, 0),
                state(6, 2, 2, Role.FOLLOWER, 1, 0), state(6, 3, 2, Role.FOLLOWER, 1, 0),
                state(7, 1, 2, Role.LEADER, 1, 1)), 5));
        assertSingleViolation("with only 2 observed votes of 5", List.of(
                state(1, 1, 1, Role.CANDIDATE, 1, 0),
                state(2, 2, 1, Role.FOLLOWER, 1, 0),
                state(3, 1, 1, Role.LEADER, 1, 1)));
        // Half of an even cluster is a tie, not a majority.
        var tie = List.of(
                state(1, 1, 1, Role.CANDIDATE, 1, 0),
                state(2, 2, 1, Role.FOLLOWER, 1, 0),
                state(3, 1, 1, Role.LEADER, 1, 1));
        List<String> violations = RaftInvariants.violations(tie, 4);
        assertEquals(1, violations.size());
        assertTrue(violations.get(0).contains("with only 2 observed votes of 4"));
    }

    private static void assertSingleViolation(String expectedFragment, List<TraceEvent> trace) {
        List<String> violations = RaftInvariants.violations(trace, 5);
        assertEquals(1, violations.size());
        assertTrue(violations.get(0).contains(expectedFragment));
    }

    private static List<TraceEvent> append(List<TraceEvent> trace, TraceEvent extra) {
        var copy = new ArrayList<>(trace);
        copy.add(extra);
        return copy;
    }

    /** A RaftState observation; 0 means "none" for the vote and leader. */
    private static TraceEvent state(long tick, int node, long term, Role role, int votedFor, int leader) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(node), new RaftState(term, role,
                votedFor == 0 ? null : new NodeId(votedFor), leader == 0 ? null : new NodeId(leader)));
    }

    private void readValuesValidateAndProbesPrintOnlyWhenSet() {
        for (ReadMode mode : ReadMode.values()) {
            assertEquals(mode, ReadMode.parse(mode.label()));
        }
        assertEquals("read-index", ReadMode.READ_INDEX.label());
        assertThrows(IllegalArgumentException.class, () -> ReadMode.parse("READ_INDEX"));
        assertThrows(IllegalArgumentException.class, () -> new ClientQuery(0, "x", ReadMode.LOCAL));
        for (String bad : List.of("", "x=1")) {
            assertThrows(IllegalArgumentException.class, () -> new ClientQuery(1, bad, ReadMode.LOCAL));
        }
        assertThrows(NullPointerException.class, () -> new ClientQuery(1, null, ReadMode.LOCAL));
        assertThrows(NullPointerException.class, () -> new ClientQuery(1, "x", null));
        var n1 = new NodeId(1);
        assertEquals(new QueryReply(2, true, "1", 3, n1), QueryReply.answer(2, "1", 3, n1));
        assertEquals(new QueryReply(2, false, null, 0, null), QueryReply.refused(2, null));
        assertEquals("QueryReply[sequence=2, answered=false, value=null, index=0, leaderHint=n1]",
                QueryReply.refused(2, n1).toString());
        assertThrows(IllegalArgumentException.class, () -> QueryReply.answer(0, "1", 3, n1));
        assertThrows(IllegalArgumentException.class, () -> QueryReply.answer(1, "1", -1, n1));
        // A follower that answers a follower read may know no leader by then (ADR-0022).
        assertEquals(null, QueryReply.answer(1, "1", 3, null).leaderHint());
        assertThrows(IllegalArgumentException.class, () -> new QueryReply(1, false, "1", 0, null));
        assertThrows(IllegalArgumentException.class, () -> new QueryReply(1, false, null, 3, null));
        assertEquals("QueryAnswered[key=x, value=null, index=0, mode=LOCAL, invokedAt=4, attempts=1]",
                new QueryAnswered("x", null, 0, ReadMode.LOCAL, 4, 1).toString());
        assertThrows(IllegalArgumentException.class, () -> new QueryAnswered("x", null, 0, ReadMode.LOCAL, 4, 0));
        assertThrows(IllegalArgumentException.class, () -> new QueryAnswered("x", null, -1, ReadMode.LOCAL, 4, 1));
        assertThrows(IllegalArgumentException.class, () -> new QueryAnswered("x", null, 0, ReadMode.LOCAL, -1, 1));
        assertThrows(IllegalArgumentException.class, () -> new QueryAnswered("", null, 0, ReadMode.LOCAL, 4, 1));
        assertThrows(NullPointerException.class, () -> new QueryAnswered("x", null, 0, null, 4, 1));
        // Probe 0 prints exactly as the records printed before ADR-0018.
        var entry = new LogEntry(1, "a");
        assertEquals("AppendEntries[term=2, prevLogIndex=1, prevLogTerm=1, entries=[" + entry + "], leaderCommit=1]",
                new RaftMessage.AppendEntries(2, 1, 1, List.of(entry), 1).toString());
        assertEquals("AppendEntries[term=2, prevLogIndex=1, prevLogTerm=1, entries=[], leaderCommit=1, probe=3]",
                new RaftMessage.AppendEntries(2, 1, 1, List.of(), 1, 3).toString());
        assertEquals("AppendReply[term=2, success=true, matchIndex=4]", new RaftMessage.AppendReply(2, true, 4).toString());
        assertEquals("AppendReply[term=2, success=false, matchIndex=0, probe=3]",
                new RaftMessage.AppendReply(2, false, 0, 3).toString());
        assertEquals(new RaftMessage.AppendReply(2, true, 4, 0), new RaftMessage.AppendReply(2, true, 4));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.AppendEntries(2, 1, 1, List.of(), 1, -1));
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.AppendReply(2, true, 4, -1));
    }

    /** {@code client}'s command executed at {@code index} by n1 (request number 1), as a duplicate or not. */
    private static TraceEvent write(long tick, long index, int client, String command, boolean duplicate) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(1),
                new EntryApplied(index, 1, command, new RequestId(new NodeId(client), 1), duplicate));
    }

    private static TraceEvent completed(long tick, int client, String command) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(client), new CommandCompleted(command, 1));
    }

    /** Reader n7 hears {@code key=value} at {@code index}, read in {@code mode} from tick {@code invokedAt}. */
    private static TraceEvent read(long tick, String key, String value, long index, ReadMode mode, long invokedAt) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(7), new QueryAnswered(key, value, index, mode, invokedAt, 1));
    }

    private void readsAreJudgedAgainstAcknowledgedWrites() {
        // x=1 by n9 at index 1, acknowledged at t=2; x=2 by n8 at index 2, acknowledged at t=4; a copy of x=3 ignored at 3.
        var writes = List.of(write(1, 1, 9, "x=1", false), completed(2, 9, "x=1"), write(3, 2, 8, "x=2", false),
                completed(4, 8, "x=2"), write(5, 3, 9, "x=3", true));
        var fresh = read(6, "x", "2", 2, ReadMode.READ_INDEX, 5);
        var staleLocal = read(7, "x", "1", 1, ReadMode.LOCAL, 5);
        var sameTick = read(8, "x", "1", 1, ReadMode.READ_INDEX, 4);
        var unset = read(9, "y", null, 3, ReadMode.READ_INDEX, 5);
        var ignoredCopy = read(10, "x", "2", 3, ReadMode.READ_INDEX, 5);
        var trace = new ArrayList<>(writes);
        trace.addAll(List.of(fresh, staleLocal, sameTick, unset, ignoredCopy));
        List<Reads.Outcome> outcomes = Reads.of(trace);
        assertEquals(List.of(2L, 2L, 1L, 2L, 2L), outcomes.stream().map(Reads.Outcome::acknowledgedIndex).toList());
        // Only the LOCAL read missed a write acknowledged before it began; a write acknowledged at the
        // read's own first tick does not count, and an ignored copy sets nothing.
        assertEquals(List.of(false, true, false, false, false), outcomes.stream().map(Reads.Outcome::stale).toList());
        assertEquals(List.of(true, true, true, true, true), outcomes.stream().map(Reads.Outcome::valueMatches).toList());
        assertEquals(List.of(1L, 2L, 4L, 4L, 5L), outcomes.stream().map(Reads.Outcome::ticks).toList());
        assertEquals("2", outcomes.get(4).expected());
        assertEquals(new NodeId(7), outcomes.getFirst().client());
        // A stale LOCAL read is measured, not a violation.
        assertEquals(List.of(), RaftInvariants.violations(trace, 3));
        assertSingleViolation("t=11 n7: linearizable read of x at index 1 missed a write acknowledged at index 2 before it began",
                append(writes, read(11, "x", "1", 1, ReadMode.READ_INDEX, 5)));
        // A follower read is linearizable too (ADR-0022), wherever it was served.
        assertSingleViolation("t=11 n7: linearizable read of x at index 1 missed a write acknowledged at index 2 before it began",
                append(writes, read(11, "x", "1", 1, ReadMode.FOLLOWER, 5)));
        assertEquals(List.of(), RaftInvariants.violations(append(writes, read(11, "x", "2", 2, ReadMode.FOLLOWER, 5)), 3));
        // So is a lease read (ADR-0024), whatever made it stale: a clock beyond the bound is no excuse.
        assertSingleViolation("t=11 n7: linearizable read of x at index 1 missed a write acknowledged at index 2 before it began",
                append(writes, new TraceEvent.Observed(new SimTime(11), new NodeId(7),
                        new QueryAnswered("x", "1", 1, ReadMode.LEASE, 5, 1, true))));
        assertEquals(List.of(), RaftInvariants.violations(append(writes, read(11, "x", "2", 2, ReadMode.LEASE, 5)), 3));
        assertSingleViolation("t=11 n7: read x=9 at index 2 where the log gives 2",
                append(writes, read(11, "x", "9", 2, ReadMode.LOCAL, 5)));
        // The highest acknowledged write counts, whichever was acknowledged last.
        var reversed = List.of(write(1, 1, 9, "x=1", false), write(2, 2, 8, "x=2", false), completed(3, 8, "x=2"),
                completed(4, 9, "x=1"), read(6, "x", "1", 1, ReadMode.LOCAL, 5));
        assertEquals(2L, Reads.of(reversed).getFirst().acknowledgedIndex());
        // A command run twice (at least once, under two request numbers) counts from its first execution:
        // a read between the two executions already sees it.
        var twice = List.of(write(1, 1, 9, "x=1", false), write(2, 2, 8, "y=1", false),
                new TraceEvent.Observed(new SimTime(3), new NodeId(1),
                        new EntryApplied(3, 1, "x=1", new RequestId(new NodeId(9), 2), false)),
                completed(4, 9, "x=1"), read(6, "x", "1", 2, ReadMode.READ_INDEX, 5));
        assertEquals(1L, Reads.of(twice).getFirst().acknowledgedIndex());
        assertEquals(List.of(), RaftInvariants.violations(twice, 3));
    }

    private void transferValuesValidate() {
        var n2 = new NodeId(2);
        assertEquals("TimeoutNow[term=1]", new RaftMessage.TimeoutNow(1).toString());
        assertEquals("TransferStarted[term=1, target=n2]", new TransferStarted(1, n2).toString());
        assertEquals("TransferRejected[target=n2, reason=BUSY]", new TransferRejected(n2, TransferRejected.Reason.BUSY).toString());
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.TimeoutNow(0));
        assertThrows(IllegalArgumentException.class, () -> new TransferStarted(0, n2));
        assertThrows(IllegalArgumentException.class, () -> new TransferAborted(0, n2));
        assertThrows(NullPointerException.class, () -> new TransferStarted(1, null));
        assertThrows(NullPointerException.class, () -> new TransferAborted(1, null));
        assertThrows(NullPointerException.class, () -> new TransferRejected(null, TransferRejected.Reason.SELF));
        assertThrows(NullPointerException.class, () -> new TransferRejected(n2, null));
        assertThrows(NullPointerException.class, () -> new TransferLeadership(null));
    }

    private static TraceEvent observed(long tick, int node, chronos.network.Observation observation) {
        return new TraceEvent.Observed(new SimTime(tick), new NodeId(node), observation);
    }

    /** n1 leads term 1 from t=3 (as in monitorAcceptsALegitimateElection). */
    private static List<TraceEvent> leading() {
        return List.of(state(1, 1, 1, Role.CANDIDATE, 1, 0), state(2, 2, 1, Role.FOLLOWER, 1, 0),
                state(2, 3, 1, Role.FOLLOWER, 1, 0), state(3, 1, 1, Role.LEADER, 1, 1));
    }

    private void monitorChecksTransferDiscipline() {
        var n2 = new NodeId(2);
        var transferring = append(leading(), observed(5, 1, new TransferStarted(1, n2)));
        assertEquals(List.of(), RaftInvariants.violations(transferring, 5));
        assertSingleViolation("t=6 n1: appended entry 2 while transferring to n2",
                append(transferring, observed(6, 1, new EntryAppended(2, 1, "x=1"))));
        // An abort ends the transfer, and so does any state not leading its term; then appending is fine.
        var aborted = append(transferring, observed(9, 1, new TransferAborted(1, n2)));
        assertEquals(List.of(), RaftInvariants.violations(append(aborted, observed(10, 1, new EntryAppended(2, 1, "x=1"))), 5));
        var steppedDown = append(transferring, state(9, 1, 2, Role.FOLLOWER, 2, 0));
        var leadsAgain = new ArrayList<>(steppedDown);
        leadsAgain.addAll(List.of(state(20, 1, 3, Role.CANDIDATE, 1, 0), state(21, 3, 3, Role.FOLLOWER, 1, 0),
                state(21, 4, 3, Role.FOLLOWER, 1, 0), state(22, 1, 3, Role.LEADER, 1, 1),
                observed(22, 1, new EntryAppended(2, 3, RaftNode.NOOP))));
        assertEquals(List.of(), RaftInvariants.violations(leadsAgain, 5));
        // A state of the same term that still leads keeps it going.
        var sameTerm = append(transferring, state(7, 1, 1, Role.LEADER, 1, 1));
        assertSingleViolation("appended entry 2 while transferring to n2",
                append(sameTerm, observed(8, 1, new EntryAppended(2, 1, "x=1"))));
        // Only a leader of the term may start one: a follower, and a leader of another term, may not.
        assertSingleViolation("t=5 n2: started a transfer to n3 in term 1 without leading it",
                append(leading(), observed(5, 2, new TransferStarted(1, new NodeId(3)))));
        assertSingleViolation("t=5 n1: started a transfer to n2 in term 2 without leading it",
                append(leading(), observed(5, 1, new TransferStarted(2, n2))));
        assertSingleViolation("t=1 n4: started a transfer to n2 in term 1 without leading it",
                List.of(observed(1, 4, new TransferStarted(1, n2))));
    }

    private void transfersAreDecidedByWhatHappensFirst() {
        var n2 = new NodeId(2);
        var n3 = new NodeId(3);
        // Completed: n2 is the first leader of a later term, 4 ticks after the start.
        var completed = Transfers.of(List.of(state(3, 1, 1, Role.LEADER, 1, 1), observed(5, 1, new TransferStarted(1, n2)),
                state(6, 1, 1, Role.LEADER, 1, 1), state(7, 2, 2, Role.CANDIDATE, 2, 0), state(9, 2, 2, Role.LEADER, 2, 2)));
        assertEquals(List.of(new Transfers.Outcome(new SimTime(5), new NodeId(1), new TransferStarted(1, n2),
                Transfers.Result.COMPLETED, new SimTime(9))), completed);
        assertEquals(4L, completed.getFirst().ticks());
        // Once decided, a transfer stays decided: a leader of a still later term changes nothing.
        assertEquals(completed, Transfers.of(List.of(state(3, 1, 1, Role.LEADER, 1, 1),
                observed(5, 1, new TransferStarted(1, n2)), state(9, 2, 2, Role.LEADER, 2, 2), state(30, 3, 3, Role.LEADER, 3, 3))));
        // Aborted before anyone else leads: a later win by the target does not change that.
        var aborted = Transfers.of(List.of(observed(5, 1, new TransferStarted(1, n3)), observed(11, 1, new TransferAborted(1, n3)),
                state(30, 3, 2, Role.LEADER, 3, 3)));
        assertEquals(Transfers.Result.ABORTED, aborted.getFirst().result());
        assertEquals(6L, aborted.getFirst().ticks());
        // Failed: another node led a later term first; or nothing decided it.
        var failed = Transfers.of(List.of(observed(5, 1, new TransferStarted(1, n2)), state(9, 3, 2, Role.LEADER, 3, 3)));
        assertEquals(new Transfers.Outcome(new SimTime(5), new NodeId(1), new TransferStarted(1, n2), Transfers.Result.FAILED,
                new SimTime(9)), failed.getFirst());
        var undecided = Transfers.of(List.of(observed(5, 1, new TransferStarted(1, n2))));
        assertEquals(Transfers.Result.FAILED, undecided.getFirst().result());
        assertEquals(null, undecided.getFirst().endedAt());
        assertThrows(IllegalStateException.class, () -> undecided.getFirst().ticks());
        // Two at once stay in the order they started, whichever is decided first; each abort matches its own term.
        var two = Transfers.of(List.of(observed(5, 1, new TransferStarted(1, n2)), observed(6, 3, new TransferStarted(2, n2)),
                observed(12, 3, new TransferAborted(2, n2)), state(14, 2, 3, Role.LEADER, 2, 2)));
        assertEquals(List.of(new NodeId(1), n3), two.stream().map(Transfers.Outcome::leader).toList());
        assertEquals(List.of(Transfers.Result.COMPLETED, Transfers.Result.ABORTED), two.stream().map(Transfers.Outcome::result).toList());
        assertThrows(IllegalArgumentException.class, () -> Transfers.of(List.of(observed(5, 1, new TransferStarted(1, n2)),
                observed(6, 1, new TransferAborted(2, n2)))));
        // A cut-off leader may abort after a later leader was observed: the earlier decision stands.
        assertEquals(failed, Transfers.of(List.of(observed(5, 1, new TransferStarted(1, n2)), state(9, 3, 2, Role.LEADER, 3, 3),
                observed(25, 1, new TransferAborted(1, n2)))));
        assertThrows(IllegalArgumentException.class, () -> Transfers.of(List.of(observed(6, 1, new TransferAborted(1, n2)))));
        assertThrows(IllegalArgumentException.class, () -> new Transfers.Outcome(new SimTime(5), new NodeId(1),
                new TransferStarted(1, n2), Transfers.Result.COMPLETED, null));
    }

    private void snapshotValuesValidateCopyAndPrintRanges() {
        var n6 = new NodeId(6);
        var values = new TreeMap<String, String>(java.util.Map.of("a", "1"));
        var sessions = new TreeMap<NodeId, java.util.TreeSet<Long>>();
        sessions.put(n6, new java.util.TreeSet<>(List.of(1L, 2L, 3L, 5L, 7L, 8L)));
        var snapshot = Snapshot.of(9, 2, values, sessions, 7);
        // A copy: later changes to the live state do not reach it.
        values.put("a", "2");
        sessions.get(n6).add(4L);
        assertEquals("1", snapshot.values().get("a"));
        assertEquals("Snapshot[index=9, term=2, values={a=1}, sessions={n6:1-3,5,7-8}, executed=7]", snapshot.toString());
        assertThrows(UnsupportedOperationException.class, () -> snapshot.values().put("b", "1"));
        assertThrows(UnsupportedOperationException.class, () -> snapshot.sessions().get(n6).add(9L));
        assertThrows(IllegalArgumentException.class, () -> Snapshot.of(0, 1, values, sessions, 0));
        assertThrows(IllegalArgumentException.class, () -> Snapshot.of(1, 0, values, sessions, 0));
        assertThrows(IllegalArgumentException.class, () -> Snapshot.of(3, 1, values, sessions, 4));
        assertThrows(IllegalArgumentException.class, () -> Snapshot.of(3, 1, values, sessions, -1));
        assertEquals(3L, Snapshot.of(3, 1, values, sessions, 3).executed());
        // The record's own constructor copies too, so a caller's map cannot change it later.
        var callers = new TreeMap<String, String>(java.util.Map.of("k", "1"));
        var callersSessions = new TreeMap<NodeId, java.util.SortedSet<Long>>();
        callersSessions.put(n6, new java.util.TreeSet<>(List.of(1L)));
        var direct = new Snapshot(1, 1, callers, callersSessions, 1);
        callers.put("k", "2");
        callersSessions.get(n6).add(2L);
        assertEquals("1", direct.values().get("k"));
        assertEquals(List.of(1L), List.copyOf(direct.sessions().get(n6)));
        // Any set of sequence numbers will do; the snapshot keeps them sorted.
        assertEquals(List.of(1L, 2L, 5L), List.copyOf(Snapshot.of(3, 1, values, java.util.Map.of(n6, java.util.Set.of(5L, 1L, 2L)),
                3).sessions().get(n6)));
        // The state machine splits a command at its first '=', as the read check does: a value may contain '='.
        var state = new TreeMap<String, String>();
        KeyValue.apply(state, "x=a=b");
        KeyValue.apply(state, RaftNode.NOOP);
        assertEquals(java.util.Map.of("x", "a=b"), state);
        assertEquals("a=b", KeyValue.valueOf(List.of("x=a=b"), "x"));
        // A leader cannot hold a snapshot of a later term than its own.
        assertThrows(IllegalArgumentException.class, () -> new RaftMessage.InstallSnapshot(1, snapshot));
        assertThrows(NullPointerException.class, () -> new RaftMessage.InstallSnapshot(2, null));
        for (var invalid : List.<Runnable>of(() -> new SnapshotTaken(0, 1), () -> new SnapshotInstalled(1, 0),
                () -> new SnapshotRestored(0, 1))) {
            assertThrows(IllegalArgumentException.class, invalid::run);
        }
        assertThrows(IllegalArgumentException.class, () -> new RaftConfig(20, 40, 8).withSnapshotThreshold(-1));
        // The options keep the threshold.
        var config = new RaftConfig(20, 40, 8).withSnapshotThreshold(5);
        assertEquals(5, config.withPreVote(true).withCheckQuorum(true).snapshotThreshold());
        assertEquals(0, new RaftConfig(20, 40, 8, true, true).snapshotThreshold());
    }

    private void monitorChecksSnapshots() {
        // n1 applies 1 and 2 and snapshots at 2; n2 installs it and applies 3; n1 recovers from its snapshot and applies 3.
        var good = List.of(applied(1, 1, 1, 1, "a"), applied(2, 1, 2, 1, "b"),
                observed(2, 1, new SnapshotTaken(2, 1)), observed(3, 2, new SnapshotInstalled(2, 1)),
                applied(4, 1, 3, 1, "c"), applied(4, 2, 3, 1, "c"),
                new TraceEvent.Recovered(new SimTime(5), new NodeId(1)), observed(5, 1, new SnapshotRestored(2, 1)),
                applied(6, 1, 3, 1, "c"));
        assertEquals(List.of(), RaftInvariants.violations(good, 3));
        // A snapshot is taken only at the last applied index.
        assertSingleViolation("t=2 n1: took a snapshot at index 1 after applying through 2",
                List.of(applied(1, 1, 1, 1, "a"), applied(2, 1, 2, 1, "b"), observed(2, 1, new SnapshotTaken(1, 1))));
        // Its term is the applied entry's, and an index nobody applied cannot be covered.
        assertSingleViolation("t=2 n1: took a snapshot at index 1 of term 2 where an entry of term 1 was applied",
                List.of(applied(1, 1, 1, 1, "a"), observed(2, 1, new SnapshotTaken(1, 2))));
        assertSingleViolation("t=3 n2: installed a snapshot at index 5 of term 1 where nothing was applied",
                List.of(applied(1, 1, 1, 1, "a"), observed(3, 2, new SnapshotInstalled(5, 1)), applied(4, 2, 6, 1, "x")));
        assertSingleViolation("t=3 n1: restored a snapshot at index 1 of term 3 where an entry of term 1 was applied",
                List.of(applied(1, 1, 1, 1, "a"), new TraceEvent.Recovered(new SimTime(2), new NodeId(1)),
                        observed(3, 1, new SnapshotRestored(1, 3))));
        // After a snapshot at k the next applied index is k + 1, not 1 and not beyond.
        assertSingleViolation("t=4 n2: applied index 1 but its next index was 3",
                List.of(applied(1, 1, 1, 1, "a"), applied(2, 1, 2, 1, "b"), observed(3, 2, new SnapshotInstalled(2, 1)),
                        applied(4, 2, 1, 1, "a")));
        // Exactly-once: an installed snapshot counts the requests it covers as executed, and only those.
        var covered = List.of(request(1, 1, 1, 1, false), request(2, 1, 2, 2, false),
                observed(3, 2, new SnapshotInstalled(1, 1)));
        assertEquals(List.of(), RaftInvariants.violations(append(covered, request(4, 2, 2, 2, false)), 3));
        assertSingleViolation("t=4 n2: ignored request n9#2 at index 2 without having executed it",
                append(covered, request(4, 2, 2, 2, true)));
        var repeated = List.of(request(1, 1, 1, 1, false), request(2, 1, 2, 1, true),
                observed(3, 2, new SnapshotInstalled(1, 1)));
        assertEquals(List.of(), RaftInvariants.violations(append(repeated, request(4, 2, 2, 1, true)), 3));
        assertSingleViolation("t=4 n2: executed request n9#1 again at index 2", append(repeated, request(4, 2, 2, 1, false)));
    }

    private void logMonitorComparesOnlyWhatBothLogsKeep() {
        var leader = state(1, 1, 1, Role.LEADER, 1, 1);
        var trace = List.of(leader, applied(2, 1, 1, 1, "a"), applied(2, 1, 2, 1, "b"), applied(3, 2, 1, 1, "a"),
                applied(3, 2, 2, 1, "b"));
        // n1 keeps 3..4 after a snapshot at 2, n2 keeps 1..3, n3 keeps nothing after a snapshot at 3.
        var logs = logs(List.of(e(1, "c"), e(1, "d")), List.of(e(1, "a"), e(1, "b"), e(1, "c")), List.of());
        var offsets = new TreeMap<NodeId, Long>(java.util.Map.of(new NodeId(1), 2L, new NodeId(2), 0L, new NodeId(3), 3L));
        assertEquals(List.of(), RaftInvariants.logViolations(logs, offsets, trace));
        // The same logs read from index 1 contradict each other at index 1.
        assertEquals("logs of n1 and n2 have the same term at index 2 but different entries up to it",
                RaftInvariants.logViolations(logs, trace).getFirst());
        // Index 3 differs where n1 and n2 overlap.
        var differing = logs(List.of(e(1, "x"), e(1, "d")), List.of(e(1, "a"), e(1, "b"), e(1, "c")), List.of());
        assertEquals(List.of("logs of n1 and n2 have the same term at index 3 but different entries up to it"),
                RaftInvariants.logViolations(differing, offsets, trace));
        // A snapshot covering an applied index counts as storing it; without one, only n2 stores entry 1.
        var bare = logs(List.of(e(1, "c")), List.of(e(1, "a"), e(1, "b"), e(1, "c")), List.of(e(1, "c")));
        var noSnapshots = new TreeMap<NodeId, Long>(java.util.Map.of(new NodeId(1), 2L, new NodeId(2), 0L, new NodeId(3), 2L));
        assertEquals(List.of(), RaftInvariants.logViolations(bare, noSnapshots, trace));
        var shifted = new TreeMap<NodeId, Long>(java.util.Map.of(new NodeId(1), 0L, new NodeId(2), 0L, new NodeId(3), 0L));
        assertTrue(RaftInvariants.logViolations(bare, shifted, trace).contains(
                "applied entry 1 LogEntry[term=1, command=a] is missing from the log of n1, leader of term 1"));
        // Every log needs an offset, and no offset is without a log.
        var partial = new TreeMap<NodeId, Long>(java.util.Map.of(new NodeId(1), 2L));
        assertThrows(IllegalArgumentException.class, () -> RaftInvariants.logViolations(logs, partial, trace));
    }

    private static final NodeId M1 = new NodeId(1);
    private static final NodeId M2 = new NodeId(2);
    private static final NodeId M3 = new NodeId(3);
    private static final NodeId M4 = new NodeId(4);
    private static final NodeId M5 = new NodeId(5);

    private static Membership members(NodeId... nodes) {
        return Membership.of(List.of(nodes));
    }

    private void membershipsCountOnlyMembersAndChangeByOneServer() {
        var three = members(M3, M1, M2);
        assertEquals("n1,n2,n3", three.toString());
        assertEquals("-", Membership.EMPTY.toString());
        assertEquals(3, three.size());
        assertTrue(three.contains(M2));
        assertFalse(three.contains(M4));
        assertTrue(Membership.EMPTY.isEmpty());
        assertFalse(three.isEmpty());
        // A majority counts members only: other servers never help, and half of an even membership is a tie.
        assertTrue(three.isMajority(List.of(M1, M2)));
        assertFalse(three.isMajority(List.of(M1)));
        assertFalse(three.isMajority(List.of(M1, M4, M5)));
        assertTrue(three.isMajority(List.of(M1, M2, M4, M5)));
        var four = three.with(M4);
        assertEquals("n1,n2,n3,n4", four.toString());
        assertFalse(four.isMajority(List.of(M1, M2)));
        assertTrue(four.isMajority(List.of(M1, M2, M3)));
        assertFalse(Membership.EMPTY.isMajority(List.of(M1)));
        assertTrue(members(M1).isMajority(List.of(M1)));
        // Changes: one server, which must change the membership.
        assertEquals(members(M1, M3), three.without(M2));
        assertThrows(IllegalArgumentException.class, () -> three.with(M1));
        assertThrows(IllegalArgumentException.class, () -> three.without(M4));
        assertTrue(three.differsByOne(four));
        assertTrue(four.differsByOne(three));
        assertTrue(three.differsByOne(members(M1, M2)));
        assertFalse(three.differsByOne(three));
        assertFalse(three.differsByOne(members(M1, M2, M4)));
        assertFalse(three.differsByOne(four.with(M5)));
        assertFalse(three.differsByOne(members(M1)));
        // Immutable: a copy of the given set, which cannot be changed through the value.
        var source = new java.util.TreeSet<>(List.of(M1, M2));
        var copied = new Membership(source);
        source.add(M3);
        assertEquals("n1,n2", copied.toString());
        assertThrows(UnsupportedOperationException.class, () -> copied.members().add(M4));
        assertThrows(NullPointerException.class, () -> new Membership(null));
        // The two changes.
        var add = new AddServer(M4);
        assertTrue(add.changes(three));
        assertFalse(add.changes(four));
        assertEquals(four, add.applyTo(three));
        var remove = new RemoveServer(M3);
        assertTrue(remove.changes(three));
        assertFalse(remove.changes(members(M1, M2)));
        assertEquals(members(M1, M2), remove.applyTo(three));
        assertThrows(NullPointerException.class, () -> new AddServer(null));
        assertThrows(NullPointerException.class, () -> new RemoveServer(null));
    }

    private void membershipValuesValidateAndPrintOnlyWhenSet() {
        var two = members(M1, M2);
        // Configuration entries carry a membership, and only they print one.
        var config = LogEntry.configuration(2, two);
        assertEquals("LogEntry[term=2, command=config, membership=n1,n2]", config.toString());
        assertEquals(new LogEntry(2, RaftNode.CONFIG, null, two), config);
        assertEquals("LogEntry[term=1, command=a]", new LogEntry(1, "a").toString());
        assertEquals(null, new LogEntry(1, "a", null).membership());
        assertThrows(IllegalArgumentException.class, () -> new LogEntry(1, "a", null, two));
        assertThrows(IllegalArgumentException.class,
                () -> new LogEntry(1, RaftNode.CONFIG, new RequestId(new NodeId(9), 1), two));
        assertThrows(NullPointerException.class, () -> LogEntry.configuration(1, null));
        assertEquals("EntryAppended[index=3, term=2, command=config, membership=n1,n2]",
                new EntryAppended(3, 2, RaftNode.CONFIG, two).toString());
        assertEquals("EntryAppended[index=3, term=2, command=a]", new EntryAppended(3, 2, "a").toString());
        assertThrows(IllegalArgumentException.class, () -> new EntryAppended(3, 2, "a", two));
        var applied = new EntryApplied(3, 2, RaftNode.CONFIG, null, false, two);
        assertEquals("EntryApplied[index=3, term=2, command=config, membership=n1,n2]", applied.toString());
        assertEquals(config, applied.entry());
        assertEquals(new LogEntry(1, "a"), new EntryApplied(1, 1, "a").entry());
        assertThrows(IllegalArgumentException.class, () -> new EntryApplied(3, 2, "a", null, false, two));
        assertThrows(IllegalArgumentException.class,
                () -> new EntryApplied(3, 2, RaftNode.CONFIG, new RequestId(new NodeId(9), 1), false, two));
        // The transfer flag prints only when set.
        assertEquals("RequestVote[term=2, lastLogIndex=1, lastLogTerm=1]", new RaftMessage.RequestVote(2, 1, 1).toString());
        assertEquals(new RaftMessage.RequestVote(2, 1, 1, false), new RaftMessage.RequestVote(2, 1, 1));
        assertEquals("RequestVote[term=2, lastLogIndex=1, lastLogTerm=1, transfer=true]",
                new RaftMessage.RequestVote(2, 1, 1, true).toString());
        // A snapshot keeps the membership of a compacted configuration entry, and prints it only then.
        var values = new TreeMap<String, String>(java.util.Map.of("x", "1"));
        var sessions = new TreeMap<NodeId, java.util.TreeSet<Long>>();
        assertEquals("Snapshot[index=2, term=1, values={x=1}, sessions={}, executed=2]",
                Snapshot.of(2, 1, values, sessions, 2).toString());
        var withMembers = Snapshot.of(2, 1, values, sessions, 2, two);
        assertEquals("Snapshot[index=2, term=1, values={x=1}, sessions={}, executed=2, membership=n1,n2]",
                withMembers.toString());
        assertEquals(two, withMembers.membership());
        assertEquals(null, Snapshot.of(2, 1, values, sessions, 2).membership());
        // The vote lease is off by default, and every switch keeps the others.
        var plain = new RaftConfig(20, 40, 8);
        assertFalse(plain.voteLease());
        assertEquals(new RaftConfig(20, 40, 8, false, false, 0, false), plain);
        assertEquals(new RaftConfig(20, 40, 8, false, false, 0, true), plain.withVoteLease(true));
        var leased = plain.withVoteLease(true);
        assertTrue(leased.withPreVote(true).withCheckQuorum(true).withSnapshotThreshold(4).voteLease());
        assertEquals(new RaftConfig(20, 40, 8, true, true, 4, false),
                leased.withPreVote(true).withCheckQuorum(true).withSnapshotThreshold(4).withVoteLease(false));
        // Observations validate their fields.
        var change = new AddServer(M3);
        for (Runnable invalid : List.<Runnable>of(
                () -> new MembershipAdopted(-1, two),
                () -> new MembershipChangeStarted(0, change),
                () -> new MembershipChangeCommitted(0, change, 1),
                () -> new MembershipChangeCommitted(1, change, 0),
                () -> new MembershipChangeAborted(0, change, MembershipChangeAborted.Reason.TIMEOUT))) {
            assertThrows(IllegalArgumentException.class, invalid::run);
        }
        for (Runnable missing : List.<Runnable>of(
                () -> new MembershipAdopted(0, null),
                () -> new MembershipChangeStarted(1, null),
                () -> new MembershipChangeCommitted(1, null, 1),
                () -> new MembershipChangeAborted(1, change, null),
                () -> new MembershipChangeRejected(null, MembershipChangeRejected.Reason.BUSY),
                () -> new MembershipChangeRejected(change, null))) {
            assertThrows(NullPointerException.class, missing::run);
        }
        assertEquals("MembershipAdopted[index=0, membership=-]", new MembershipAdopted(0, Membership.EMPTY).toString());
    }

    /** Bootstrap memberships: n1 to n3 are members, n4 and n5 spares. */
    private static java.util.Map<NodeId, Membership> bootstraps() {
        var three = members(M1, M2, M3);
        return java.util.Map.of(M1, three, M2, three, M3, three, M4, Membership.EMPTY, M5, Membership.EMPTY);
    }

    private static List<String> membershipViolations(List<TraceEvent> trace) {
        return RaftInvariants.violations(trace, bootstraps());
    }

    private void monitorCountsVotesOverTheLeadersOwnMembership() {
        // n1 leads with its own vote and n2's: two of its three members.
        var elected = List.of(state(1, 1, 1, Role.CANDIDATE, 1, 0), state(2, 2, 1, Role.FOLLOWER, 1, 0),
                state(3, 1, 1, Role.LEADER, 1, 1));
        assertEquals(List.of(), membershipViolations(elected));
        // A spare's vote does not count.
        var spareVote = List.of(state(1, 1, 1, Role.CANDIDATE, 1, 0), state(2, 4, 1, Role.FOLLOWER, 1, 0),
                state(3, 1, 1, Role.LEADER, 1, 1));
        assertEquals(List.of("t=3 n1: leader in term 1 with only 1 observed votes of 3"), membershipViolations(spareVote));
        // Once n4's membership has four members, n4 needs three of their votes; its own counts.
        var grown = observed(1, 4, new MembershipAdopted(2, members(M1, M2, M3, M4)));
        var twoOfFour = List.of(grown, state(2, 4, 2, Role.CANDIDATE, 4, 0), state(3, 1, 2, Role.FOLLOWER, 4, 0),
                state(4, 4, 2, Role.LEADER, 4, 4));
        assertEquals(List.of("t=4 n4: leader in term 2 with only 2 observed votes of 4"), membershipViolations(twoOfFour));
        var threeOfFour = List.of(grown, state(2, 4, 2, Role.CANDIDATE, 4, 0), state(3, 1, 2, Role.FOLLOWER, 4, 0),
                state(3, 2, 2, Role.FOLLOWER, 4, 0), state(4, 4, 2, Role.LEADER, 4, 4));
        assertEquals(List.of(), membershipViolations(threeOfFour));
        // A leader outside its own membership: its own vote does not count.
        var outside = List.of(observed(1, 1, new MembershipAdopted(2, members(M2, M3))), state(2, 1, 2, Role.CANDIDATE, 1, 0),
                state(3, 2, 2, Role.FOLLOWER, 1, 0), state(4, 1, 2, Role.LEADER, 1, 1));
        assertEquals(List.of("t=4 n1: leader in term 2 with only 1 observed votes of 2"), membershipViolations(outside));
        // Without a bootstrap for a server, or without any, the monitor refuses to guess.
        assertThrows(IllegalArgumentException.class, () -> membershipViolations(List.of(state(1, 6, 1, Role.LEADER, 6, 6))));
        assertThrows(IllegalArgumentException.class, () -> RaftInvariants.violations(elected, java.util.Map.of()));
    }

    private void monitorChecksTransferTargets() {
        // ADR-0033: whoever chose it, a transfer goes to another node; with memberships, to another member.
        assertSingleViolation("t=5 n1: started a transfer to itself", append(leading(), observed(5, 1, new TransferStarted(1, M1))));
        assertEquals(List.of(), RaftInvariants.violations(append(leading(), observed(5, 1, new TransferStarted(1, M4))), 5));
        var elected = List.of(state(1, 1, 1, Role.CANDIDATE, 1, 0), state(2, 2, 1, Role.FOLLOWER, 1, 0),
                state(3, 1, 1, Role.LEADER, 1, 1));
        assertEquals(List.of(), membershipViolations(append(elected, observed(5, 1, new TransferStarted(1, M3)))));
        // n4 is a spare: a learner at most, never a member until a configuration entry makes it one.
        assertEquals(List.of("t=5 n1: started a transfer to n4, outside its membership n1,n2,n3"),
                membershipViolations(append(elected, observed(5, 1, new TransferStarted(1, M4)))));
        var grown = new ArrayList<TraceEvent>(elected);
        grown.add(observed(4, 1, new MembershipAdopted(2, members(M1, M2, M3, M4))));
        assertEquals(List.of(), membershipViolations(append(grown, observed(5, 1, new TransferStarted(1, M4)))));
        assertEquals(List.of("t=5 n1: started a transfer to itself"),
                membershipViolations(append(elected, observed(5, 1, new TransferStarted(1, M1)))));
        assertThrows(NullPointerException.class, () -> new AutoTransferRejected(null));
    }

    /** n1 leads term 1 of n1 to n3 and has applied its no-op at index 1. */
    private static List<TraceEvent> leadingAndApplied() {
        return List.of(state(1, 1, 1, Role.CANDIDATE, 1, 0), state(2, 2, 1, Role.FOLLOWER, 1, 0),
                state(3, 1, 1, Role.LEADER, 1, 1), observed(3, 1, new EntryAppended(1, 1, RaftNode.NOOP)),
                applied(4, 1, 1, 1, RaftNode.NOOP));
    }

    private static TraceEvent configAppended(long tick, int node, long index, long term, Membership membership) {
        return observed(tick, node, new EntryAppended(index, term, RaftNode.CONFIG, membership));
    }

    private void monitorChecksConfigurationDiscipline() {
        var four = members(M1, M2, M3, M4);
        var adding = append(append(leadingAndApplied(), configAppended(5, 1, 2, 1, four)),
                observed(5, 1, new MembershipAdopted(2, four)));
        assertEquals(List.of(), membershipViolations(adding));
        // Two servers at once.
        assertEquals(List.of("t=5 n1: appended configuration n1,n2,n3,n4,n5 at index 2, which may not follow n1,n2,n3"),
                membershipViolations(append(leadingAndApplied(), configAppended(5, 1, 2, 1, four.with(M5)))));
        // Before an entry of its term was applied (the 2015 fix): here nothing was applied yet.
        var notApplied = leadingAndApplied().subList(0, 4);
        assertEquals(List.of("t=5 n1: appended configuration entry 2 in term 1 before applying an entry of that term"),
                membershipViolations(append(notApplied, configAppended(5, 1, 2, 1, four))));
        // An entry of an earlier term does not count.
        var earlier = List.of(applied(1, 1, 1, 1, "a"), state(2, 1, 2, Role.CANDIDATE, 1, 0),
                state(3, 2, 2, Role.FOLLOWER, 1, 0), state(4, 1, 2, Role.LEADER, 1, 1));
        assertEquals(List.of("t=5 n1: appended configuration entry 2 in term 2 before applying an entry of that term"),
                membershipViolations(append(earlier, configAppended(5, 1, 2, 2, four))));
        // Before applying the entry its membership comes from: a second change while the first is uncommitted.
        var five = four.with(M5);
        assertEquals(List.of("t=6 n1: appended configuration entry 3 having applied through 1, before its configuration entry 2"),
                membershipViolations(append(adding, configAppended(6, 1, 3, 1, five))));
        var appliedConfig = new TraceEvent.Observed(new SimTime(6), M1, new EntryApplied(2, 1, RaftNode.CONFIG, null, false, four));
        assertEquals(List.of(), membershipViolations(append(append(adding, appliedConfig), configAppended(7, 1, 3, 1, five))));
        // A recovery forgets what the incarnation applied; a snapshot counts as applied, with its term.
        var recovered = append(leadingAndApplied(), new TraceEvent.Recovered(new SimTime(5), M1));
        assertEquals(List.of("t=6 n1: appended configuration entry 2 in term 1 before applying an entry of that term"),
                membershipViolations(append(recovered, configAppended(6, 1, 2, 1, four))));
        var restored = append(recovered, observed(5, 1, new SnapshotRestored(1, 1)));
        assertEquals(List.of(), membershipViolations(append(restored, configAppended(6, 1, 2, 1, four))));
        // Memberships are durable: after a crash n1's is still n1 to n4, so adding n5 is one server apart.
        var adopted = append(append(adding, appliedConfig), new TraceEvent.Recovered(new SimTime(8), M1));
        var reapplied = new TraceEvent.Observed(new SimTime(9), M1, new EntryApplied(2, 1, RaftNode.CONFIG, null, false, four));
        var afterRecovery = append(append(adopted, applied(9, 1, 1, 1, RaftNode.NOOP)), reapplied);
        assertEquals(List.of(), membershipViolations(append(afterRecovery, configAppended(10, 1, 3, 1, five))));
        // Without memberships the monitor cannot judge a configuration entry.
        assertEquals(List.of("t=5 n1: appended configuration entry 2 without a known membership"),
                RaftInvariants.violations(append(leadingAndApplied(), configAppended(5, 1, 2, 1, four)), 3));
    }

    private void monitorChecksJointConfigurations() {
        var three = members(M1, M2, M3);
        var next = members(M1, M4, M5);
        var joint = three.jointWith(next);
        // n1 enters C_old,new from its own membership, and leaves it for C_new once it has applied it.
        var entering = append(append(leadingAndApplied(), configAppended(5, 1, 2, 1, joint)),
                observed(5, 1, new MembershipAdopted(2, joint)));
        assertEquals(List.of(), membershipViolations(entering));
        var appliedJoint = observed(6, 1, new EntryApplied(2, 1, RaftNode.CONFIG, null, false, joint));
        assertEquals(List.of(), membershipViolations(append(append(entering, appliedJoint), configAppended(7, 1, 3, 1, next))));
        // Back to C_old, or on to C_new before C_old,new is applied.
        assertEquals(List.of("t=7 n1: appended configuration n1,n2,n3 at index 3, which may not follow n1,n2,n3->n1,n4,n5"),
                membershipViolations(append(append(entering, appliedJoint), configAppended(7, 1, 3, 1, three))));
        assertEquals(List.of("t=6 n1: appended configuration entry 3 having applied through 1, before its configuration entry 2"),
                membershipViolations(append(entering, configAppended(6, 1, 3, 1, next))));
        // Straight from C_old to C_new (Figure 4.2), or into a joint configuration that leaves another membership.
        assertEquals(List.of("t=5 n1: appended configuration n1,n4,n5 at index 2, which may not follow n1,n2,n3"),
                membershipViolations(append(leadingAndApplied(), configAppended(5, 1, 2, 1, next))));
        assertEquals(List.of("t=5 n1: appended configuration n1,n2->n1,n4,n5 at index 2, which may not follow n1,n2,n3"),
                membershipViolations(append(leadingAndApplied(), configAppended(5, 1, 2, 1, members(M1, M2).jointWith(next)))));
        // Under C_old,new a leader needs a majority of each half: n1, n2, and n3 are all of C_old but one of C_new.
        var adopted = observed(1, 1, new MembershipAdopted(2, joint));
        var oldOnly = List.of(adopted, state(2, 1, 2, Role.CANDIDATE, 1, 0), state(3, 2, 2, Role.FOLLOWER, 1, 0),
                state(3, 3, 2, Role.FOLLOWER, 1, 0), state(4, 1, 2, Role.LEADER, 1, 1));
        assertEquals(List.of("t=4 n1: leader in term 2 with only 3 observed votes of 5, not a majority of both halves of"
                + " n1,n2,n3->n1,n4,n5"), membershipViolations(oldOnly));
        var both = List.of(adopted, state(2, 1, 2, Role.CANDIDATE, 1, 0), state(3, 2, 2, Role.FOLLOWER, 1, 0),
                state(3, 4, 2, Role.FOLLOWER, 1, 0), state(4, 1, 2, Role.LEADER, 1, 1));
        assertEquals(List.of(), membershipViolations(both));
        // At the end, an applied entry must be on a majority of each half of a committed C_old,new.
        var leader = state(1, 1, 1, Role.LEADER, 1, 1);
        var config = observed(3, 1, new EntryApplied(2, 1, RaftNode.CONFIG, null, false, joint));
        var trace = List.of(leader, applied(2, 1, 1, 1, "a"), config);
        var full = List.of(e(1, "a"), LogEntry.configuration(1, joint));
        var offsets = new TreeMap<NodeId, Long>();
        for (int node = 1; node <= 5; node++) {
            offsets.put(new NodeId(node), 0L);
        }
        assertEquals(List.of(), RaftInvariants.logViolations(logs(full, List.of(), full, full, List.of()), offsets, three, trace));
        assertEquals(List.of("applied entry 1 LogEntry[term=1, command=a] is stored on only 3 of 5 logs",
                "applied entry 2 LogEntry[term=1, command=config, membership=n1,n2,n3->n1,n4,n5] is stored on only 3 of 5 logs"),
                RaftInvariants.logViolations(logs(full, full, full, List.of(), List.of()), offsets, three, trace));
    }

    /**
     * The build audit's gaps (v1.21): C_new waits for an applied entry of its own term like any configuration entry
     * (the 2015 rule), and a committed C_old,new's applied entries must be stored on a majority of each half, not of
     * C_new alone.
     */
    private void monitorHoldsCNewToItsTermAndFinalLogsToBothHalves() {
        var three = members(M1, M2, M3);
        var next = members(M1, M4, M5);
        var joint = three.jointWith(next);
        var entering = append(append(leadingAndApplied(), configAppended(5, 1, 2, 1, joint)),
                observed(5, 1, new MembershipAdopted(2, joint)));
        // n1 applies C_old,new, then leads term 2 with n2's and n4's votes (both halves) and appends C_new at once.
        var heir = new ArrayList<>(append(entering, observed(6, 1, new EntryApplied(2, 1, RaftNode.CONFIG, null, false, joint))));
        heir.add(state(7, 1, 2, Role.CANDIDATE, 1, 0));
        heir.add(state(8, 2, 2, Role.FOLLOWER, 1, 0));
        heir.add(state(8, 4, 2, Role.FOLLOWER, 1, 0));
        heir.add(state(9, 1, 2, Role.LEADER, 1, 1));
        heir.add(configAppended(9, 1, 3, 2, next));
        assertEquals(List.of("t=9 n1: appended configuration entry 3 in term 2 before applying an entry of that term"),
                membershipViolations(heir));
        // Final logs: n1, n4, and n5 are all of C_new but one of C_old.
        var leader = state(1, 1, 1, Role.LEADER, 1, 1);
        var config = observed(3, 1, new EntryApplied(2, 1, RaftNode.CONFIG, null, false, joint));
        var trace = List.of(leader, applied(2, 1, 1, 1, "a"), config);
        var full = List.of(e(1, "a"), LogEntry.configuration(1, joint));
        var offsets = new TreeMap<NodeId, Long>();
        for (int node = 1; node <= 5; node++) {
            offsets.put(new NodeId(node), 0L);
        }
        assertEquals(List.of("applied entry 1 LogEntry[term=1, command=a] is stored on only 3 of 5 logs",
                "applied entry 2 LogEntry[term=1, command=config, membership=n1,n2,n3->n1,n4,n5] is stored on only 3 of 5 logs"),
                RaftInvariants.logViolations(logs(full, List.of(), List.of(), full, full), offsets, three, trace));
    }

    private void logMonitorCountsTheLatestCommittedMembership() {
        var three = members(M1, M2, M3);
        var four = members(M1, M2, M3, M4);
        var leader = state(1, 1, 1, Role.LEADER, 1, 1);
        var config = new TraceEvent.Observed(new SimTime(3), M1, new EntryApplied(2, 1, RaftNode.CONFIG, null, false, four));
        var trace = List.of(leader, applied(2, 1, 1, 1, "a"), config, applied(4, 1, 3, 1, "b"));
        assertEquals(three, RaftInvariants.committedMembership(List.of(leader, applied(2, 1, 1, 1, "a")), three));
        assertEquals(four, RaftInvariants.committedMembership(trace, three));
        // A later configuration at a lower index does not replace the highest one.
        var lower = new TraceEvent.Observed(new SimTime(5), M2, new EntryApplied(1, 1, RaftNode.CONFIG, null, false, three));
        assertEquals(four, RaftInvariants.committedMembership(append(trace, lower), Membership.EMPTY));
        var full = List.of(e(1, "a"), LogEntry.configuration(1, four), e(1, "b"));
        var stale = List.of(e(1, "a"));
        var offsets = new TreeMap<NodeId, Long>();
        for (int node = 1; node <= 5; node++) {
            offsets.put(new NodeId(node), 0L);
        }
        // Three of the four members store entry 3: a majority of the committed membership.
        assertEquals(List.of(), RaftInvariants.logViolations(logs(full, full, stale, full, stale), offsets, three, trace));
        // Two of four is not, and a spare's log (n5) does not count however complete.
        assertEquals(List.of("applied entry 2 LogEntry[term=1, command=config, membership=n1,n2,n3,n4] is stored on only"
                + " 2 of 4 logs", "applied entry 3 LogEntry[term=1, command=b] is stored on only 2 of 4 logs"),
                RaftInvariants.logViolations(logs(full, stale, stale, full, full), offsets, three, trace));
        // Without a bootstrap, every log's node is a member until a configuration entry applies: then it counts.
        assertEquals(RaftInvariants.logViolations(logs(full, stale, stale, full, full), offsets, three, trace),
                RaftInvariants.logViolations(logs(full, stale, stale, full, full), offsets, trace));
        var unchanged = List.of(leader, applied(2, 1, 1, 1, "a"));
        assertEquals(List.of(), RaftInvariants.logViolations(logs(full, stale, stale, full, full), offsets, unchanged));
        assertEquals(List.of("applied entry 1 LogEntry[term=1, command=a] is stored on only 2 of 5 logs"),
                RaftInvariants.logViolations(logs(full, List.of(), List.of(), full, List.of()), offsets, unchanged));
        // Every member of the committed membership needs a final log.
        var missing = new TreeMap<NodeId, List<LogEntry>>(logs(full, full, full));
        var threeOffsets = new TreeMap<NodeId, Long>(java.util.Map.of(M1, 0L, M2, 0L, M3, 0L));
        assertThrows(IllegalArgumentException.class, () -> RaftInvariants.logViolations(missing, threeOffsets, three, trace));
    }

    private void sessionsCountEverythingBelowTheirFloorAsExecuted() {
        var n6 = new NodeId(6);
        var n7 = new NodeId(7);
        var sessions = new Sessions();
        assertTrue(runs(sessions, new RequestId(n6, 1)));
        assertFalse(runs(sessions, new RequestId(n6, 1)));
        assertTrue(runs(sessions, new RequestId(n6, 4, 2)));
        // The floor rose to 2: 1 is forgotten, and still counts as executed; 2 and 3 may still run.
        assertEquals("{n6=[4]}", sessions.executed().toString());
        assertEquals("{n6=2}", sessions.floors().toString());
        assertFalse(runs(sessions, new RequestId(n6, 1, 1)));
        assertTrue(runs(sessions, new RequestId(n6, 3, 1)));
        // A lower floor never lowers it; a copy of 4 with a higher floor is a duplicate that still raises it.
        assertEquals("{n6=2}", sessions.floors().toString());
        assertFalse(runs(sessions, new RequestId(n6, 4, 4)));
        assertEquals("{n6=[4]}", sessions.executed().toString());
        assertEquals("{n6=4}", sessions.floors().toString());
        assertFalse(runs(sessions, new RequestId(n6, 3)));
        // Each client has its own session; the largest is the most numbers one of them keeps.
        assertTrue(runs(sessions, new RequestId(n7, 1)));
        assertEquals(1, sessions.largest());
        assertEquals(0, new Sessions().largest());
        var snapshot = Snapshot.of(5, 1, java.util.Map.of(), sessions.executed(), sessions.floors(), 4, null);
        assertEquals("{n6=[4], n7=[1]}", snapshot.sessions().toString());
        var loaded = new Sessions();
        loaded.load(snapshot);
        assertEquals(sessions.executed(), loaded.executed());
        assertEquals(sessions.floors(), loaded.floors());
        assertFalse(runs(loaded, new RequestId(n6, 2)));
        loaded.clear();
        assertTrue(runs(loaded, new RequestId(n6, 2)));
    }

    private void snapshotsKeepFloorsAndPrintThemFirst() {
        var n6 = new NodeId(6);
        var n7 = new NodeId(7);
        var values = java.util.Map.of("x", "1");
        var sessions = java.util.Map.of(n6, java.util.Set.of(5L, 6L, 7L, 9L), n7, java.util.Set.of(1L));
        var floors = java.util.Map.of(n6, 5L, new NodeId(8), 3L);
        var snapshot = Snapshot.of(9, 2, values, sessions, floors, 8, null);
        assertEquals("Snapshot[index=9, term=2, values={x=1}, sessions={n6:<5,5-7,9, n7:1, n8:<3}, executed=8]",
                snapshot.toString());
        assertThrows(UnsupportedOperationException.class, () -> snapshot.floors().put(n7, 1L));
        // Without floors a snapshot prints as before, and every older constructor keeps none.
        assertEquals("Snapshot[index=9, term=2, values={x=1}, sessions={n6:5-7,9, n7:1}, executed=8]",
                Snapshot.of(9, 2, values, sessions, 8).toString());
        assertEquals(java.util.Map.of(), Snapshot.of(9, 2, values, sessions, 8).floors());
        // A floor is at least 1, and a session keeps nothing below its floor.
        assertThrows(IllegalArgumentException.class, () -> Snapshot.of(9, 2, values, sessions, java.util.Map.of(n7, 0L), 8,
                null));
        assertThrows(IllegalArgumentException.class, () -> Snapshot.of(9, 2, values, sessions, java.util.Map.of(n6, 6L), 8,
                null));
    }

    /** Whether the request runs in its implicit session (ADR-0016, ADR-0022). */
    private static boolean runs(Sessions sessions, RequestId request) {
        return sessions.execute(request, 0, 1) == Sessions.Verdict.RUNS;
    }
}
