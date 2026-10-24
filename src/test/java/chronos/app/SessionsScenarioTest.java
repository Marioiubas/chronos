package chronos.app;

import chronos.consensus.LogEntry;
import chronos.consensus.RaftConfig;
import chronos.consensus.SessionExpired;
import chronos.consensus.SessionPolicy;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.NetworkConditions;
import chronos.network.Observation;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** v1.12 sessions demo (ADR-0023): registered clients, one cut off for longer than the session timeout. */
public final class SessionsScenarioTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N7 = new NodeId(7);
    private static final SessionPolicy.AfterExpiry STOP = SessionPolicy.AfterExpiry.STOP;
    private static final SessionPolicy.AfterExpiry REREGISTER = SessionPolicy.AfterExpiry.REREGISTER;
    private static final List<RaftConfig> CONFIGS = List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true),
            RaftScenario.CONFIG.withCheckQuorum(true), RaftScenario.CONFIG.withVoteLease(true));

    public static List<TestCase> cases() {
        var suite = new SessionsScenarioTest();
        return List.of(
                new TestCase("SessionsScenarioTest.aTimeoutShorterThanTheSilenceExpiresTheCutOffClient", suite::aTimeoutShorterThanTheSilenceExpiresTheCutOffClient),
                new TestCase("SessionsScenarioTest.withoutATimeoutOrALongerOneTheClientKeepsItsSession", suite::withoutATimeoutOrALongerOneTheClientKeepsItsSession),
                new TestCase("SessionsScenarioTest.faultsAndInputsComeAtFixedTicksInEveryRun", suite::faultsAndInputsComeAtFixedTicksInEveryRun),
                new TestCase("SessionsScenarioTest.runsOnOtherClusterSizes", suite::runsOnOtherClusterSizes),
                new TestCase("SessionsScenarioTest.renderingRepeatsAndSummarizes", suite::renderingRepeatsAndSummarizes),
                new TestCase("SessionsScenarioTest.retriedClientsOpenOneSessionEachAndTheBoundEvictsTheLeastRecent", suite::retriedClientsOpenOneSessionEachAndTheBoundEvictsTheLeastRecent),
                new TestCase("SessionsScenarioTest.retentionMetricsOfTheDemo", suite::retentionMetricsOfTheDemo)
        );
    }

    private static SessionsScenario.Run run(SessionPolicy.AfterExpiry afterExpiry, long expiry, NetworkConditions conditions) {
        return SessionsScenario.run(afterExpiry, RaftScenario.CONFIG.withSessionTimeout(expiry), conditions);
    }

    private static RunMetrics metrics(SessionsScenario.Run run) {
        return RunMetrics.of(new ScenarioRun(run.cluster(), run.events()));
    }

    private static long value(RunMetrics metrics, Metric metric) {
        return metrics.get(metric).orElseThrow();
    }

    /** One node's observations of one kind, as {@code t=T observation}. */
    private static List<String> observed(SessionsScenario.Run run, NodeId node, Class<? extends Observation> kind) {
        var notes = new ArrayList<String>();
        for (TraceEvent event : run.cluster().network().trace()) {
            if (event instanceof TraceEvent.Observed(SimTime time, NodeId at, Observation observation)
                    && at.equals(node) && kind.isInstance(observation)) {
                notes.add("t=" + time.ticks() + " " + observation);
            }
        }
        return notes;
    }

    private void aTimeoutShorterThanTheSilenceExpiresTheCutOffClient() {
        // Without jitter n1 leads. n7 (session 3) is handed y=1 at t=117; its entry (index 28, time 119) runs, and
        // the answer is lost to the cut at t=120. n7 retries every 20 ticks until the heal at t=220. The steady
        // client's keep-alives move the log's time: each visitor expires 60 ticks after its last write, and n7 at
        // index 33, the first entry later than 119 + 60. Its retry after the heal (index 36) is refused as expired.
        for (SessionPolicy.AfterExpiry afterExpiry : List.of(STOP, REREGISTER)) {
            var run = run(afterExpiry, 60, NetworkConditions.FIXED);
            assertEquals(new NodeId(6), run.steady());
            assertEquals(N7, run.cutOff());
            // Only n7 follows the demo's policy: the steady client and the quiet visitors register again.
            var clients = run.cluster().clients();
            assertEquals(new SessionPolicy(SessionsScenario.KEEP_ALIVE, REREGISTER), clients.get(run.steady()).policy().session());
            assertEquals(new SessionPolicy(SessionsScenario.KEEP_ALIVE, afterExpiry), clients.get(N7).policy().session());
            assertEquals(new SessionPolicy(0, REREGISTER), clients.lastEntry().getValue().policy().session());
            assertEquals(List.of("t=134 SessionExpired[index=30, client=n8, session=4]",
                    "t=154 SessionExpired[index=31, client=n9, session=9]",
                    "t=174 SessionExpired[index=32, client=n10, session=16]",
                    "t=194 SessionExpired[index=33, client=n7, session=3]",
                    "t=194 SessionExpired[index=33, client=n11, session=22]"), observed(run, N1, SessionExpired.class));
            var metrics = metrics(run);
            assertEquals(5L, value(metrics, Metric.SESSIONS_EXPIRED));
            assertEquals(1L, value(metrics, Metric.EXPIRED_REPLIES));
            assertEquals(List.of(), run.cluster().violations());
            assertEquals(1, ClientScenario.executions(run.cluster(), "x=5"));
        }
        // Stopping: n7 gives up y=1 at once, and z=1 when handed it; the steady client's session alone stays open.
        var stopped = run(STOP, 60, NetworkConditions.FIXED);
        var stoppedMetrics = metrics(stopped);
        assertEquals(List.of("t=249 SessionLost[session=3]"), observed(stopped, N7, chronos.consensus.SessionLost.class));
        assertEquals(List.of("t=249 CommandAbandoned[command=y=1]", "t=260 CommandAbandoned[command=z=1]"),
                observed(stopped, N7, chronos.consensus.CommandAbandoned.class));
        assertTrue(stopped.cluster().clients().get(N7).stopped());
        assertEquals(6L, value(stoppedMetrics, Metric.REGISTRATIONS));
        assertEquals(1L, value(stoppedMetrics, Metric.SESSIONS_LIVE));
        assertEquals(0L, value(stoppedMetrics, Metric.CLIENT_DUPLICATES));
        assertEquals(1, ClientScenario.executions(stopped.cluster(), "y=1"));
        assertTrue(metrics(stopped).get(Metric.CLIENT_FINISH).isEmpty());
        // Requests, keep-alives aside: the visitors' 12, n7's five x writes, and y=1 eight times (t=117, five retries
        // into the cut, one after the heal to a follower, and its hint to the leader).
        assertEquals(25L, value(stoppedMetrics, Metric.CLIENT_REQUESTS));
        // Registering again: session 38, where y=1 runs a second time (index 39) and z=1 once.
        var again = run(REREGISTER, 60, NetworkConditions.FIXED);
        var againMetrics = metrics(again);
        assertEquals(List.of("t=48 SessionOpened[session=3, attempts=1]", "t=257 SessionOpened[session=38, attempts=1]"),
                observed(again, N7, chronos.consensus.SessionOpened.class));
        assertEquals(38L, again.cluster().clients().get(N7).session());
        assertEquals(7L, value(againMetrics, Metric.REGISTRATIONS));
        assertEquals(2L, value(againMetrics, Metric.SESSIONS_LIVE));
        assertEquals(1L, value(againMetrics, Metric.CLIENT_DUPLICATES));
        assertEquals(2, ClientScenario.executions(again.cluster(), "y=1"));
        assertEquals(1, ClientScenario.executions(again.cluster(), "z=1"));
        // Two more than stopping: y=1 once more in the new session (nine in all), and z=1.
        assertEquals(27L, value(againMetrics, Metric.CLIENT_REQUESTS));
        // Keep-alives and registrations are not client commands: 5 + 1 + 1 of n7's writes and 12 of the visitors'.
        assertEquals(19L, value(againMetrics, Metric.CLIENT_COMMANDS));
        assertEquals(19L, value(againMetrics, Metric.CLIENT_COMPLETED));
        assertEquals(19L, value(againMetrics, Metric.CLIENT_EXECUTED));
    }

    private void withoutATimeoutOrALongerOneTheClientKeepsItsSession() {
        // Without a timeout entries carry no time and every session stays open; with 150, longer than n7's
        // silence, only the visitors expire, and n7's retry after the heal is a duplicate of y=1.
        for (SessionPolicy.AfterExpiry afterExpiry : List.of(STOP, REREGISTER)) {
            var never = run(afterExpiry, 0, NetworkConditions.FIXED);
            var neverMetrics = metrics(never);
            assertEquals(0L, value(neverMetrics, Metric.SESSIONS_EXPIRED));
            assertEquals(6L, value(neverMetrics, Metric.SESSIONS_LIVE));
            assertTrue(never.cluster().node(N1).log().stream().mapToLong(LogEntry::time).allMatch(time -> time == 0));
            var longer = run(afterExpiry, 150, NetworkConditions.FIXED);
            var longerMetrics = metrics(longer);
            assertEquals(4L, value(longerMetrics, Metric.SESSIONS_EXPIRED));
            assertEquals(2L, value(longerMetrics, Metric.SESSIONS_LIVE));
            assertEquals(0L, value(longerMetrics, Metric.EXPIRED_REPLIES));
            for (var run : List.of(never, longer)) {
                // y=1 eight times, the last answered as applied, and z=1 once: 12 + 5 + 8 + 1.
                assertEquals(26L, value(metrics(run), Metric.CLIENT_REQUESTS));
                assertEquals(1, ClientScenario.executions(run.cluster(), "y=1"));
                assertEquals("completed", ClientScenario.outcome(run.cluster(), "z=1"));
                assertEquals(0L, value(metrics(run), Metric.CLIENT_DUPLICATES));
                assertEquals(List.of(), run.cluster().violations());
            }
            assertEquals(List.of(), observed(longer, N7, chronos.consensus.SessionLost.class));
        }
        // The policy only matters after an expiry: without one, both runs are the same run.
        assertEquals(run(STOP, 150, NetworkConditions.FIXED).cluster().network().trace(),
                run(REREGISTER, 150, NetworkConditions.FIXED).cluster().network().trace());
    }

    private void faultsAndInputsComeAtFixedTicksInEveryRun() {
        // Development seeds (ADR-0023, item 13): whatever the clients managed by then, n7 is handed y=1 at t=117
        // and z=1 at t=260, and is cut off from t=120 to t=220. Every run passes the monitor.
        for (RaftConfig config : CONFIGS) {
            for (long seed = 1; seed <= 2; seed++) {
                for (var conditions : List.of(new NetworkConditions(seed, 1, 0), new NetworkConditions(seed, 1, 100))) {
                    for (SessionPolicy.AfterExpiry afterExpiry : List.of(STOP, REREGISTER)) {
                        for (long expiry : List.of(0L, 60L, 150L)) {
                            var run = SessionsScenario.run(afterExpiry, config.withSessionTimeout(expiry), conditions);
                            var faults = new ArrayList<String>();
                            for (TraceEvent event : run.cluster().network().trace()) {
                                switch (event) {
                                    case TraceEvent.Partitioned(SimTime time, List<NodeId> side, List<NodeId> rest) ->
                                            faults.add("t=" + time.ticks() + " cut " + side);
                                    case TraceEvent.Healed(SimTime time) -> faults.add("t=" + time.ticks() + " heal");
                                    case TraceEvent.Input(SimTime time, NodeId node, var input, boolean delivered) ->
                                            faults.add("t=" + time.ticks() + " " + node + " " + input + " " + delivered);
                                    default -> { }
                                }
                            }
                            assertEquals(List.of("t=117 n7 ClientCommand[command=y=1] true", "t=120 cut [n7]",
                                    "t=220 heal", "t=260 n7 ClientCommand[command=z=1] true"), faults);
                            assertEquals(List.of(), run.cluster().violations());
                            if (expiry == 0) {
                                assertEquals(0L, value(metrics(run), Metric.SESSIONS_EXPIRED));
                            }
                        }
                    }
                }
            }
        }
    }

    private void runsOnOtherClusterSizes() {
        for (int nodes : List.of(3, 7)) {
            var run = SessionsScenario.run(STOP, nodes, RaftScenario.LATENCY, RaftScenario.CONFIG.withSessionTimeout(60),
                    NetworkConditions.FIXED);
            assertEquals(nodes, run.cluster().members().size());
            assertEquals(new NodeId(nodes + 1), run.steady());
            assertEquals(new NodeId(nodes + 2), run.cutOff());
            assertEquals(6, run.cluster().clients().size());
            assertEquals(new NodeId(nodes + 6), run.cluster().clients().lastKey());
            assertEquals(List.of("v" + (nodes + 6) + "=1", "v" + (nodes + 6) + "=2", "v" + (nodes + 6) + "=3"),
                    run.cluster().clients().lastEntry().getValue().commands());
            assertEquals(List.of(), run.cluster().violations());
        }
        assertThrows(IllegalArgumentException.class, () -> SessionsScenario.run(STOP, 2, RaftScenario.LATENCY,
                RaftScenario.CONFIG, NetworkConditions.FIXED));
    }

    private void retriedClientsOpenOneSessionEachAndTheBoundEvictsTheLeastRecent() {
        // ADR-0030. Seed 9, jitter 1, 50 per thousand, no timeout: n11's answer for its registration is lost at t=112
        // (index 19), and its retry reaches the leader at t=134 (index 25). Without retries it opens a seventh session;
        // with them it is a copy, answered with session 19.
        var lossy = new NetworkConditions(9, 1, 50);
        var plain = metrics(SessionsScenario.run(STOP, false, RaftScenario.NODES, RaftScenario.LATENCY, RaftScenario.CONFIG,
                lossy));
        var retried = metrics(SessionsScenario.run(STOP, true, RaftScenario.NODES, RaftScenario.LATENCY, RaftScenario.CONFIG,
                lossy));
        assertEquals(List.of(7L, 0L, 7L), List.of(value(plain, Metric.REGISTRATIONS),
                value(plain, Metric.DUPLICATE_REGISTRATIONS), value(plain, Metric.SESSIONS_LIVE)));
        assertEquals(List.of(6L, 1L, 6L), List.of(value(retried, Metric.REGISTRATIONS),
                value(retried, Metric.DUPLICATE_REGISTRATIONS), value(retried, Metric.SESSIONS_LIVE)));
        // At most four sessions, without jitter: n10's registration (t=86) evicts n8's idle session; n11's (t=106) evicts
        // n7's, which wrote x=5 last and keeps alive next at t=108. Told so at t=116, n7 registers again (index 27,
        // evicting n9's), and the answer is dropped at the cut; its copy after the heal (index 36) is a duplicate.
        var bounded = RaftScenario.CONFIG.withMaxSessions(4);
        var boundedRun = SessionsScenario.run(REREGISTER, true, RaftScenario.NODES, RaftScenario.LATENCY, bounded,
                NetworkConditions.FIXED);
        assertEquals(List.of("t=86 SessionExpired[index=16, client=n8, session=4, evicted=true]",
                "t=106 SessionExpired[index=22, client=n7, session=3, evicted=true]",
                "t=122 SessionExpired[index=27, client=n9, session=9, evicted=true]"),
                observed(boundedRun, N1, SessionExpired.class));
        assertEquals("# sessions client=n7 policy=reregister retried=on expiry=0 maxsessions=4 commands=x=5:completed:"
                + "executed=1,y=1:completed:executed=1,z=1:completed:executed=1 session=27 registrations=7 expired=3"
                + " expired-replies=1 live=4 copies=1 evicted=3 peak=4 lost=1 duplicates=0 leaders=term1:n1 converged=yes"
                + " invariants=ok", SessionsScenario.render(REREGISTER, true, bounded, NetworkConditions.FIXED).getLast());
        for (RaftConfig config : CONFIGS) {
            for (long seed = 1; seed <= 3; seed++) {
                var run = SessionsScenario.run(REREGISTER, true, RaftScenario.NODES, RaftScenario.LATENCY,
                        config.withMaxSessions(3).withSessionTimeout(60), new NetworkConditions(seed, 1, 100));
                assertEquals(List.of(), run.cluster().violations());
                assertTrue(value(metrics(run), Metric.SESSIONS_PEAK) == 3);
            }
        }
    }

    private void retentionMetricsOfTheDemo() {
        // ADR-0030: seed 27, jitter 1, 50 per thousand, a timeout of 60, stopping clients (EXP-0034's development
        // runs). Without retries a registration answered too late opens an eighth session; with them it is a copy.
        // With them, seven keep-alives are sent again with their numbers. Both lose two sessions (n7's at the cut,
        // and one more).
        var lossy = new NetworkConditions(27, 1, 50);
        var timed = RaftScenario.CONFIG.withSessionTimeout(60);
        var plain = metrics(SessionsScenario.run(STOP, false, RaftScenario.NODES, RaftScenario.LATENCY, timed, lossy));
        var retried = metrics(SessionsScenario.run(STOP, true, RaftScenario.NODES, RaftScenario.LATENCY, timed, lossy));
        var retention = List.of(Metric.REGISTRATIONS, Metric.DUPLICATE_REGISTRATIONS, Metric.SESSIONS_EVICTED,
                Metric.SESSIONS_PEAK, Metric.SESSIONS_LOST, Metric.KEEPALIVE_RETRIES);
        assertEquals(List.of(8L, 0L, 0L, 7L, 2L, 0L), retention.stream().map(metric -> value(plain, metric)).toList());
        assertEquals(List.of(7L, 1L, 0L, 6L, 2L, 7L), retention.stream().map(metric -> value(retried, metric)).toList());
        // The bound of four at seed 0, without loss: three evictions, n7's session lost once, nothing retried.
        var bounded = metrics(SessionsScenario.run(REREGISTER, true, RaftScenario.NODES, RaftScenario.LATENCY,
                RaftScenario.CONFIG.withMaxSessions(4), NetworkConditions.FIXED));
        assertEquals(List.of(7L, 1L, 3L, 4L, 1L, 0L), retention.stream().map(metric -> value(bounded, metric)).toList());
        // Evicted sessions count among the expired ones (ADR-0030, item 12).
        assertEquals(3L, value(bounded, Metric.SESSIONS_EXPIRED));
    }

    private void renderingRepeatsAndSummarizes() {
        var config = RaftScenario.CONFIG.withSessionTimeout(SessionsScenario.EXPIRY);
        var first = SessionsScenario.render(STOP, config, NetworkConditions.FIXED);
        assertEquals(first, SessionsScenario.render(STOP, config, NetworkConditions.FIXED));
        assertTrue(first.getFirst().contains("raft-sessions-stop-expiry60"));
        assertEquals("# sessions client=n7 policy=stop expiry=60 commands=x=5:completed:executed=1,"
                + "y=1:abandoned:executed=1,z=1:abandoned:executed=0 session=stopped registrations=6 expired=5"
                + " expired-replies=1 live=1 duplicates=0 leaders=term1:n1 converged=yes invariants=ok", first.getLast());
        // At t=400 a keep-alive is still on its way to the followers here, so the logs differ, as they may.
        assertEquals("# sessions client=n7 policy=reregister expiry=60 commands=x=5:completed:executed=1,"
                + "y=1:completed:executed=2,z=1:completed:executed=1 session=38 registrations=7 expired=5"
                + " expired-replies=1 live=2 duplicates=1 leaders=term1:n1 converged=no invariants=ok",
                SessionsScenario.render(REREGISTER, config, NetworkConditions.FIXED).getLast());
        assertTrue(SessionsScenario.render(STOP, RaftScenario.CONFIG, NetworkConditions.FIXED).getLast()
                .contains(" expiry=0 "));
        // ADR-0030: retried=on alone, without a bound, adds the retention fields after live=. Without loss no answer is
        // lost, so no registration is copied; nothing is evicted; all six sessions were open at once before the first
        // expiry; n7 lost its session once. The rest is the plain run's line.
        var retried = SessionsScenario.render(STOP, true, config, NetworkConditions.FIXED);
        assertTrue(retried.getFirst().contains("raft-sessions-stop-retried-expiry60"));
        assertEquals("# sessions client=n7 policy=stop retried=on expiry=60 commands=x=5:completed:executed=1,"
                + "y=1:abandoned:executed=1,z=1:abandoned:executed=0 session=stopped registrations=6 expired=5"
                + " expired-replies=1 live=1 copies=0 evicted=0 peak=6 lost=1 duplicates=0 leaders=term1:n1 converged=yes"
                + " invariants=ok", retried.getLast());
    }
}
