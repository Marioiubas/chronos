package chronos.experiment;

import chronos.experiment.ExperimentPlan.RunSpec;
import chronos.experiment.ExperimentPlan.Variation;
import java.util.List;
import java.util.Optional;
import java.util.OptionalInt;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

public final class ExperimentPlanTest {
    private static final String TEXT = """
            # chronos-experiment/1 name=majority-partition
            scenario partition-minority-leader
            scenario partition-majority-leader
            seeds 1-3,7,9-10
            conditions jitter=0 loss=0
            conditions jitter=2 loss=50
            chart accepted_not_applied
            chart final_term
            """;

    public static List<TestCase> cases() {
        var suite = new ExperimentPlanTest();
        return List.of(
                new TestCase("ExperimentPlanTest.parsesAndFormatsExactly", suite::parsesAndFormatsExactly),
                new TestCase("ExperimentPlanTest.runsGoScenarioThenConditionsThenSeed", suite::runsGoScenarioThenConditionsThenSeed),
                new TestCase("ExperimentPlanTest.rejectsMalformedPlansWithLineNumbers", suite::rejectsMalformedPlansWithLineNumbers),
                new TestCase("ExperimentPlanTest.rejectsInconsistentPlans", suite::rejectsInconsistentPlans),
                new TestCase("ExperimentPlanTest.clusterLinesParseFormatAndOrderRuns", suite::clusterLinesParseFormatAndOrderRuns),
                new TestCase("ExperimentPlanTest.clusterLatenciesAreAllOrNone", suite::clusterLatenciesAreAllOrNone),
                new TestCase("ExperimentPlanTest.clusterSnapshotThresholdsAreAllOrNoneAndMetricsSnapshotsIsAGroup",
                        suite::clusterSnapshotThresholdsAreAllOrNoneAndMetricsSnapshotsIsAGroup),
                new TestCase("ExperimentPlanTest.metricsClientsLineIsOptionalAndGuardsClientCharts", suite::metricsClientsLineIsOptionalAndGuardsClientCharts),
                new TestCase("ExperimentPlanTest.conditionsMayNameADriftAllOrNone", suite::conditionsMayNameADriftAllOrNone),
                new TestCase("ExperimentPlanTest.clusterBoundsOnOpenSessionsAreAllOrNone", suite::clusterBoundsOnOpenSessionsAreAllOrNone)
        );
    }

    private void parsesAndFormatsExactly() {
        var plan = ExperimentPlan.parse(TEXT);
        assertEquals("majority-partition", plan.name());
        assertEquals(List.of("partition-minority-leader", "partition-majority-leader"), plan.scenarios());
        assertEquals(List.of(1L, 2L, 3L, 7L, 9L, 10L), plan.seeds());
        assertEquals(List.of(new Variation(0, 0), new Variation(2, 50)), plan.variations());
        assertEquals(List.of(Metric.ACCEPTED_NOT_APPLIED, Metric.FINAL_TERM), plan.charts());
        assertEquals(TEXT, plan.format());
        assertEquals(plan, ExperimentPlan.parse(plan.format()));
        // Series lines (ADR-0014) are optional; a plan without them has none, as before.
        assertEquals(List.of(), plan.series());
        String withSeries = TEXT + "series available\nseries applied_spread\n";
        var timed = ExperimentPlan.parse(withSeries);
        assertEquals(List.of(Series.AVAILABLE, Series.APPLIED_SPREAD), timed.series());
        assertEquals(withSeries, timed.format());
        assertEquals(plan.runs(), timed.runs());
        assertEquals(List.of(), new ExperimentPlan("p", List.of("a"), List.of(1L), List.of(new Variation(0, 0)),
                List.of()).series());
        // ADR-0031: series committing parses after confirmed and formats back to the same text.
        String committing = TEXT + "series confirmed\nseries committing\n";
        assertEquals(List.of(Series.CONFIRMED, Series.COMMITTING), ExperimentPlan.parse(committing).series());
        assertEquals(committing, ExperimentPlan.parse(committing).format());
        // Comments and blank lines are ignored; Windows line endings are accepted.
        var commented = ExperimentPlan.parse("\r\n# chronos-experiment/1 name=x\r\n\r\n# note\r\nscenario a\r\nseeds 0\r\nconditions jitter=0 loss=0\r\n");
        assertEquals(List.of(0L), commented.seeds());
        assertEquals(List.of(), commented.charts());
    }

