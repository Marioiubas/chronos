package chronos.app;

import chronos.app.HandoverScenario.Variant;
import chronos.consensus.AutoTransferRejected;
import chronos.consensus.ClientReply;
import chronos.consensus.RaftConfig;
import chronos.consensus.RaftState;
import chronos.consensus.Transfers;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.experiment.TimeMetric;
import chronos.experiment.Timeline;
import chronos.network.Message;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The handover demo (ADR-0019): a leader going down for maintenance, with or without a transfer. */
public final class HandoverScenarioTest {
    private static final List<RaftConfig> ALL = List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true),
            RaftScenario.CONFIG.withCheckQuorum(true), RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true));
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);

    public static List<TestCase> cases() {
        var suite = new HandoverScenarioTest();
        return List.of(
                new TestCase("HandoverScenarioTest.aTransferHandsOverWithinOneVoteRound", suite::aTransferHandsOverWithinOneVoteRound),
                new TestCase("HandoverScenarioTest.aCrashWaitsForAnElectionTimeout", suite::aCrashWaitsForAnElectionTimeout),
                new TestCase("HandoverScenarioTest.aLostTargetAbortsAfterTheMinimumTimeout", suite::aLostTargetAbortsAfterTheMinimumTimeout),
                new TestCase("HandoverScenarioTest.everyVariantOverSeedsAndConfigurations", suite::everyVariantOverSeedsAndConfigurations),
                new TestCase("HandoverScenarioTest.runsOnOtherClusterSizesAndTimings", suite::runsOnOtherClusterSizesAndTimings),
                new TestCase("HandoverScenarioTest.renderingRepeatsAndSummarizes", suite::renderingRepeatsAndSummarizes),
                new TestCase("HandoverScenarioTest.transferMetricsOfTheHandCheckedRuns", suite::transferMetricsOfTheHandCheckedRuns),
                new TestCase("HandoverScenarioTest.anAutomaticTransferTakesTheNamedTargetWhenAllAreEqual", suite::anAutomaticTransferTakesTheNamedTargetWhenAllAreEqual),
                new TestCase("HandoverScenarioTest.aServerDownForTwoTimeoutsIsNotChosen", suite::aServerDownForTwoTimeoutsIsNotChosen),
                new TestCase("HandoverScenarioTest.aRefusedAutomaticTransferEndsTheWait", suite::aRefusedAutomaticTransferEndsTheWait)
        );
    }

    private static long unavailable(HandoverScenario.Run run) {
        var network = run.cluster().network();
        return Timeline.of(network.trace(), run.cluster().members(), network.now().ticks(),
                run.cluster().config().electionTimeoutMin())
                .metric(TimeMetric.UNAVAILABLE_TICKS).orElseThrow();
    }

    private static List<Transfers.Outcome> transfers(HandoverScenario.Run run) {
        return Transfers.of(run.cluster().network().trace());
    }

    /** Ticks at which {@code from} sent a message whose text starts with {@code kind}. */
    private static List<Long> sent(HandoverScenario.Run run, NodeId from, String kind) {
        return run.cluster().network().trace().stream()
                .filter(event -> event instanceof TraceEvent.Sent(_, Message message) && message.source().equals(from)
                        && message.body().toString().startsWith(kind + "["))
                .map(event -> event.time().ticks()).toList();
    }

    private void aTransferHandsOverWithinOneVoteRound() {
        var run = HandoverScenario.run(Variant.TRANSFER, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(N1, run.leader());
        assertEquals(N2, run.target());
        assertEquals(new NodeId(6), run.client());
        assertEquals(0L, run.delay());
        // n2 was caught up, so TimeoutNow left at t=120; n2 stood at t=122, n1 stepped down at t=124
        // and was crashed at t=125; n2 led at t=126. Only n2's vote round was without an available leader.
        assertEquals(List.of(new Transfers.Outcome(new SimTime(120), N1, new chronos.consensus.TransferStarted(1, N2),
                Transfers.Result.COMPLETED, new SimTime(126))), transfers(run));
        assertEquals(new SimTime(125), run.crashAt());
        assertEquals(4L, unavailable(run));
        assertEquals(20L, HandoverScenario.completed(run.cluster()));
        assertTrue(run.cluster().converged());
        assertEquals(List.of(), run.cluster().violations());
        // The write sent at t=120 was refused with the target as hint.
        assertTrue(run.cluster().network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Sent(
                SimTime time, Message message) && time.ticks() == 122 && message.source().equals(N1)
                && message.body() instanceof ClientReply(long sequence, boolean applied, NodeId hint, _, _) && !applied && N2.equals(hint)));
        // With PreVote the target still stands at once with a real vote request, and never pre-votes.
        var preVote = HandoverScenario.run(Variant.TRANSFER, RaftScenario.CONFIG.withPreVote(true), NetworkConditions.FIXED);
        assertEquals(Transfers.Result.COMPLETED, transfers(preVote).getFirst().result());
        assertEquals(List.of(122L), sent(preVote, N2, "RequestVote").stream().distinct().toList());
        assertEquals(List.of(), sent(preVote, N2, "PreVote"));
    }

    private void aCrashWaitsForAnElectionTimeout() {
        var run = HandoverScenario.run(Variant.CRASH, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(new SimTime(120), run.crashAt());
        assertEquals(List.of(), transfers(run));
        assertEquals(21L, unavailable(run));
        assertTrue(run.cluster().converged());
        assertEquals(List.of(), run.cluster().violations());
    }

    private void aLostTargetAbortsAfterTheMinimumTimeout() {
        var run = HandoverScenario.run(Variant.LOST_TARGET, RaftScenario.CONFIG, NetworkConditions.FIXED);
        // TimeoutNow went out at once, to a node that was already down; n1 aborted 20 ticks later.
        assertEquals(List.of(120L), sent(run, N1, "TimeoutNow"));
        assertEquals(Transfers.Result.ABORTED, transfers(run).getFirst().result());
        assertEquals(new SimTime(140), transfers(run).getFirst().endedAt());
        assertEquals(new SimTime(141), run.crashAt());
        // n1 kept leading term 1 throughout (no state change until its crash), refusing the writer with the lost target as hint.
        assertFalse(run.cluster().network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Observed(
                SimTime time, NodeId node, RaftState _) && node.equals(N1) && time.ticks() > 120 && time.ticks() < 141));
        assertTrue(run.cluster().network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Sent(
                SimTime time, Message message) && time.ticks() > 120 && time.ticks() < 140 && message.source().equals(N1)
                && message.body() instanceof ClientReply(long sequence, boolean applied, NodeId hint, _, _) && !applied && N2.equals(hint)));
        // With two servers down the three left must all agree: n4 and n5 split term 2, and n3 led term 3 at t=207.
        assertEquals(66L, unavailable(run));
        assertEquals("term1:n1,term3:n3", RaftReport.leaders(run.cluster()));
        assertEquals(20L, HandoverScenario.completed(run.cluster()));
        assertTrue(run.cluster().converged());
        assertEquals(List.of(), run.cluster().violations());
    }

    private void everyVariantOverSeedsAndConfigurations() {
        for (RaftConfig config : ALL) {
            for (long seed = 1; seed <= 8; seed++) {
                var conditions = new NetworkConditions(seed, 1, 0);
                var transfer = HandoverScenario.run(Variant.TRANSFER, config, conditions);
                var crash = HandoverScenario.run(Variant.CRASH, config, conditions);
                var lost = HandoverScenario.run(Variant.LOST_TARGET, config, conditions);
                for (var run : List.of(transfer, crash, lost)) {
                    assertEquals(List.of(), run.cluster().violations());
                    assertEquals(20L, HandoverScenario.completed(run.cluster()));
                }
                assertEquals(Transfers.Result.COMPLETED, transfers(transfer).getFirst().result());
                assertEquals(Transfers.Result.ABORTED, transfers(lost).getFirst().result());
                // The abort timer bounds the wait: the crash comes one tick after the minimum timeout.
                assertEquals(lost.delay() + HandoverScenario.MAINTENANCE_AT.ticks() + config.electionTimeoutMin() + 1,
                        lost.crashAt().ticks());
            }
        }
        // With loss the transfer can abort too, and the monitors still pass.
        for (long seed = 1; seed <= 8; seed++) {
            var lossy = HandoverScenario.run(Variant.TRANSFER, RaftScenario.CONFIG, new NetworkConditions(seed, 1, 200));
            assertEquals(List.of(), lossy.cluster().violations());
            assertEquals(1, transfers(lossy).size());
        }
    }

    private void runsOnOtherClusterSizesAndTimings() {
        assertEquals(HandoverScenario.run(Variant.TRANSFER, RaftScenario.CONFIG, NetworkConditions.FIXED).cluster().network()
                .trace(), HandoverScenario.run(Variant.TRANSFER, RaftScenario.NODES, RaftScenario.LATENCY, RaftScenario.CONFIG,
                NetworkConditions.FIXED).cluster().network().trace());
        for (int nodes : List.of(3, 7)) {
            var run = HandoverScenario.run(Variant.TRANSFER, nodes, RaftScenario.LATENCY, RaftScenario.CONFIG,
                    new NetworkConditions(1, 0, 0));
            assertEquals(nodes, run.cluster().members().size());
            assertEquals(new NodeId(nodes + 1), run.client());
            assertEquals(Transfers.Result.COMPLETED, transfers(run).getFirst().result());
            assertEquals(List.of(), run.cluster().violations());
        }
        // The target is the server after the leader, wrapping around: on three servers, n3's is n1.
        var wrapped = HandoverScenario.run(Variant.CRASH, 3, RaftScenario.LATENCY, RaftScenario.CONFIG, new NetworkConditions(4, 0, 0));
        assertEquals(new NodeId(wrapped.leader().number() % 3 + 1), wrapped.target());
        // A late leader moves the maintenance: some lossy runs had no leader at t=120.
        int late = 0;
        for (long seed = 1; seed <= 30; seed++) {
            var lossy = HandoverScenario.run(Variant.TRANSFER, RaftScenario.CONFIG, new NetworkConditions(seed, 0, 300));
            assertEquals(new SimTime(HandoverScenario.MAINTENANCE_AT.ticks() + lossy.delay()),
                    transfers(lossy).getFirst().startedAt());
            if (lossy.delay() > 0) {
                late++;
            }
        }
        assertTrue(late > 0);
        // A long timeout keeps the recovery after the crash: both are counted from the crash.
        var slow = HandoverScenario.run(Variant.LOST_TARGET, 5, 3, new RaftConfig(100, 150, 30), NetworkConditions.FIXED);
        assertEquals(Transfers.Result.ABORTED, transfers(slow).getFirst().result());
        assertEquals(slow.crashAt().ticks() + HandoverScenario.RUN_AFTER, slow.cluster().network().now().ticks());
        assertEquals(List.of(), slow.cluster().violations());
        // A lost target needs five servers, so that three are left; the others need three.
        assertEquals(List.of(3, 3, 5, 3, 5, 5), java.util.Arrays.stream(Variant.values()).map(Variant::minimumNodes).toList());
        assertThrows(IllegalArgumentException.class, () -> HandoverScenario.run(Variant.TRANSFER, 2, 2, RaftScenario.CONFIG,
                NetworkConditions.FIXED));
        try {
            HandoverScenario.run(Variant.LOST_TARGET, 4, 2, RaftScenario.CONFIG, NetworkConditions.FIXED);
            throw new AssertionError("Expected a rejected size");
        } catch (IllegalArgumentException rejected) {
            assertEquals("raft-handover-lost-target needs at least 5 nodes, not 4", rejected.getMessage());
        }
        for (Variant variant : Variant.values()) {
            assertEquals(variant, Variant.parse(variant.label()));
        }
        assertEquals("lost-target", Variant.LOST_TARGET.label());
        assertThrows(IllegalArgumentException.class, () -> Variant.parse("LOST_TARGET"));
    }

    /** The trace without its input events: two runs that differ only in what they were asked compare equal. */
    private static List<TraceEvent> withoutInputs(HandoverScenario.Run run) {
        return run.cluster().network().trace().stream().filter(event -> !(event instanceof TraceEvent.Input)).toList();
    }

    private void anAutomaticTransferTakesTheNamedTargetWhenAllAreEqual() {
        // ADR-0033: at seed 0, as in the transfer variant, every follower holds the whole log at t=120 and was heard
        // from at t=119; the tie goes to the first after n1, n2, the server the transfer variant names.
        var auto = HandoverScenario.run(Variant.AUTO, RaftScenario.CONFIG, NetworkConditions.FIXED);
        var named = HandoverScenario.run(Variant.TRANSFER, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(List.of(new Transfers.Outcome(new SimTime(120), N1, new chronos.consensus.TransferStarted(1, N2),
                Transfers.Result.COMPLETED, new SimTime(126))), transfers(auto));
        assertEquals(withoutInputs(named), withoutInputs(auto));
        assertEquals(named.events(), auto.events());
        // Without jitter or loss the same holds on every seed and configuration: the leader of the maintenance
        // chooses the server after it, wrapping around, also when that is not n2.
        int otherLeaders = 0;
        for (RaftConfig config : ALL) {
            for (long seed = 1; seed <= 12; seed++) {
                var conditions = new NetworkConditions(seed, 0, 0);
                var chosen = HandoverScenario.run(Variant.AUTO, config, conditions);
                var asked = HandoverScenario.run(Variant.TRANSFER, config, conditions);
                assertEquals(asked.target(), transfers(chosen).getFirst().transfer().target());
                assertEquals(withoutInputs(asked), withoutInputs(chosen));
                assertEquals(List.of(), chosen.cluster().violations());
                if (!chosen.leader().equals(N1) && !chosen.leader().equals(new NodeId(5))) {
                    otherLeaders++;
                }
            }
        }
        assertTrue(otherLeaders > 0);
    }

    private void aServerDownForTwoTimeoutsIsNotChosen() {
        // ADR-0033: n2, the server after n1, crashes at t=120; at t=160 n1 last heard from it at t=119 and it holds
        // less than the others. Named, the transfer goes to it and aborts at t=180; n1 is crashed at t=181 and the
        // three servers left elect n3. Chosen, it goes to n3, the next after n1, which leads at t=166.
        var named = HandoverScenario.run(Variant.DOWN_TARGET, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(List.of(new Transfers.Outcome(new SimTime(160), N1, new chronos.consensus.TransferStarted(1, N2),
                Transfers.Result.ABORTED, new SimTime(180))), transfers(named));
        assertEquals(new SimTime(181), named.crashAt());
        var chosen = HandoverScenario.run(Variant.DOWN_AUTO, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(List.of(new Transfers.Outcome(new SimTime(160), N1, new chronos.consensus.TransferStarted(1, new NodeId(3)),
                Transfers.Result.COMPLETED, new SimTime(166))), transfers(chosen));
        assertEquals(new SimTime(160), chosen.askedAt());
        assertEquals(new SimTime(165), chosen.crashAt());
        assertEquals(4L, unavailable(chosen));
        assertEquals(24L, unavailable(named));
        // With jitter, in every configuration: the named transfer aborts, the chosen one completes, never to the
        // server that is down, and costs fewer unavailable ticks.
        for (RaftConfig config : ALL) {
            for (long seed = 1; seed <= 8; seed++) {
                var conditions = new NetworkConditions(seed, 1, 0);
                var target = HandoverScenario.run(Variant.DOWN_TARGET, config, conditions);
                var auto = HandoverScenario.run(Variant.DOWN_AUTO, config, conditions);
                assertEquals(Transfers.Result.ABORTED, transfers(target).getFirst().result());
                assertEquals(Transfers.Result.COMPLETED, transfers(auto).getFirst().result());
                assertFalse(transfers(auto).getFirst().transfer().target().equals(auto.target()));
                assertTrue(unavailable(auto) < unavailable(target));
                for (var run : List.of(target, auto)) {
                    assertEquals(List.of(), run.cluster().violations());
                    assertEquals(20L, HandoverScenario.completed(run.cluster()));
                }
            }
        }
        // The leader asked is the leader of the asking tick, not necessarily L. At seed 38 with jitter 1 and 100 per
        // mille, n5 leads at t=120 and n1, the server after it, goes down; n4 leads term 2 from t=159 and is asked at
        // t=160. It has heard from nobody yet, so it chooses by position alone (ADR-0033's first-round-trip limit):
        // n5, the first after it, which leads term 3 at t=174.
        var lossy = HandoverScenario.run(Variant.DOWN_AUTO, RaftScenario.CONFIG, new NetworkConditions(38, 1, 100));
        assertEquals(N1, lossy.target());
        assertEquals(new NodeId(4), lossy.leader());
        assertEquals(new SimTime(160), lossy.askedAt());
        assertEquals(List.of(new Transfers.Outcome(new SimTime(160), new NodeId(4),
                new chronos.consensus.TransferStarted(2, new NodeId(5)), Transfers.Result.COMPLETED, new SimTime(174))),
                transfers(lossy));
        assertEquals(List.of(), lossy.cluster().violations());
        // The two timeouts count from M, the first tick at or after t=120 with a leader. At seed 17 with jitter 1 and 200
        // per mille nobody leads from t=120 until n4 at t=159; n5, the server after it, goes down then, and n4 is asked
        // at t=199, not at t=160, and chooses n2.
        var late = HandoverScenario.run(Variant.DOWN_AUTO, RaftScenario.CONFIG, new NetworkConditions(17, 1, 200));
        assertEquals(39L, late.delay());
        assertEquals(new NodeId(5), late.target());
        assertEquals(new SimTime(199), late.askedAt());
        assertEquals(new NodeId(2), transfers(late).getFirst().transfer().target());
        assertEquals(List.of(), late.cluster().violations());
    }

    private void renderingRepeatsAndSummarizes() {
        var lines = HandoverScenario.render(Variant.TRANSFER, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(lines, HandoverScenario.render(Variant.TRANSFER, RaftScenario.CONFIG, NetworkConditions.FIXED));
        assertEquals("# handover variant=transfer maintenance=n1@120 crash=n1@125 transfers=n1->n2@120:completed@126"
                + " unavailable=4 writes=20/20 leaders=term1:n1,term2:n2 converged=yes invariants=ok", lines.getLast());
        assertTrue(lines.getFirst().contains("raft-handover-transfer"));
        assertEquals("# handover variant=crash maintenance=n1@120 crash=n1@120 transfers=none unavailable=21 writes=20/20"
                + " leaders=term1:n1,term2:n2 converged=yes invariants=ok",
                HandoverScenario.render(Variant.CRASH, RaftScenario.CONFIG, NetworkConditions.FIXED).getLast());
        assertEquals("# handover variant=down-auto down=n2@120 maintenance=n1@160 crash=n1@165 transfers=n1->n3@160:completed@166"
                + " unavailable=4 writes=20/20 leaders=term1:n1,term2:n3 converged=yes invariants=ok",
                HandoverScenario.render(Variant.DOWN_AUTO, RaftScenario.CONFIG, NetworkConditions.FIXED).getLast());
    }

    private void transferMetricsOfTheHandCheckedRuns() {
        var expected = java.util.Map.of(
                Variant.TRANSFER, List.of(1L, 1L, 0L, 6L),
                Variant.CRASH, List.of(0L, 0L, 0L, 0L),
                Variant.LOST_TARGET, List.of(1L, 0L, 1L, 0L),
                Variant.AUTO, List.of(1L, 1L, 0L, 6L),
                Variant.DOWN_TARGET, List.of(1L, 0L, 1L, 0L),
                Variant.DOWN_AUTO, List.of(1L, 1L, 0L, 6L));
        for (Variant variant : Variant.values()) {
            var run = HandoverScenario.run(variant, RaftScenario.CONFIG, NetworkConditions.FIXED);
            var metrics = RunMetrics.of(new ScenarioRun(run.cluster(), run.events()));
            assertEquals(expected.get(variant), List.of(Metric.TRANSFERS, Metric.TRANSFERS_COMPLETED, Metric.TRANSFERS_ABORTED,
                    Metric.TRANSFER_TICKS).stream().map(metric -> metrics.get(metric).orElseThrow()).toList());
        }
        // Seed 116 at 100 per mille (EXP-0023): n2 stood at t=124 but lost votes, n1 stepped down, and n3 led
        // term 3 first at t=156. Failed, so neither completed nor aborted.
        var failed = HandoverScenario.run(Variant.TRANSFER, RaftScenario.CONFIG, new NetworkConditions(116, 1, 100));
        assertEquals(Transfers.Result.FAILED, transfers(failed).getFirst().result());
        assertEquals(new SimTime(156), transfers(failed).getFirst().endedAt());
        var metrics = RunMetrics.of(new ScenarioRun(failed.cluster(), failed.events()));
        assertEquals(List.of(1L, 0L, 0L, 0L), List.of(Metric.TRANSFERS, Metric.TRANSFERS_COMPLETED, Metric.TRANSFERS_ABORTED,
                Metric.TRANSFER_TICKS).stream().map(metric -> metrics.get(metric).orElseThrow()).toList());
    }

    private void aRefusedAutomaticTransferEndsTheWait() {
        // ADR-0033: a refused request starts no transfer, so there is no abort to wait for. With PreVote, seed 76, jitter 1
        // and 400 per mille, n4 leads term 2 from t=84 and last heard its followers at t=93 to t=98; asked at t=120 it
        // has no member to choose. It is crashed one tick later, as the crash variant would crash it, instead of being
        // waited for as long as it leads.
        var refused = HandoverScenario.run(Variant.AUTO, RaftScenario.CONFIG.withPreVote(true), new NetworkConditions(76, 1, 400));
        assertEquals(new NodeId(4), refused.leader());
        assertEquals(new SimTime(120), refused.askedAt());
        assertEquals(new SimTime(121), refused.crashAt());
        assertTrue(refused.cluster().network().trace().contains(new TraceEvent.Observed(new SimTime(120), new NodeId(4),
                new AutoTransferRejected(AutoTransferRejected.Reason.NO_TARGET))));
        assertEquals(List.of(), transfers(refused));
        assertEquals(List.of(), refused.cluster().violations());
    }
}
