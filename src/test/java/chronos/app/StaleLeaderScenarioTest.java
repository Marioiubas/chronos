package chronos.app;

import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.experiment.ScenarioRun;
import chronos.experiment.Series;
import chronos.experiment.TimeMetric;
import chronos.experiment.Timeline;
import chronos.network.TraceEvent;
import java.util.List;
import java.util.OptionalLong;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The stale-leader demo (ADR-0013): what happens to commands sent to a leader cut off alone. */
public final class StaleLeaderScenarioTest {
    private static final RaftConfig CHECKING = RaftScenario.CONFIG.withCheckQuorum(true);

    public static List<TestCase> cases() {
        var suite = new StaleLeaderScenarioTest();
        return List.of(
                new TestCase("StaleLeaderScenarioTest.withoutCheckQuorumEveryCommandToTheOldLeaderIsLost", suite::withoutCheckQuorumEveryCommandToTheOldLeaderIsLost),
                new TestCase("StaleLeaderScenarioTest.withCheckQuorumTheOldLeaderRefusesTheLaterCommands", suite::withCheckQuorumTheOldLeaderRefusesTheLaterCommands),
                new TestCase("StaleLeaderScenarioTest.renderingRepeatsAndNamesTheOptions", suite::renderingRepeatsAndNamesTheOptions),
                new TestCase("StaleLeaderScenarioTest.scheduleWaitsForTheFirstLeader", suite::scheduleWaitsForTheFirstLeader),
                new TestCase("StaleLeaderScenarioTest.timelineMatchesTheHandCheckedTrace", suite::timelineMatchesTheHandCheckedTrace),
                new TestCase("StaleLeaderScenarioTest.runsOnOtherClusterSizes", suite::runsOnOtherClusterSizes)
        );
    }

    /** The outcome of each command to the old leader, x=1 to x=8. */
    private static List<String> oldLeaderOutcomes(StaleLeaderScenario.Run run) {
        return run.sent().stream().filter(sent -> sent.command().startsWith("x="))
                .map(sent -> StaleLeaderScenario.outcome(run.cluster(), sent.command())).toList();
    }