    private void runsGoScenarioThenConditionsThenSeed() {
        var plan = new ExperimentPlan("p", List.of("a", "b"), List.of(1L, 2L),
                List.of(new Variation(0, 0), new Variation(3, 100)), List.of());
        var runs = plan.runs();
        assertEquals(8, runs.size());
        assertEquals(new RunSpec("a", Optional.empty(), 1, new Variation(0, 0)), runs.get(0));
        assertEquals(new RunSpec("a", Optional.empty(), 2, new Variation(0, 0)), runs.get(1));
        assertEquals(new RunSpec("a", Optional.empty(), 1, new Variation(3, 100)), runs.get(2));
        assertEquals(new RunSpec("b", Optional.empty(), 2, new Variation(3, 100)), runs.get(7));
        assertEquals(new chronos.network.NetworkConditions(2, 3, 100), runs.get(7).conditions());
    }

    private void rejectsMalformedPlansWithLineNumbers() {
        assertRejected("Missing the chronos-experiment/1 header", "");
        assertRejected("Line 1: Expected the header", "# chronos-experiment/2 name=x\nseeds 1");
        assertRejected("Line 1: Expected the header", "# chronos-experiment/1 name=x y\nseeds 1");
        assertRejected("Missing the seeds line", "# chronos-experiment/1 name=x\nscenario a");
        assertRejected("Line 2: Unknown directive scenarios", "# chronos-experiment/1 name=x\nscenarios a");
        assertRejected("Line 2: Expected scenario NAME", "# chronos-experiment/1 name=x\nscenario a b");
        assertRejected("Line 2: Expected scenario NAME", "# chronos-experiment/1 name=x\nscenario");
        assertRejected("Line 3: Only one seeds line", "# chronos-experiment/1 name=x\nseeds 1\nseeds 2");
        assertRejected("Line 2: Seeds must be ascending", "# chronos-experiment/1 name=x\nseeds 3,1");
        assertRejected("Line 2: Seeds must be ascending", "# chronos-experiment/1 name=x\nseeds 1-3,3");
        assertRejected("Line 2: A seed range must not run backwards", "# chronos-experiment/1 name=x\nseeds 5-2");
        assertRejected("Line 2: Expected seeds like", "# chronos-experiment/1 name=x\nseeds 1,,2");
        assertRejected("Line 2: Expected seeds like", "# chronos-experiment/1 name=x\nseeds 1-2-3");
        assertRejected("Line 2: At most 10000 seeds", "# chronos-experiment/1 name=x\nseeds 0-10000");
        assertRejected("Line 2: Expected conditions jitter=TICKS loss=PER_MILLE",
                "# chronos-experiment/1 name=x\nconditions loss=0 jitter=0");
        // A misspelled key is rejected, not read as loss: "lost=50" has the same length as "loss=".
        assertRejected("Line 2: Expected conditions jitter=TICKS loss=PER_MILLE",
                "# chronos-experiment/1 name=x\nconditions jitter=0 lost=50");
        assertRejected("Line 2: Loss must be within 0..1000", "# chronos-experiment/1 name=x\nconditions jitter=0 loss=1001");
        assertRejected("Line 2: Unknown metric speed", "# chronos-experiment/1 name=x\nchart speed");
        assertRejected("Line 2: Unknown series speed", "# chronos-experiment/1 name=x\nseries speed");
        assertRejected("Line 2: Expected series NAME", "# chronos-experiment/1 name=x\nseries");
        assertRejected("Line 2: Expected cluster nodes=N timeout=MIN-MAX heartbeat=TICKS",
                "# chronos-experiment/1 name=x\ncluster nodes=5 heartbeat=8 timeout=20-40");
        assertRejected("Line 2: Expected cluster nodes=N timeout=MIN-MAX heartbeat=TICKS",
                "# chronos-experiment/1 name=x\ncluster nodes=5 timeout=20-40");
        assertRejected("Line 2: Expected timeout=MIN-MAX", "# chronos-experiment/1 name=x\ncluster nodes=5 timeout=20 heartbeat=8");
        assertRejected("Line 2: Require 1 <= heartbeatInterval < electionTimeoutMin",
                "# chronos-experiment/1 name=x\ncluster nodes=5 timeout=20-40 heartbeat=20");
        assertRejected("Line 2: A cluster needs at least one node",
                "# chronos-experiment/1 name=x\ncluster nodes=0 timeout=20-40 heartbeat=8");
    }

