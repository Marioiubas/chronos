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
                new TestCase("RaftValuesTest.monitorReportsEachFabricatedViolation", suite::monitorReportsEachFabricatedViolation)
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
}
