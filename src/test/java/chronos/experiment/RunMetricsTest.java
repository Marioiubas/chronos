package chronos.experiment;

import chronos.consensus.ClientCommand;
import chronos.consensus.ClientRequest;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.RaftNode;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceFormat;
import java.util.List;
import java.util.OptionalLong;
import java.util.TreeMap;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** Metrics of hand-checked runs of the default cluster (n1 leads term 1 from t=27). */
public final class RunMetricsTest {
    static final RaftConfig CONFIG = new RaftConfig(20, 40, 8);
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);

    public static List<TestCase> cases() {
        var suite = new RunMetricsTest();
        return List.of(
                new TestCase("RunMetricsTest.countsMatchTheTraceAndTheRun", suite::countsMatchTheTraceAndTheRun),
                new TestCase("RunMetricsTest.missingLeaderAndUncommittedEntriesAreVisible", suite::missingLeaderAndUncommittedEntriesAreVisible),
                new TestCase("RunMetricsTest.everyMetricHasAValueSlot", suite::everyMetricHasAValueSlot),
                new TestCase("RunMetricsTest.finalTermIsTheHighestNotTheLastObserved", suite::finalTermIsTheHighestNotTheLastObserved),
                new TestCase("RunMetricsTest.equalCommandsAtDifferentIndexesAreDistinctEntries", suite::equalCommandsAtDifferentIndexesAreDistinctEntries),
                new TestCase("RunMetricsTest.clientMetricsCountRequestsAnswersAndExecutions", suite::clientMetricsCountRequestsAnswersAndExecutions),
                new TestCase("RunMetricsTest.reorderingCountsFirstExecutions", suite::reorderingCountsFirstExecutions),
                new TestCase("RunMetricsTest.expiryMetricsTakeTheBusiestServerAndSkipKeepAlives", suite::expiryMetricsTakeTheBusiestServerAndSkipKeepAlives),
                new TestCase("RunMetricsTest.probeRoundsCountDistinctRoundsOfEachLeaderAndTerm", suite::probeRoundsCountDistinctRoundsOfEachLeaderAndTerm),
                new TestCase("RunMetricsTest.heldWritesCountTheLeadersHolds", suite::heldWritesCountTheLeadersHolds),
                new TestCase("RunMetricsTest.clockMetricsTakeTheRatesInForceAtEachTick", suite::clockMetricsTakeTheRatesInForceAtEachTick),
                new TestCase("RunMetricsTest.retentionMetricsCountEvictionsAndLostSessions", suite::retentionMetricsCountEvictionsAndLostSessions)
        );
    }

    static RaftCluster cluster(NetworkConditions conditions) {
        return new RaftCluster(Topology.fullMesh(5, 2), CONFIG, conditions);
    }

    private static long value(RunMetrics metrics, Metric metric) {
        return metrics.get(metric).orElseThrow();
    }

    private void countsMatchTheTraceAndTheRun() {
        var cluster = cluster(NetworkConditions.FIXED);
        var network = cluster.network();
        long events = network.runUntil(new SimTime(40), 100_000);
        network.scheduleInput(new SimTime(40), N1, new ClientCommand("x=1"));
        network.scheduleInput(new SimTime(40), N2, new ClientCommand("y=2"));
        events += network.runUntil(new SimTime(60), 100_000);
        var metrics = RunMetrics.of(new ScenarioRun(cluster, events));
        // The footer counts the same trace with independent code.
        String footer = TraceFormat.footer(network, "horizon", events);
        assertTrue(footer.contains(" events=" + value(metrics, Metric.EVENTS) + " sent=" + value(metrics, Metric.SENT)
                + " delivered=" + value(metrics, Metric.DELIVERED) + " dropped=" + value(metrics, Metric.DROPPED) + " "));
        assertEquals(27L, value(metrics, Metric.FIRST_LEADER_TICK));
        assertEquals(1L, value(metrics, Metric.LEADER_TERMS));
        assertEquals(1L, value(metrics, Metric.FINAL_TERM));
        assertEquals(2L, value(metrics, Metric.COMMANDS));
        assertEquals(1L, value(metrics, Metric.REJECTED));
        assertEquals(1L, value(metrics, Metric.ACCEPTED));
        assertEquals(1L, value(metrics, Metric.APPLIED));
        assertEquals(0L, value(metrics, Metric.ACCEPTED_NOT_APPLIED));
        // x=1 commits at t=44; the t=51 heartbeat tells the followers, who apply it by t=53.
        assertEquals(1L, value(metrics, Metric.CONVERGED));
        assertEquals(0L, value(metrics, Metric.VIOLATIONS));
    }

    private void missingLeaderAndUncommittedEntriesAreVisible() {
        var early = cluster(NetworkConditions.FIXED);
        long events = early.network().runUntil(new SimTime(10), 100_000);
        var before = RunMetrics.of(new ScenarioRun(early, events));
        assertEquals(OptionalLong.empty(), before.get(Metric.FIRST_LEADER_TICK));
        assertEquals(0L, value(before, Metric.LEADER_TERMS));
        assertEquals(0L, value(before, Metric.FINAL_TERM));
        assertEquals(1L, value(before, Metric.CONVERGED));

        // The leader n1 is cut off with n2 and accepts a command it can never commit. On the
        // other side n3 and n5 both stand for term 2 at t=62 and split the vote (each needs
        // all three remaining votes); n5 wins term 3 at t=86. Leaders: term 1 and term 3.
        var split = cluster(NetworkConditions.FIXED);
        var network = split.network();
        events = network.runUntil(new SimTime(40), 100_000);
        network.schedulePartition(new SimTime(40), List.of(N1, N2));
        network.scheduleInput(new SimTime(41), N1, new ClientCommand("lost=1"));
        events += network.runUntil(new SimTime(120), 100_000);
        var metrics = RunMetrics.of(new ScenarioRun(split, events));
        // The first leader, not the latest (n5 at t=86).
        assertEquals(27L, value(metrics, Metric.FIRST_LEADER_TICK));
        assertEquals(1L, value(metrics, Metric.ACCEPTED));
        assertEquals(0L, value(metrics, Metric.APPLIED));
        assertEquals(1L, value(metrics, Metric.ACCEPTED_NOT_APPLIED));
        assertEquals(2L, value(metrics, Metric.LEADER_TERMS));
        assertEquals(3L, value(metrics, Metric.FINAL_TERM));
        assertEquals(0L, value(metrics, Metric.CONVERGED));
        assertEquals(0L, value(metrics, Metric.VIOLATIONS));
    }

    private void everyMetricHasAValueSlot() {
        var metrics = RunMetrics.of(new ScenarioRun(cluster(NetworkConditions.FIXED), 0));
        assertEquals(Metric.values().length, metrics.values().size());
        assertEquals(List.of(Metric.values()), List.copyOf(metrics.values().keySet()));
        // Not empty (EnumMap's own copy rejects an empty map) but incomplete.
        assertThrows(IllegalArgumentException.class,
                () -> new RunMetrics(java.util.Map.of(Metric.EVENTS, OptionalLong.of(1))));
        assertThrows(IllegalArgumentException.class, () -> new ScenarioRun(cluster(NetworkConditions.FIXED), -1));
        assertEquals(Metric.FIRST_LEADER_TICK, Metric.parse("first_leader_tick"));
        assertThrows(IllegalArgumentException.class, () -> Metric.parse("FIRST_LEADER_TICK"));
    }

    private void finalTermIsTheHighestNotTheLastObserved() {
        // n1 leads term 1 and crashes at t=40; n5 wins term 3 at t=86 (after a split vote in
        // term 2). n1 recovers at t=100 with its durable term 1, the trace's last observation.
        var cluster = cluster(NetworkConditions.FIXED);
        var network = cluster.network();
        network.scheduleCrash(new SimTime(40), N1);
        network.scheduleRecover(new SimTime(100), N1);
        long events = network.runUntil(new SimTime(100), 100_000);
        var last = network.trace().getLast();
        assertEquals("Observed[time=SimTime[ticks=100], node=n1, observation=RaftState[term=1, role=FOLLOWER, "
                + "votedFor=n1, leader=null]]", last.toString());
        var metrics = RunMetrics.of(new ScenarioRun(cluster, events));
        assertEquals(3L, value(metrics, Metric.FINAL_TERM));
        assertEquals(2L, value(metrics, Metric.LEADER_TERMS));
    }

    private void equalCommandsAtDifferentIndexesAreDistinctEntries() {
        var cluster = cluster(NetworkConditions.FIXED);
        var network = cluster.network();
        long events = network.runUntil(new SimTime(40), 100_000);
        network.scheduleInput(new SimTime(40), N1, new ClientCommand("x=1"));
        network.scheduleInput(new SimTime(41), N1, new ClientCommand("x=1"));
        events += network.runUntil(new SimTime(80), 100_000);
        var metrics = RunMetrics.of(new ScenarioRun(cluster, events));
        assertEquals(2L, value(metrics, Metric.ACCEPTED));
        assertEquals(2L, value(metrics, Metric.APPLIED));
        assertEquals(0L, value(metrics, Metric.ACCEPTED_NOT_APPLIED));
    }

    /** Three servers and client n4 with a one-tick timeout, so it resends every request before any answer. */
    private static RaftCluster impatient(RaftClient.Mode mode) {
        var servers = List.of(N1, N2, new NodeId(3));
        var cluster = RaftCluster.withClients(Topology.fullMesh(4, 2), CONFIG, NetworkConditions.FIXED,
                java.util.Map.of(new NodeId(4), new RaftClient(servers, List.of("a", "b", "c"), mode, 40, 1)));
        cluster.network().runUntil(new SimTime(300), 100_000);
        return cluster;
    }

    private static long requests(RaftCluster cluster) {
        return cluster.network().trace().stream().filter(event -> event instanceof chronos.network.TraceEvent.Sent(_,
                chronos.network.Message message) && message.body() instanceof ClientRequest).count();
    }

    private void clientMetricsCountRequestsAnswersAndExecutions() {
        // Without clients every client metric is 0.
        var none = RunMetrics.of(new ScenarioRun(cluster(NetworkConditions.FIXED), 0));
        for (Metric metric : Metric.values()) {
            if (metric.group() == Metric.Group.CLIENTS) {
                assertEquals(0L, value(none, metric));
            }
        }
        // New numbers for each resend: every copy that commits runs again.
        var naive = impatient(RaftClient.Mode.AT_LEAST_ONCE);
        var metrics = RunMetrics.of(new ScenarioRun(naive, 0));
        long runs = naive.node(N1).appliedCommands().size() - 1;
        assertTrue(runs > 3);
        assertEquals(3L, value(metrics, Metric.CLIENT_COMMANDS));
        assertEquals(requests(naive), value(metrics, Metric.CLIENT_REQUESTS));
        assertTrue(requests(naive) > 3);
        assertEquals(3L, value(metrics, Metric.CLIENT_COMPLETED));
        assertEquals(3L, value(metrics, Metric.CLIENT_EXECUTED));
        assertEquals(runs - 3, value(metrics, Metric.CLIENT_DUPLICATES));
        // The same numbers for each resend: the copies are ignored.
        var careful = RunMetrics.of(new ScenarioRun(impatient(RaftClient.Mode.EXACTLY_ONCE), 0));
        assertEquals(3L, value(careful, Metric.CLIENT_EXECUTED));
        assertEquals(0L, value(careful, Metric.CLIENT_DUPLICATES));
        assertEquals(Metric.Group.CLIENTS, Metric.parse("client_duplicates").group());
        assertEquals(Metric.Group.RUN, Metric.VIOLATIONS.group());
        // Two clients may send the same text: each runs its own command once, which is no duplicate.
        var servers = List.of(N1, N2, new NodeId(3));
        var shared = RaftCluster.withClients(Topology.fullMesh(5, 2), CONFIG, NetworkConditions.FIXED, java.util.Map.of(
                new NodeId(4), new RaftClient(servers, List.of("a"), RaftClient.Mode.EXACTLY_ONCE, 40, 20),
                new NodeId(5), new RaftClient(servers, List.of("a"), RaftClient.Mode.EXACTLY_ONCE, 40, 20)));
        shared.network().runUntil(new SimTime(200), 100_000);
        var both = RunMetrics.of(new ScenarioRun(shared, 0));
        assertEquals(List.of(RaftNode.NOOP, "a", "a"), shared.node(N1).appliedCommands());
        assertEquals(2L, value(both, Metric.CLIENT_COMMANDS));
        assertEquals(2L, value(both, Metric.CLIENT_EXECUTED));
        assertEquals(0L, value(both, Metric.CLIENT_DUPLICATES));
    }

    /** A write counts when a write its client issued later was first executed at a lower index. */
    private static long reordered(List<String> writes, java.util.Map<String, Long> executedAt) {
        long count = 0;
        for (int i = 0; i < writes.size(); i++) {
            for (int j = i + 1; j < writes.size(); j++) {
                if (executedAt.get(writes.get(j)) < executedAt.get(writes.get(i))) {
                    count++;
                    break;
                }
            }
        }
        return count;
    }

    private void reorderingCountsFirstExecutions() {
        // An at-least-once client with four writes in flight under loss: a retried write may run twice. The metric
        // must match a pairwise count over each write's first execution, and in some seed the last execution would
        // give another count, so the comparison can tell them apart.
        var servers = List.of(N1, N2, new NodeId(3), new NodeId(4), new NodeId(5));
        var client = new NodeId(6);
        var writes = new java.util.ArrayList<String>();
        for (int write = 1; write <= 16; write++) {
            writes.add("x=" + write);
        }
        boolean lastWouldDiffer = false;
        for (long seed = 1; seed <= 20; seed++) {
            var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), CONFIG, new NetworkConditions(seed, 2, 150),
                    java.util.Map.of(client, new RaftClient(servers, writes,
                            chronos.consensus.ClientPolicy.of(RaftClient.Mode.AT_LEAST_ONCE, 40, 20).withWindow(4))));
            long events = cluster.network().runUntil(new SimTime(600), 1_000_000);
            var first = new java.util.TreeMap<String, Long>();
            var last = new java.util.TreeMap<String, Long>();
            for (var event : cluster.network().trace()) {
                if (event instanceof chronos.network.TraceEvent.Observed(_, NodeId node,
                        chronos.consensus.EntryApplied applied) && node.equals(N1) && applied.request() != null
                        && applied.executed()) {
                    first.putIfAbsent(applied.command(), applied.index());
                    last.put(applied.command(), applied.index());
                }
            }
            if (!first.keySet().containsAll(writes)) {
                continue; // n1 missed some writes, for example while it was behind
            }
            long metric = value(RunMetrics.of(new ScenarioRun(cluster, events)), Metric.REORDERED_WRITES);
            assertEquals(reordered(writes, first), metric);
            lastWouldDiffer |= reordered(writes, last) != metric;
        }
        assertTrue(lastWouldDiffer);
    }

    private void expiryMetricsTakeTheBusiestServerAndSkipKeepAlives() {
        // ADR-0023: n1 leads from t=27, and n5 is down from t=30. Client n6 registers at t=40 (session 2, open on n1
        // to n4 from t=46), writes a, then keeps alive every 20 ticks. The open sessions are the most on any member,
        // 1, though n5 has none; the requests are a's alone, though the keep-alives are requests on the wire.
        var servers = List.of(N1, N2, new NodeId(3), new NodeId(4), new NodeId(5));
        var policy = chronos.consensus.ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 40, 20)
                .withSession(new chronos.consensus.SessionPolicy(20, chronos.consensus.SessionPolicy.AfterExpiry.STOP));
        var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), CONFIG, NetworkConditions.FIXED,
                java.util.Map.of(new NodeId(6), new RaftClient(servers, List.of("a"), policy)));
        cluster.network().scheduleCrash(new SimTime(30), new NodeId(5));
        cluster.network().runUntil(new SimTime(200), 100_000);
        var metrics = RunMetrics.of(new ScenarioRun(cluster, 0));
        assertEquals(0, cluster.node(new NodeId(5)).liveSessions());
        assertEquals(1L, value(metrics, Metric.SESSIONS_LIVE));
        assertEquals(1L, value(metrics, Metric.REGISTRATIONS));
        assertEquals(1L, value(metrics, Metric.CLIENT_REQUESTS));
        assertTrue(requests(cluster) > 1);
        assertEquals(0L, value(metrics, Metric.SESSIONS_EXPIRED));
        assertEquals(0L, value(metrics, Metric.EXPIRED_REPLIES));
        assertEquals(List.of(), cluster.violations());
    }

    private void retentionMetricsCountEvictionsAndLostSessions() {
        // ADR-0030: at most one registered session. n6 registers at t=40, writes a, and keeps alive every 20 ticks;
        // n7 registers at t=100, which evicts n6's session, and writes b. n6's next keep-alive is answered that its
        // session expired: one lost session, one eviction (also an expiry), two sessions opened, never two at once.
        // Without loss every answer arrives well within the retry timeout of 20, so no keep-alive is sent again.
        var servers = List.of(N1, N2, new NodeId(3), new NodeId(4), new NodeId(5));
        var retried = new chronos.consensus.SessionPolicy(20, chronos.consensus.SessionPolicy.AfterExpiry.STOP, true);
        var clients = new TreeMap<NodeId, RaftClient>();
        clients.put(new NodeId(6), new RaftClient(servers, List.of("a"), chronos.consensus.ClientPolicy.of(
                RaftClient.Mode.EXACTLY_ONCE, 40, 20).withSession(retried)));
        clients.put(new NodeId(7), new RaftClient(servers, List.of("b"), chronos.consensus.ClientPolicy.of(
                RaftClient.Mode.EXACTLY_ONCE, 100, 20).withSession(retried)));
        var cluster = RaftCluster.withClients(Topology.fullMesh(7, 2), CONFIG.withMaxSessions(1), NetworkConditions.FIXED,
                clients);
        cluster.network().runUntil(new SimTime(200), 100_000);
        var metrics = RunMetrics.of(new ScenarioRun(cluster, 0));
        assertEquals(List.of(2L, 0L, 1L, 1L, 1L, 0L), java.util.stream.Stream.of(Metric.REGISTRATIONS,
                Metric.DUPLICATE_REGISTRATIONS, Metric.SESSIONS_EVICTED, Metric.SESSIONS_PEAK, Metric.SESSIONS_LOST,
                Metric.KEEPALIVE_RETRIES).map(metric -> value(metrics, metric)).toList());
        assertEquals(1L, value(metrics, Metric.SESSIONS_EXPIRED));
        assertEquals(1L, value(metrics, Metric.SESSIONS_LIVE));
        assertTrue(cluster.clients().get(new NodeId(6)).stopped());
        assertEquals(RaftClient.Outcome.COMPLETED, cluster.clients().get(new NodeId(7)).outcome(0));
        assertEquals(List.of(), cluster.violations());
    }

    /** The AppendEntries handed to the network, as source, term, and probe, in trace order. */
    private static List<List<Long>> probesSent(RaftCluster cluster) {
        return cluster.network().trace().stream()
                .filter(event -> event instanceof chronos.network.TraceEvent.Sent(_, chronos.network.Message message)
                        && message.body() instanceof chronos.consensus.RaftMessage.AppendEntries)
                .map(event -> ((chronos.network.TraceEvent.Sent) event).message())
                .map(message -> List.of((long) message.source().number(),
                        ((chronos.consensus.RaftMessage.AppendEntries) message.body()).term(),
                        ((chronos.consensus.RaftMessage.AppendEntries) message.body()).probe()))
                .toList();
    }

    private void probeRoundsCountDistinctRoundsOfEachLeaderAndTerm() {
        // ADR-0027: a client reads x 30 times at the leader, one read at a time; each read starts a round. n1 leads
        // term 1, crashes at t=70 and recovers at t=71, so its rounds restart at 1. Another server leads term 2 and
        // is handed TransferLeadership(n1) at t=150 (the input changes nothing at a server that does not lead), so
        // n1 leads again; its rounds of term 3 start at 1 again because its recovery reset the counter and it
        // started none while following.
        var servers = List.of(N1, N2, new NodeId(3));
        var reader = new RaftClient(servers, java.util.Collections.nCopies(30, "?x"),
                chronos.consensus.ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 40, 20));
        var cluster = RaftCluster.withClients(Topology.fullMesh(4, 2), CONFIG, NetworkConditions.FIXED,
                java.util.Map.of(new NodeId(4), reader));
        cluster.network().scheduleCrash(new SimTime(70), N1);
        cluster.network().scheduleRecover(new SimTime(71), N1);
        for (NodeId server : servers.subList(1, 3)) {
            cluster.network().scheduleInput(new SimTime(150), server, new chronos.consensus.TransferLeadership(N1));
        }
        cluster.network().runUntil(new SimTime(400), 100_000);
        var metrics = RunMetrics.of(new ScenarioRun(cluster, 0));
        List<List<Long>> sent = probesSent(cluster);
        // n1 sent round 1 in two terms: a count keyed without the term would merge them.
        assertEquals(List.of(1L, 3L), sent.stream().filter(probe -> probe.get(0) == 1 && probe.get(2) == 1)
                .map(probe -> probe.get(1)).distinct().toList());
        long rounds = sent.stream().filter(probe -> probe.get(2) > 0).distinct().count();
        assertEquals(rounds, value(metrics, Metric.PROBE_ROUNDS));
        assertTrue(rounds > sent.stream().filter(probe -> probe.get(2) > 0).map(probe -> List.of(probe.get(0), probe.get(2)))
                .distinct().count());
        // A round goes out more than once (heartbeats carry it while reads wait), and is counted once; heartbeats
        // without a round (probe 0) are not counted.
        assertTrue(sent.stream().filter(probe -> probe.get(2) > 0).count() > rounds);
        assertTrue(sent.stream().distinct().count() > rounds);
        assertTrue(rounds > 30);
        assertEquals(List.of(), cluster.violations());

        // Without reads no round goes out. With a lease bound every broadcast is a round of its own (V16-m2): the
        // leader's first broadcast and one per heartbeat; a resend to one follower carries the current round.
        var quiet = cluster(NetworkConditions.FIXED);
        quiet.network().runUntil(new SimTime(100), 100_000);
        assertEquals(0L, value(RunMetrics.of(new ScenarioRun(quiet, 0)), Metric.PROBE_ROUNDS));
        var leasing = new RaftCluster(Topology.fullMesh(5, 2), CONFIG.withPreVote(true).withLeaseBound(1000),
                NetworkConditions.FIXED);
        leasing.network().runUntil(new SimTime(100), 100_000);
        var leased = RunMetrics.of(new ScenarioRun(leasing, 0));
        assertEquals(1L, value(leased, Metric.LEADER_TERMS));
        long heartbeats = leasing.network().trace().stream().filter(event -> event instanceof chronos.network.TraceEvent
                .TimerFired(_, _, String timer) && timer.equals(RaftNode.HEARTBEAT_TIMER)).count();
        assertTrue(heartbeats > 0);
        assertEquals(1 + heartbeats, value(leased, Metric.PROBE_ROUNDS));
    }

    private void heldWritesCountTheLeadersHolds() {
        // ADR-0028: an exactly-once client with four writes in flight under jitter, with FIFO order and without. The
        // metric counts the RequestHeld observations, every held copy; without FIFO order nothing is held.
        var servers = List.of(N1, N2, new NodeId(3), new NodeId(4), new NodeId(5));
        var client = new NodeId(6);
        var writes = new java.util.ArrayList<String>();
        for (int write = 1; write <= 16; write++) {
            writes.add("x=" + write);
        }
        long heldInAll = 0;
        for (long seed = 1; seed <= 5; seed++) {
            for (boolean fifo : List.of(true, false)) {
                var policy = chronos.consensus.ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 40, 20).withWindow(4)
                        .withFifo(fifo);
                var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), CONFIG, new NetworkConditions(seed, 2, 0),
                        java.util.Map.of(client, new RaftClient(servers, writes, policy)));
                long events = cluster.network().runUntil(new SimTime(400), 1_000_000);
                long observed = cluster.network().trace().stream().filter(event -> event instanceof
                        chronos.network.TraceEvent.Observed(_, _, chronos.consensus.RequestHeld _)).count();
                long metric = value(RunMetrics.of(new ScenarioRun(cluster, events)), Metric.HELD_WRITES);
                assertEquals(observed, metric);
                if (fifo) {
                    heldInAll += metric;
                } else {
                    assertEquals(0L, metric);
                }
            }
        }
        assertTrue(heldInAll > 0);
    }

    private void clockMetricsTakeTheRatesInForceAtEachTick() {
        // ADR-0029. Seed 1, drift 300: the servers draw 1028, 1007, 862, 922, and 716, and n4 leads first, at t=28,
        // although n1 and n2 run faster (its own short timeout won): its rank is 1 + 2 = 3. The spread is 1028 over
        // 716: ceil(1028000 / 716) = 1436 per thousand. The two clients run at 1000, faster than n4: counted as
        // servers, they would make its rank 5. No lease is set, so no lease answer and no overlap.
        var servers = List.of(N1, N2, new NodeId(3), new NodeId(4), new NodeId(5));
        var clients = new TreeMap<NodeId, RaftClient>();
        clients.put(new NodeId(6), new RaftClient(servers, List.of("x=1"), RaftClient.Mode.EXACTLY_ONCE, 40, 20));
        clients.put(new NodeId(7), new RaftClient(servers, List.of("?x"), RaftClient.Mode.EXACTLY_ONCE, 50, 20));
        var drifting = RaftCluster.withClients(Topology.fullMesh(7, 2), CONFIG, new NetworkConditions(1, 0, 0, 300),
                clients);
        assertEquals(List.of(1028, 1007, 862, 922, 716),
                servers.stream().map(server -> drifting.network().clockRate(server)).toList());
        assertEquals(1000, drifting.network().clockRate(new NodeId(6)));
        long events = drifting.network().runUntil(new SimTime(40), 10_000);
        var metrics = RunMetrics.of(new ScenarioRun(drifting, events));
        assertEquals(OptionalLong.of(28), metrics.get(Metric.FIRST_LEADER_TICK));
        assertEquals(OptionalLong.of(3), metrics.get(Metric.FIRST_LEADER_RANK));
        assertEquals(OptionalLong.of(1436), metrics.get(Metric.CLOCK_SPREAD));
        assertEquals(OptionalLong.of(0), metrics.get(Metric.LEASE_OVERLAPS));
        // Changes at one tick count together. Three exact servers: n1 runs at 3000 from t=10 (spread 3000); at t=20
        // n2 slows to 500 and then n1 returns to 1000, so the rates in force after t=20 are 1000, 500, 1000 (spread
        // 2000). The intermediate 3000 over 500 = 6000 never stood at the end of a tick.
        var faulted = new RaftCluster(Topology.fullMesh(3, 2), CONFIG, NetworkConditions.FIXED);
        faulted.network().scheduleClockRate(new SimTime(10), N1, 3000);
        faulted.network().scheduleClockRate(new SimTime(20), N2, 500);
        faulted.network().scheduleClockRate(new SimTime(20), N1, 1000);
        long more = faulted.network().runUntil(new SimTime(5), 10_000);
        // Before any leader: the rank is missing, the spread exact.
        var early = RunMetrics.of(new ScenarioRun(faulted, more));
        assertEquals(OptionalLong.empty(), early.get(Metric.FIRST_LEADER_RANK));
        assertEquals(OptionalLong.of(1000), early.get(Metric.CLOCK_SPREAD));
        more += faulted.network().runUntil(new SimTime(30), 10_000);
        assertEquals(OptionalLong.of(3000), RunMetrics.of(new ScenarioRun(faulted, more)).get(Metric.CLOCK_SPREAD));
    }
}