    private void rejectsInconsistentPlans() {
        String base = "# chronos-experiment/1 name=x\nseeds 1\n";
        assertRejected("at least one scenario", base + "conditions jitter=0 loss=0\n");
        assertRejected("at least one conditions", base + "scenario a\n");
        assertRejected("Repeated scenario: a", base + "scenario a\nscenario a\nconditions jitter=0 loss=0\n");
        // The message keeps its pre-ADR-0029 text without a drift, and names a drift when the lines do.
        assertRejected("Repeated conditions: Variation[jitter=0, loss=0]",
                base + "scenario a\nconditions jitter=0 loss=0\nconditions jitter=0 loss=0\n");
        assertRejected("Repeated conditions: Variation[jitter=0, loss=0, drift=47]",
                base + "scenario a\nconditions jitter=0 loss=0 drift=47\nconditions jitter=0 loss=0 drift=47\n");
        assertRejected("Each chart metric may appear once",
                base + "scenario a\nconditions jitter=0 loss=0\nchart events\nchart events\n");
        assertRejected("Each series may appear once",
                base + "scenario a\nconditions jitter=0 loss=0\nseries term\nseries term\n");
        assertRejected("Each cluster may appear once", base + "scenario a\nconditions jitter=0 loss=0\n"
                + "cluster nodes=3 timeout=20-40 heartbeat=8\ncluster nodes=3 timeout=20-40 heartbeat=8\n");
        assertThrows(IllegalArgumentException.class, () -> new ExperimentPlan("Bad Name", List.of("a"), List.of(1L),
                List.of(new Variation(0, 0)), List.of()));
        assertThrows(IllegalArgumentException.class, () -> new ExperimentPlan("p", List.of("a"), List.of(-1L),
                List.of(new Variation(0, 0)), List.of()));
    }