    private void withoutCheckQuorumEveryCommandToTheOldLeaderIsLost() {
        for (RaftConfig config : List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true))) {
            for (long seed = 1; seed <= 10; seed++) {
                var run = StaleLeaderScenario.run(config, new NetworkConditions(seed, 0, 0));
                assertEquals(List.of(), run.cluster().violations());
                // The cut leaves the old leader alone, with nobody on its side.
                assertTrue(run.cluster().network().trace().stream().anyMatch(event ->
                        event instanceof TraceEvent.Partitioned(_, List<NodeId> side, _)
                                && side.equals(List.of(run.oldLeader()))));
                // It accepts all eight and can commit none; after the heal they are overwritten.
                assertEquals(java.util.Collections.nCopies(8, "lost"), oldLeaderOutcomes(run));
                // y=1 goes to the other side's leader, which commits it.
                var side = run.sent().stream().filter(sent -> sent.command().equals("y=1")).findFirst().orElseThrow();
                assertFalse(side.target().equals(run.oldLeader()));
                assertEquals("applied", StaleLeaderScenario.outcome(run.cluster(), "y=1"));
                assertTrue(run.sent().stream().allMatch(sent -> sent.command().equals("y=1")
                        || sent.target().equals(run.oldLeader())));
                assertTrue(run.cluster().converged());
            }
        }
    }

    private void withCheckQuorumTheOldLeaderRefusesTheLaterCommands() {
        // The old leader steps down within two windows (40 ticks) of the cut, and the commands
        // arrive 10, 20, ..., 80 ticks after it: the first is always accepted (the window that
        // holds the cut still has replies), at most the first four are, and the rest are refused.
        for (RaftConfig config : List.of(CHECKING, CHECKING.withPreVote(true))) {
            for (long seed = 1; seed <= 10; seed++) {
                var run = StaleLeaderScenario.run(config, new NetworkConditions(seed, 0, 0));
                assertEquals(List.of(), run.cluster().violations());
                List<String> outcomes = oldLeaderOutcomes(run);
                long lost = outcomes.stream().takeWhile("lost"::equals).count();
                assertTrue(lost >= 1 && lost <= 4);
                assertEquals(java.util.Collections.nCopies(8 - (int) lost, "rejected"),
                        outcomes.subList((int) lost, 8));
                assertTrue(run.cluster().converged());
            }
        }
    }

    private void renderingRepeatsAndNamesTheOptions() {
        var both = CHECKING.withPreVote(true);
        var first = StaleLeaderScenario.render(both, NetworkConditions.FIXED);
        assertEquals(first, StaleLeaderScenario.render(both, NetworkConditions.FIXED));
        assertTrue(first.get(0).contains(" scenario=raft-stale-leader-prevote-checkquorum "));
        assertTrue(StaleLeaderScenario.render(RaftScenario.CONFIG, NetworkConditions.FIXED).get(0)
                .contains(" scenario=raft-stale-leader "));
        String summary = first.getLast();
        assertTrue(summary.startsWith("# stale-leader old-leader=n"));
        assertTrue(summary.contains(" outcome=x=1:lost,"));
        assertTrue(summary.contains(",x=8:rejected leaders="));
        assertTrue(summary.endsWith("converged=yes invariants=ok"));
    }

    private void scheduleWaitsForTheFirstLeader() {
        // The seed of EXP-0013's aborted attempt: with PreVote and 50 per mille loss, n4 first
        // leads at t=101, so every time moves 21 ticks later, as in the partition scenario.
        var run = StaleLeaderScenario.run(RaftScenario.CONFIG.withPreVote(true), new NetworkConditions(14, 2, 50));
        assertEquals(21L, run.delay());
        assertEquals(new NodeId(4), run.oldLeader());
        assertEquals(List.of(111L, 121L, 131L, 141L, 151L, 161L, 171L, 171L, 181L),
                run.sent().stream().map(sent -> sent.at().ticks()).toList());
        assertEquals("y=1", run.sent().get(7).command());
        var faults = run.cluster().network().trace().stream()
                .filter(event -> event instanceof TraceEvent.FaultEvent).map(TraceEvent::time).toList();
        assertEquals(List.of(new SimTime(101), new SimTime(191)), faults);
        assertEquals(new SimTime(321), run.cluster().network().now());
        assertTrue(StaleLeaderScenario.render(RaftScenario.CONFIG.withPreVote(true), new NetworkConditions(14, 2, 50))
                .getLast().startsWith("# stale-leader delay=21 old-leader=n4 "));
    }

    private void timelineMatchesTheHandCheckedTrace() {
        // The golden master (ADR-0014): n1 leads term 1 from t=31, is cut off at t=80, and steps
        // down at t=111; n4 leads term 2 from t=104; the heal at t=170 changes no leader.
        var run = StaleLeaderScenario.run(CHECKING.withPreVote(true), NetworkConditions.FIXED);
        var timeline = Timeline.of(new ScenarioRun(run.cluster(), run.events()));
        assertEquals(300L, timeline.end());
        assertEquals(List.of(0L, 1L, 1L, 0L, 0L, 1L), List.of(30L, 31L, 79L, 80L, 103L, 104L).stream()
                .map(tick -> timeline.value(Series.AVAILABLE, tick)).toList());
        assertEquals(List.of(1L, 1L, 2L, 2L, 1L, 1L), List.of(31L, 80L, 104L, 110L, 111L, 300L).stream()
                .map(tick -> timeline.value(Series.LEADERS, tick)).toList());
        assertEquals(OptionalLong.of(24), timeline.metric(TimeMetric.UNAVAILABLE_TICKS));
        assertEquals(OptionalLong.of(31), timeline.metric(TimeMetric.STALE_TICKS));
        assertEquals(OptionalLong.of(104), timeline.metric(TimeMetric.SETTLED_TICK));
        assertEquals(2L, timeline.value(Series.TERM, 300));
        assertEquals(0L, timeline.value(Series.APPLIED_SPREAD, 300));
    }

    /** The old leader is cut off alone from every other node, on three or seven nodes too (ADR-0015). */
    private void runsOnOtherClusterSizes() {
        assertEquals(StaleLeaderScenario.run(CHECKING, NetworkConditions.FIXED).cluster().network().trace(),
                StaleLeaderScenario.run(RaftScenario.NODES, RaftScenario.LATENCY, CHECKING, NetworkConditions.FIXED).cluster().network().trace());
        for (int nodes : List.of(3, 7)) {
            for (long seed = 1; seed <= 3; seed++) {
                var plain = StaleLeaderScenario.run(nodes, RaftScenario.LATENCY, RaftScenario.CONFIG, new NetworkConditions(seed, 0, 0));
                assertEquals(nodes, plain.cluster().members().size());
                assertTrue(plain.cluster().network().trace().stream().anyMatch(event ->
                        event instanceof TraceEvent.Partitioned(_, List<NodeId> side, List<NodeId> rest)
                                && side.equals(List.of(plain.oldLeader())) && rest.size() == nodes - 1));
                assertEquals(java.util.Collections.nCopies(8, "lost"), oldLeaderOutcomes(plain));
                assertEquals("applied", StaleLeaderScenario.outcome(plain.cluster(), "y=1"));
                assertEquals(List.of(), plain.cluster().violations());
                // With CheckQuorum the old leader steps down and refuses the later commands.
                var checked = StaleLeaderScenario.run(nodes, RaftScenario.LATENCY, CHECKING, new NetworkConditions(seed, 0, 0));
                assertTrue(oldLeaderOutcomes(checked).contains("rejected"));
                assertEquals(List.of(), checked.cluster().violations());
            }
        }
        assertThrows(IllegalArgumentException.class,
                () -> StaleLeaderScenario.run(2, RaftScenario.LATENCY, RaftScenario.CONFIG, NetworkConditions.FIXED));
    }
}
