package chronos.app;

import chronos.consensus.ClientPolicy;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.NetworkConditions;
import chronos.network.TraceFormat;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** v1.11 pipeline demo (ADR-0022): a client with several writes in flight. */
public final class PipelineScenarioTest {
    private static final List<RaftConfig> CONFIGS = List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true),
            RaftScenario.CONFIG.withCheckQuorum(true), RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true));

    public static List<TestCase> cases() {
        var suite = new PipelineScenarioTest();
        return List.of(
                new TestCase("PipelineScenarioTest.aWiderWindowFinishesSoonerAndKeepsAWindowOfNumbers", suite::aWiderWindowFinishesSoonerAndKeepsAWindowOfNumbers),
                new TestCase("PipelineScenarioTest.writesInFlightMayExecuteOutOfOrder", suite::writesInFlightMayExecuteOutOfOrder),
                new TestCase("PipelineScenarioTest.runsOnOtherClusterSizesAndParsesItsWindow", suite::runsOnOtherClusterSizesAndParsesItsWindow),
                new TestCase("PipelineScenarioTest.renderingRepeatsAndSummarizes", suite::renderingRepeatsAndSummarizes),
                new TestCase("PipelineScenarioTest.withoutJitterAFifoRunIsThePlainRunNamingPredecessors", suite::withoutJitterAFifoRunIsThePlainRunNamingPredecessors),
                new TestCase("PipelineScenarioTest.withJitterFifoOrderHoldsWhereThePlainRunReorders", suite::withJitterFifoOrderHoldsWhereThePlainRunReorders),
                new TestCase("PipelineScenarioTest.aFifoWindowOfOneIsThePlainWindowOfOne", suite::aFifoWindowOfOneIsThePlainWindowOfOne),
                new TestCase("PipelineScenarioTest.fifoWindowsNeverReorderUnderJitterAndLoss", suite::fifoWindowsNeverReorderUnderJitterAndLoss)
        );
    }

    private static RunMetrics metrics(PipelineScenario.Run run) {
        return RunMetrics.of(new ScenarioRun(run.cluster(), run.events()));
    }

    private static long value(RunMetrics metrics, Metric metric) {
        return metrics.get(metric).orElseThrow();
    }

    /** ADR-0028: the demo's run on its five servers, with FIFO order or without. */
    private static PipelineScenario.Run run(int window, boolean fifo, NetworkConditions conditions) {
        return PipelineScenario.run(window, fifo, RaftScenario.NODES, RaftScenario.LATENCY, RaftScenario.CONFIG, conditions);
    }

    private static List<String> lines(PipelineScenario.Run run) {
        return run.cluster().network().trace().stream().map(TraceFormat::line).toList();
    }

    /** The {@code held=N} field of a FIFO summary line. */
    private static long held(String summary) {
        String field = summary.substring(summary.indexOf(" held=") + " held=".length());
        return Long.parseLong(field.substring(0, field.indexOf(' ')));
    }

    private void aWiderWindowFinishesSoonerAndKeepsAWindowOfNumbers() {
        // Without faults n1 leads before t=40, and every window of writes takes one round of 8 ticks (four
        // latencies): sent at t, appended at t+2, acknowledged at t+6, answered at t+8. Sixteen writes take 16/W
        // rounds. The last write's floor leaves W numbers in each session; a window of 1 sends no floor and keeps 16.
        for (int window : PipelineScenario.WINDOWS) {
            var run = PipelineScenario.run(window, RaftScenario.CONFIG, NetworkConditions.FIXED);
            var metrics = metrics(run);
            assertEquals(40L + 8L * (16 / window), value(metrics, Metric.CLIENT_FINISH));
            assertEquals(16L, value(metrics, Metric.CLIENT_COMPLETED));
            assertEquals(0L, value(metrics, Metric.CLIENT_DUPLICATES));
            assertEquals(0L, value(metrics, Metric.REORDERED_WRITES));
            assertEquals((long) (window == 1 ? 16 : window), value(metrics, Metric.SESSION_SIZE));
            assertEquals(new NodeId(6), run.client());
            for (NodeId server : run.cluster().members()) {
                assertEquals("16", run.cluster().node(server).value("x"));
            }
            assertEquals(List.of(), run.cluster().violations());
        }
    }

    private void writesInFlightMayExecuteOutOfOrder() {
        // Under jitter (development seeds 1-10, ADR-0022 item 5): one write at a time is never reordered; with four
        // in flight, requests sent in one tick overtake each other, so most runs reorder some. Nothing runs twice.
        long reorderedOneAtATime = 0;
        long runsReorderedFourAtATime = 0;
        for (RaftConfig config : CONFIGS) {
            for (long seed = 1; seed <= 10; seed++) {
                var conditions = new NetworkConditions(seed, 2, 0);
                var one = metrics(PipelineScenario.run(1, config, conditions));
                var four = metrics(PipelineScenario.run(4, config, conditions));
                reorderedOneAtATime += value(one, Metric.REORDERED_WRITES);
                runsReorderedFourAtATime += value(four, Metric.REORDERED_WRITES) > 0 ? 1 : 0;
                for (RunMetrics metrics : List.of(one, four)) {
                    assertEquals(0L, value(metrics, Metric.VIOLATIONS));
                    assertEquals(0L, value(metrics, Metric.CLIENT_DUPLICATES));
                    assertEquals(16L, value(metrics, Metric.CLIENT_COMPLETED));
                }
            }
        }
        assertEquals(0L, reorderedOneAtATime);
        assertTrue(runsReorderedFourAtATime >= 30);
        // A reordered run's last value need not be the last write: seed 5 at jitter 2 reorders three writes.
        var reordered = PipelineScenario.run(4, RaftScenario.CONFIG, new NetworkConditions(5, 2, 0));
        assertEquals(3L, value(metrics(reordered), Metric.REORDERED_WRITES));
    }

    private void runsOnOtherClusterSizesAndParsesItsWindow() {
        for (int nodes : List.of(3, 7)) {
            var run = PipelineScenario.run(4, nodes, RaftScenario.LATENCY, RaftScenario.CONFIG, NetworkConditions.FIXED);
            assertEquals(nodes, run.cluster().members().size());
            assertEquals(new NodeId(nodes + 1), run.client());
            // EXP-0026's client: exactly once from t=40, retrying after 20 ticks, with the window asked for.
            assertEquals(ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 40, 20).withWindow(4),
                    run.cluster().clients().get(run.client()).policy());
            assertEquals(16L, value(metrics(run), Metric.CLIENT_COMPLETED));
        }
        assertThrows(IllegalArgumentException.class, () -> PipelineScenario.run(4, 2, RaftScenario.LATENCY,
                RaftScenario.CONFIG, NetworkConditions.FIXED));
        assertEquals(4, PipelineScenario.window("4"));
        for (String bad : List.of("0", "-1", "four", "")) {
            assertThrows(IllegalArgumentException.class, () -> PipelineScenario.window(bad));
        }
        assertEquals(16, PipelineScenario.writes().size());
        assertEquals("x=16", PipelineScenario.writes().getLast());
    }

    private void renderingRepeatsAndSummarizes() {
        var first = PipelineScenario.render(4, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(first, PipelineScenario.render(4, RaftScenario.CONFIG, NetworkConditions.FIXED));
        assertEquals("# pipeline client=n6 window=4 finish=72 completed=16/16 duplicates=0 reordered=0 x@n1=16"
                + " session-size=4 leaders=term1:n1 converged=yes invariants=ok", first.getLast());
        // At seed 1, n4 leads: n1 refuses the first window (4 ticks more), and x is reported at the leader.
        assertEquals("# pipeline client=n6 window=4 finish=76 completed=16/16 duplicates=0 reordered=0 x@n4=16"
                + " session-size=4 leaders=term1:n4 converged=yes invariants=ok",
                PipelineScenario.render(4, RaftScenario.CONFIG, new NetworkConditions(1, 0, 0)).getLast());
        // With loss a write may never complete by the end, and then there is no finish tick.
        RaftCluster lossy = PipelineScenario.run(1, RaftScenario.CONFIG, new NetworkConditions(3, 0, 600)).cluster();
        var metrics = RunMetrics.of(new ScenarioRun(lossy, 0));
        assertTrue(value(metrics, Metric.CLIENT_COMPLETED) < 16);
        assertTrue(metrics.get(Metric.CLIENT_FINISH).isEmpty());
        assertEquals("none", PipelineScenario.text(metrics, Metric.CLIENT_FINISH));
    }

    private void withoutJitterAFifoRunIsThePlainRunNamingPredecessors() {
        // ADR-0028: without jitter every write reaches the leader in the order it was sent, so nothing is held. The
        // FIFO run is the plain one, but for its writes' after= fields, its name, and its summary's two fields.
        var plain = PipelineScenario.render(4, RaftScenario.CONFIG, NetworkConditions.FIXED);
        var fifo = PipelineScenario.render(4, true, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(plain.size(), fifo.size());
        assertEquals(plain.getFirst().replace("scenario=raft-pipeline-4 ", "scenario=raft-pipeline-4-fifo "),
                fifo.getFirst());
        assertTrue(fifo.getFirst().contains("scenario=raft-pipeline-4-fifo "));
        assertEquals("# pipeline client=n6 window=4 fifo=on finish=72 completed=16/16 duplicates=0 reordered=0 held=0"
                + " x@n1=16 session-size=4 leaders=term1:n1 converged=yes invariants=ok", fifo.getLast());
        long named = 0;
        for (int i = 1; i < plain.size() - 1; i++) {
            named += fifo.get(i).contains(", after=") ? 1 : 0;
            assertEquals(plain.get(i), fifo.get(i).replaceAll(", after=[0-9]+", ""));
        }
        assertTrue(named > 0);
        assertEquals(List.of(), fifo.stream().filter(line -> line.contains("RequestHeld")).toList());
        // The configuration's suffixes follow the name.
        assertTrue(PipelineScenario.render(2, true, RaftScenario.CONFIG.withPreVote(true), NetworkConditions.FIXED)
                .getFirst().contains("scenario=raft-pipeline-2-fifo-prevote "));
    }

    private void withJitterFifoOrderHoldsWhereThePlainRunReorders() {
        // Seed 1 at jitter 2, the smallest development seed where the plain run reorders with one leader (n4): the
        // FIFO run holds some copies back and executes every write in order, so x ends at 16.
        var conditions = new NetworkConditions(1, 2, 0);
        String plain = PipelineScenario.render(4, RaftScenario.CONFIG, conditions).getLast();
        String fifo = PipelineScenario.render(4, true, RaftScenario.CONFIG, conditions).getLast();
        assertTrue(plain.contains(" reordered=1 "));
        assertTrue(plain.contains(" leaders=term1:n4 "));
        assertTrue(fifo.contains(" window=4 fifo=on "));
        assertTrue(fifo.contains(" reordered=0 held="));
        assertTrue(held(fifo) > 0);
        assertTrue(fifo.contains(" x@n4=16 "));
        assertTrue(fifo.endsWith(" invariants=ok"));
        assertEquals(held(fifo), PipelineScenario.held(run(4, true, conditions).cluster()));
        // The summary's count is the metric's (ADR-0028).
        assertEquals(held(fifo), value(metrics(run(4, true, conditions)), Metric.HELD_WRITES));
    }

    private void aFifoWindowOfOneIsThePlainWindowOfOne() {
        // With one write at a time the previous write has always succeeded: nothing is named or held, and the runs are
        // the same, event for event and in every metric, also under jitter and loss.
        for (NetworkConditions base : List.of(new NetworkConditions(0, 0, 0), new NetworkConditions(0, 2, 0),
                new NetworkConditions(0, 2, 50))) {
            for (long seed = 1; seed <= 10; seed++) {
                var conditions = new NetworkConditions(seed, base.maxJitterTicks(), base.lossPerMille());
                var plain = run(1, false, conditions);
                var fifo = run(1, true, conditions);
                var fifoLines = lines(fifo);
                assertEquals(lines(plain), fifoLines);
                assertEquals(List.of(), fifoLines.stream().filter(line -> line.contains("after=")).toList());
                assertEquals(0L, PipelineScenario.held(fifo.cluster()));
                var plainMetrics = metrics(plain);
                var fifoMetrics = metrics(fifo);
                for (Metric metric : Metric.values()) {
                    assertEquals(plainMetrics.get(metric), fifoMetrics.get(metric));
                }
            }
        }
        String summary = PipelineScenario.render(1, true, RaftScenario.CONFIG, NetworkConditions.FIXED).getLast();
        assertTrue(summary.startsWith("# pipeline client=n6 window=1 fifo=on "));
        assertTrue(summary.contains(" reordered=0 held=0 "));
    }

    private void fifoWindowsNeverReorderUnderJitterAndLoss() {
        // Development seeds 1-10 at jitter 2 with 100 per thousand lost: lost writes hold their successors until
        // they are retried, and nothing executes out of order. The monitor checks each run, its FIFO rule included.
        for (int window : List.of(2, 4, 8)) {
            for (long seed = 1; seed <= 10; seed++) {
                var metrics = metrics(run(window, true, new NetworkConditions(seed, 2, 100)));
                assertEquals(0L, value(metrics, Metric.REORDERED_WRITES));
                assertEquals(0L, value(metrics, Metric.VIOLATIONS));
                assertEquals(0L, value(metrics, Metric.CLIENT_DUPLICATES));
            }
        }
    }
}