    private void clusterLinesParseFormatAndOrderRuns() {
        // Cluster lines (ADR-0015) are optional and come after the scenarios when formatted.
        assertEquals(List.of(), ExperimentPlan.parse(TEXT).clusters());
        String shaped = "# chronos-experiment/1 name=shaped\nscenario a\nscenario b\ncluster nodes=3 timeout=20-40 heartbeat=8\n"
                + "cluster nodes=7 timeout=30-60 heartbeat=12\nseeds 1-2\nconditions jitter=0 loss=0\nconditions jitter=0 loss=100\n";
        var plan = ExperimentPlan.parse(shaped);
        var three = new ClusterShape(3, 20, 40, 8);
        var seven = new ClusterShape(7, 30, 60, 12);
        assertEquals(List.of(three, seven), plan.clusters());
        assertEquals(shaped, plan.format());
        assertEquals(plan, ExperimentPlan.parse(plan.format()));
        // Any line order is read; the plan is the same.
        assertEquals(plan, ExperimentPlan.parse("# chronos-experiment/1 name=shaped\nseeds 1-2\n"
                + "cluster nodes=3 timeout=20-40 heartbeat=8\nconditions jitter=0 loss=0\nscenario a\n"
                + "conditions jitter=0 loss=100\ncluster nodes=7 timeout=30-60 heartbeat=12\nscenario b\n"));
        // Runs go scenario, then cluster, then conditions, then seed.
        var runs = plan.runs();
        assertEquals(2 * 2 * 2 * 2, runs.size());
        assertEquals(new RunSpec("a", Optional.of(three), 1, new Variation(0, 0)), runs.get(0));
        assertEquals(new RunSpec("a", Optional.of(three), 2, new Variation(0, 0)), runs.get(1));
        assertEquals(new RunSpec("a", Optional.of(three), 1, new Variation(0, 100)), runs.get(2));
        assertEquals(new RunSpec("a", Optional.of(seven), 1, new Variation(0, 0)), runs.get(4));
        assertEquals(new RunSpec("b", Optional.of(three), 1, new Variation(0, 0)), runs.get(8));
        assertEquals(new RunSpec("b", Optional.of(seven), 2, new Variation(0, 100)), runs.get(15));
        assertThrows(NullPointerException.class, () -> new RunSpec("a", null, 1, new Variation(0, 0)));
        // The six-argument constructor means no clusters, as before.
        assertEquals(List.of(), new ExperimentPlan("p", List.of("a"), List.of(1L), List.of(new Variation(0, 0)), List.of(),
                List.of(Series.TERM)).clusters());
    }

    private void clusterLatenciesAreAllOrNone() {
        // ADR-0017: a latency is an optional fourth field, in every cluster line or in none.
        String base = "# chronos-experiment/1 name=x\nscenario a\nseeds 1\nconditions jitter=0 loss=0\n";
        assertEquals(List.of(), ExperimentPlan.parse(base).clusterColumns());
        var plain = ExperimentPlan.parse(base + "cluster nodes=3 timeout=20-40 heartbeat=8\n");
        assertEquals(ClusterShape.COLUMNS, plain.clusterColumns());
        String timed = base + "cluster nodes=3 timeout=20-40 heartbeat=8 latency=2\n"
                + "cluster nodes=3 timeout=20-40 heartbeat=8 latency=4\n";
        var plan = ExperimentPlan.parse(timed);
        assertEquals(List.of(new ClusterShape(3, 20, 40, 8).withLatency(2), new ClusterShape(3, 20, 40, 8).withLatency(4)),
                plan.clusters());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "latency"), plan.clusterColumns());
        assertEquals(plan, ExperimentPlan.parse(plan.format()));
        assertTrue(plan.format().contains("cluster nodes=3 timeout=20-40 heartbeat=8 latency=4\n"));
        assertEquals(2, plan.runs().size());
        assertRejected("Either every cluster line names a latency or none does", base
                + "cluster nodes=3 timeout=20-40 heartbeat=8 latency=2\ncluster nodes=5 timeout=20-40 heartbeat=8\n");
        assertRejected("Either every cluster line names a latency or none does", base
                + "cluster nodes=5 timeout=20-40 heartbeat=8\ncluster nodes=3 timeout=20-40 heartbeat=8 latency=2\n");
        assertRejected("Line 5: A cluster's latency is at least 1 tick",
                base + "cluster nodes=3 timeout=20-40 heartbeat=8 latency=0\n");
        assertRejected("Line 5: Expected cluster nodes=N timeout=MIN-MAX heartbeat=TICKS [latency=TICKS]",
                base + "cluster nodes=3 timeout=20-40 latency=2 heartbeat=8\n");
    }

    private void clusterSnapshotThresholdsAreAllOrNoneAndMetricsSnapshotsIsAGroup() {
        // ADR-0020: a threshold ends a cluster line, in every line or in none, like a latency.
        String base = "# chronos-experiment/1 name=x\nscenario a\nseeds 1\nconditions jitter=0 loss=0\n";
        var plan = ExperimentPlan.parse(base + "cluster nodes=3 timeout=20-40 heartbeat=8 latency=2 snapshot=0\n"
                + "cluster nodes=3 timeout=20-40 heartbeat=8 latency=2 snapshot=8\nmetrics snapshots\nchart max_log\n");
        assertEquals(List.of(new ClusterShape(3, 20, 40, 8).withLatency(2).withSnapshot(0),
                new ClusterShape(3, 20, 40, 8).withLatency(2).withSnapshot(8)), plan.clusters());
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "latency", "snapshot"), plan.clusterColumns());
        assertEquals(java.util.Set.of(Metric.Group.SNAPSHOTS), plan.measured());
        assertEquals(plan, ExperimentPlan.parse(plan.format()));
        assertTrue(plan.format().contains("metrics snapshots\n"));
        assertRejected("Either every cluster line names a snapshot threshold or none does", base
                + "cluster nodes=3 timeout=20-40 heartbeat=8 snapshot=4\ncluster nodes=5 timeout=20-40 heartbeat=8\n");
        // ADR-0023: a session timeout too, after any threshold, and metrics expiry is a group.
        var expiring = ExperimentPlan.parse(base + "cluster nodes=3 timeout=20-40 heartbeat=8 expiry=0\n"
                + "cluster nodes=3 timeout=20-40 heartbeat=8 expiry=60\nmetrics expiry\nchart sessions_live\n");
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "expiry"), expiring.clusterColumns());
        assertEquals(java.util.Set.of(Metric.Group.EXPIRY), expiring.measured());
        assertEquals(expiring, ExperimentPlan.parse(expiring.format()));
        assertRejected("Either every cluster line names a session timeout or none does", base
                + "cluster nodes=3 timeout=20-40 heartbeat=8 expiry=60\ncluster nodes=5 timeout=20-40 heartbeat=8\n");
        assertRejected("Charting sessions_live needs the line metrics expiry", base + "chart sessions_live\n");
        assertRejected("Charting snapshots_sent needs the line metrics snapshots", base + "chart snapshots_sent\n");
    }

    private void clusterBoundsOnOpenSessionsAreAllOrNone() {
        // ADR-0030: a bound on open sessions ends a cluster line, after any timeout, with or without one.
        var bounded = ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 expiry=60 maxsessions=4");
        assertEquals(new ClusterShape(5, 20, 40, 8).withExpiry(60).withMaxSessions(4), bounded);
        assertEquals("nodes=5 timeout=20-40 heartbeat=8 expiry=60 maxsessions=4", bounded.format());
        assertEquals(bounded, ClusterShape.parse(bounded.format()));
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "expiry", "max_sessions"), bounded.columns());
        assertEquals(List.of("5", "20", "40", "8", "60", "4"), bounded.cells());
        assertEquals("n5-t20-40-h8-exp60-max4", bounded.tag());
        var alone = ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 maxsessions=3");
        assertEquals(new ClusterShape(5, 20, 40, 8).withMaxSessions(3), alone);
        assertEquals(java.util.OptionalLong.empty(), alone.expiry());
        assertEquals(new ClusterShape(5, 20, 40, 8).withLatency(2).withSnapshot(4).withExpiry(0).withMaxSessions(2),
                ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 latency=2 snapshot=4 expiry=0 maxsessions=2"));
        assertThrows(IllegalArgumentException.class,
                () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 maxsessions=3 expiry=60"));
        assertEquals("The bound on open sessions is 0 (none) or a number of sessions, not -1",
                assertThrows(IllegalArgumentException.class,
                        () -> ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 maxsessions=-1")).getMessage());
        // A shape's bound replaces a configuration's; without one the configuration keeps its own.
        var config = new chronos.consensus.RaftConfig(10, 20, 4).withMaxSessions(2).withPreVote(true);
        assertEquals(new chronos.consensus.RaftConfig(20, 40, 8, true, false, 0, false, 60, 0, false, 4),
                bounded.applyTo(config));
        assertEquals(2, new ClusterShape(5, 20, 40, 8).applyTo(config).maxSessions());
        assertEquals(0, ClusterShape.parse("nodes=5 timeout=20-40 heartbeat=8 maxsessions=0").applyTo(config).maxSessions());
        // In a plan: every cluster line names a bound or none does, and metrics retention is a group.
        String base = "# chronos-experiment/1 name=x\nscenario a\nseeds 1\nconditions jitter=0 loss=0\n";
        var plan = ExperimentPlan.parse(base + "cluster nodes=5 timeout=20-40 heartbeat=8 expiry=0 maxsessions=0\n"
                + "cluster nodes=5 timeout=20-40 heartbeat=8 expiry=0 maxsessions=4\nmetrics retention\nchart sessions_peak\n");
        assertEquals(List.of("nodes", "timeout_min", "timeout_max", "heartbeat", "expiry", "max_sessions"),
                plan.clusterColumns());
        assertEquals(java.util.Set.of(Metric.Group.RETENTION), plan.measured());
        assertEquals(plan, ExperimentPlan.parse(plan.format()));
        assertTrue(plan.format().contains("metrics retention\n"));
        assertRejected("Either every cluster line names a bound on open sessions or none does", base
                + "cluster nodes=5 timeout=20-40 heartbeat=8 maxsessions=4\ncluster nodes=5 timeout=20-40 heartbeat=8\n");
        assertRejected("Charting sessions_peak needs the line metrics retention", base + "chart sessions_peak\n");
    }

    private void metricsClientsLineIsOptionalAndGuardsClientCharts() {
        // ADR-0016: without the line a plan measures no clients, as before.
        assertFalse(ExperimentPlan.parse(TEXT).measures(Metric.Group.CLIENTS));
        assertFalse(new ExperimentPlan("p", List.of("a"), List.of(1L), List.of(new Variation(0, 0)), List.of(), List.of(),
                List.of()).measures(Metric.Group.CLIENTS));
        assertTrue(ExperimentPlan.parse(TEXT).measures(Metric.Group.RUN));
        String measuring = "# chronos-experiment/1 name=m\nscenario client-exactly-once\nseeds 1\nconditions jitter=0 loss=0\n"
                + "chart client_duplicates\nmetrics clients\n";
        var plan = ExperimentPlan.parse(measuring);
        assertTrue(plan.measures(Metric.Group.CLIENTS));
        assertEquals(List.of(Metric.CLIENT_DUPLICATES), plan.charts());
        assertEquals(measuring, plan.format());
        assertEquals(plan, ExperimentPlan.parse(plan.format()));
        String base = "# chronos-experiment/1 name=x\nscenario a\nseeds 1\nconditions jitter=0 loss=0\n";
        assertRejected("Line 5: Expected metrics clients, metrics reads, metrics transfers", base + "metrics servers\n");
        assertRejected("Line 5: Expected metrics clients", base + "metrics\n");
        assertRejected("Line 5: Expected metrics clients", base + "metrics run\n");
        assertRejected("Line 6: Only one metrics clients line", base + "metrics clients\nmetrics clients\n");
        assertRejected("Charting client_requests needs the line metrics clients", base + "chart client_requests\n");
        // Run metrics may be charted either way.
        assertEquals(List.of(Metric.EVENTS), ExperimentPlan.parse(base + "chart events\nmetrics clients\n").charts());
        // ADR-0018: metrics reads is a second, independent line.
        assertFalse(plan.measures(Metric.Group.READS));
        assertFalse(new ExperimentPlan("p", List.of("a"), List.of(1L), List.of(new Variation(0, 0)), List.of(), List.of(),
                List.of(), java.util.Set.of(Metric.Group.CLIENTS)).measures(Metric.Group.READS));
        String reading = "# chronos-experiment/1 name=r\nscenario stale-read-local\nseeds 1\nconditions jitter=0 loss=0\n"
                + "chart stale_reads\nmetrics clients\nmetrics reads\n";
        var reads = ExperimentPlan.parse(reading);
        assertTrue(reads.measures(Metric.Group.READS));
        assertTrue(reads.measures(Metric.Group.CLIENTS));
        assertEquals(reading, reads.format());
        assertEquals(reads, ExperimentPlan.parse(base.replace("scenario a", "scenario stale-read-local").replace("name=x", "name=r")
                + "metrics reads\nchart stale_reads\nmetrics clients\n"));
        assertFalse(ExperimentPlan.parse(base + "metrics reads\n").measures(Metric.Group.CLIENTS));
        assertRejected("Line 6: Only one metrics reads line", base + "metrics reads\nmetrics reads\n");
        assertRejected("Charting read_ticks needs the line metrics reads", base + "chart read_ticks\nmetrics clients\n");
        assertRejected("Line 5: Expected metrics clients, metrics reads, metrics transfers", base + "metrics queries\n");
        // ADR-0019: metrics transfers is a third; the lines print in group order whatever order they came in.
        String transferring = "# chronos-experiment/1 name=t\nscenario handover-transfer\nseeds 1\nconditions jitter=0 loss=0\n"
                + "chart transfer_ticks\nmetrics clients\nmetrics transfers\n";
        var transfers = ExperimentPlan.parse(transferring);
        assertEquals(java.util.Set.of(Metric.Group.CLIENTS, Metric.Group.TRANSFERS), transfers.measured());
        assertEquals(transferring, transfers.format());
        assertEquals(transfers, ExperimentPlan.parse(transferring.replace("metrics clients\nmetrics transfers\n",
                "metrics transfers\nmetrics clients\n")));
        assertRejected("Charting transfers_aborted needs the line metrics transfers", base + "chart transfers_aborted\n");
        assertRejected("Line 6: Only one metrics transfers line", base + "metrics transfers\nmetrics transfers\n");
        // ADR-0027: metrics rounds; probe_rounds is charted only with it.
        String rounding = "# chronos-experiment/1 name=o\nscenario readers-read-index-batchreads\nseeds 1\n"
                + "conditions jitter=0 loss=0\nchart probe_rounds\nmetrics reads\nmetrics rounds\n";
        var rounds = ExperimentPlan.parse(rounding);
        assertEquals(java.util.Set.of(Metric.Group.READS, Metric.Group.ROUNDS), rounds.measured());
        assertEquals(List.of(Metric.PROBE_ROUNDS), rounds.charts());
        assertEquals(rounding, rounds.format());
        assertEquals(rounds, ExperimentPlan.parse(rounding.replace("metrics reads\nmetrics rounds\n",
                "metrics rounds\nmetrics reads\n")));
        assertRejected("Charting probe_rounds needs the line metrics rounds", base + "chart probe_rounds\n");
        assertRejected("Charting probe_rounds needs the line metrics rounds", base + "chart probe_rounds\nmetrics reads\n");
        assertRejected("Line 6: Only one metrics rounds line", base + "metrics rounds\nmetrics rounds\n");
        assertThrows(IllegalArgumentException.class, () -> new ExperimentPlan("p", List.of("a"), List.of(1L),
                List.of(new Variation(0, 0)), List.of(), List.of(), List.of(), java.util.Set.of(Metric.Group.RUN)));
        // The plan is a value: it keeps a copy of the groups it was given, as it does of its lists.
        var groups = java.util.EnumSet.of(Metric.Group.CLIENTS);
        var copied = new ExperimentPlan("p", List.of("a"), List.of(1L), List.of(new Variation(0, 0)), List.of(), List.of(),
                List.of(), groups);
        groups.add(Metric.Group.READS);
        assertFalse(copied.measures(Metric.Group.READS));
        // ADR-0028: metrics fifo measures held_writes, which only such a plan may chart; it prints last.
        String ordering = "# chronos-experiment/1 name=f\nscenario pipeline-4-fifo\nseeds 1\nconditions jitter=2 loss=0\n"
                + "chart held_writes\nmetrics clients\nmetrics fifo\n";
        var fifo = ExperimentPlan.parse(ordering);
        assertEquals(java.util.Set.of(Metric.Group.CLIENTS, Metric.Group.FIFO), fifo.measured());
        assertEquals(List.of(Metric.HELD_WRITES), fifo.charts());
        assertEquals(ordering, fifo.format());
        assertEquals(fifo, ExperimentPlan.parse(ordering.replace("metrics clients\nmetrics fifo\n",
                "metrics fifo\nmetrics clients\n")));
        assertEquals(Metric.Group.FIFO, Metric.HELD_WRITES.group());
        assertEquals("fifo", Metric.Group.FIFO.label());
        assertRejected("Charting held_writes needs the line metrics fifo", base + "chart held_writes\nmetrics clients\n");
        assertRejected("Line 6: Only one metrics fifo line", base + "metrics fifo\nmetrics fifo\n");
    }

    private void conditionsMayNameADriftAllOrNone() {
        // ADR-0029: a drift is an optional third field of a conditions line, in every line or in none.
        String drifted = """
                # chronos-experiment/1 name=d
                scenario raft
                seeds 1-2
                conditions jitter=0 loss=0 drift=47
                conditions jitter=1 loss=50 drift=300
                """;
        var plan = ExperimentPlan.parse(drifted);
        assertEquals(List.of(new Variation(0, 0, OptionalInt.of(47)), new Variation(1, 50, OptionalInt.of(300))),
                plan.variations());
        assertTrue(plan.namesDrift());
        assertEquals(drifted, plan.format());
        assertEquals(plan, ExperimentPlan.parse(plan.format()));
        assertEquals("jitter=1 loss=50 drift=300", plan.variations().getLast().format());
        assertEquals(new chronos.network.NetworkConditions(2, 1, 50, 300), plan.runs().getLast().conditions());
        // A drift of 0 is named, and distinct from a line without one.
        assertEquals(OptionalInt.of(0), ExperimentPlan.parse(drifted.replace("drift=47", "drift=0"))
                .variations().getFirst().drift());
        String base = "# chronos-experiment/1 name=x\nscenario a\nseeds 1\n";
        assertRejected("Either every conditions line names a drift or none does",
                base + "conditions jitter=0 loss=0 drift=300\nconditions jitter=1 loss=0\n");
        assertRejected("Either every conditions line names a drift or none does",
                base + "conditions jitter=0 loss=0\nconditions jitter=1 loss=0 drift=300\n");
        assertRejected("Line 4: Clock drift must be within 0..999 per mille, not 1000",
                base + "conditions jitter=0 loss=0 drift=1000\n");
        assertRejected("Line 4: Expected conditions jitter=TICKS loss=PER_MILLE [drift=PER_MILLE]",
                base + "conditions jitter=0 loss=0 skew=5\n");
        assertRejected("Line 4: Expected conditions jitter=TICKS loss=PER_MILLE [drift=PER_MILLE]",
                base + "conditions jitter=0 loss=0 drift=5 drift=6\n");
        assertThrows(NullPointerException.class, () -> new Variation(0, 0, null));
        // A plan without a drift names none, and formats as before.
        var plain = ExperimentPlan.parse(TEXT);
        assertFalse(plain.namesDrift());
        assertEquals(OptionalInt.empty(), plain.variations().getFirst().drift());
        assertEquals("jitter=2 loss=50", plain.variations().getLast().format());
        assertEquals(TEXT, plain.format());
    }

    private static void assertRejected(String expectedFragment, String text) {
        try {
            ExperimentPlan.parse(text);
        } catch (IllegalArgumentException rejected) {
            if (!rejected.getMessage().contains(expectedFragment)) {
                throw new AssertionError("Expected '" + expectedFragment + "' in: " + rejected.getMessage());
            }
            return;
        }
        throw new AssertionError("Expected rejection containing: " + expectedFragment);
    }
}
