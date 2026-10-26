package chronos.consensus;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import chronos.network.TraceFormat;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.TreeMap;
import java.util.TreeSet;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** Five real RaftNodes: liveness observations under stated timing, and safety checks. */
public final class RaftClusterTest {
    private static final RaftConfig CONFIG = new RaftConfig(20, 40, 8);
    /** With and without PreVote (ADR-0012). */
    private static final List<RaftConfig> BOTH = List.of(CONFIG, CONFIG.withPreVote(true));
    /** Every safety test runs in all four combinations of PreVote and CheckQuorum (ADR-0013). */
    private static final List<RaftConfig> ALL = List.of(CONFIG, CONFIG.withPreVote(true),
            CONFIG.withCheckQuorum(true), CONFIG.withPreVote(true).withCheckQuorum(true));

    public static List<TestCase> cases() {
        var suite = new RaftClusterTest();
        return List.of(
                new TestCase("RaftClusterTest.electsOneStableLeaderUnderFixedLatency", suite::electsOneStableLeaderUnderFixedLatency),
                new TestCase("RaftClusterTest.splitVotesOccurForSomeSeedsAndResolve", suite::splitVotesOccurForSomeSeedsAndResolve),
                new TestCase("RaftClusterTest.safetyHoldsUnderLossJitterAndCrashes", suite::safetyHoldsUnderLossJitterAndCrashes),
                new TestCase("RaftClusterTest.replicatesCommandsToEveryNodeInOrder", suite::replicatesCommandsToEveryNodeInOrder),
                new TestCase("RaftClusterTest.recoveredFollowerCatchesUp", suite::recoveredFollowerCatchesUp),
                new TestCase("RaftClusterTest.minorityLeaderCannotCommitAndIsOverwrittenAfterHealing", suite::minorityLeaderCannotCommitAndIsOverwrittenAfterHealing),
                new TestCase("RaftClusterTest.safetyHoldsUnderEveryFaultWithCommands", suite::safetyHoldsUnderEveryFaultWithCommands),
                new TestCase("RaftClusterTest.clusterRejectsUnknownNodes", suite::clusterRejectsUnknownNodes),
                new TestCase("RaftClusterTest.currentLeaderIgnoresCrashedNodes", suite::currentLeaderIgnoresCrashedNodes),
                new TestCase("RaftClusterTest.violationsIncludeFinalLogChecks", suite::violationsIncludeFinalLogChecks),
                new TestCase("RaftClusterTest.preVoteStopsTheDisruptiveRejoin", suite::preVoteStopsTheDisruptiveRejoin),
                new TestCase("RaftClusterTest.preVoteMinorityStillCannotCommit", suite::preVoteMinorityStillCannotCommit),
                new TestCase("RaftClusterTest.checkQuorumStepsDownACutOffLeader", suite::checkQuorumStepsDownACutOffLeader),
                new TestCase("RaftClusterTest.checkQuorumChangesNothingWhileTheLeaderKeepsAMajority", suite::checkQuorumChangesNothingWhileTheLeaderKeepsAMajority),
                new TestCase("RaftClusterTest.clientsAreNodesButNotMembers", suite::clientsAreNodesButNotMembers),
                new TestCase("RaftClusterTest.sessionsKeepAnImpatientClientsCommandsToOneExecution", suite::sessionsKeepAnImpatientClientsCommandsToOneExecution),
                new TestCase("RaftClusterTest.linearizableReadsNeverMissAnAcknowledgedWrite", suite::linearizableReadsNeverMissAnAcknowledgedWrite),
                new TestCase("RaftClusterTest.leaseReadsAreNeverStaleWithExactClocks", suite::leaseReadsAreNeverStaleWithExactClocks),
                new TestCase("RaftClusterTest.aSingleServerConfirmsReadsAlone", suite::aSingleServerConfirmsReadsAlone),
                new TestCase("RaftClusterTest.convergedComparesTheEntriesMembersKeep", suite::convergedComparesTheEntriesMembersKeep),
                new TestCase("RaftClusterTest.sparesJoinAndALeaderLeavesThroughTheLog", suite::sparesJoinAndALeaderLeavesThroughTheLog),
                new TestCase("RaftClusterTest.sparesAreValidatedServers", suite::sparesAreValidatedServers),
                new TestCase("RaftClusterTest.membershipChangesKeepEveryInvariantUnderFaults", suite::membershipChangesKeepEveryInvariantUnderFaults),
                new TestCase("RaftClusterTest.pipelinedClientsKeepEveryInvariantAndForgetBelowTheirFloors", suite::pipelinedClientsKeepEveryInvariantAndForgetBelowTheirFloors),
                new TestCase("RaftClusterTest.followerReadsAreNeverStaleUnderFaults", suite::followerReadsAreNeverStaleUnderFaults),
                new TestCase("RaftClusterTest.fifoClientsNeverReorderUnderFaults", suite::fifoClientsNeverReorderUnderFaults),
                new TestCase("RaftClusterTest.aRegisteredFifoClientKeepsItsOrderAcrossAnExpiry", suite::aRegisteredFifoClientKeepsItsOrderAcrossAnExpiry),
                new TestCase("RaftClusterTest.aPreVoteGrantedBeforeAnEchoBecomesNoVoteAfterIt", suite::aPreVoteGrantedBeforeAnEchoBecomesNoVoteAfterIt),
                new TestCase("RaftClusterTest.aFollowerThatRecoversKeepsTheLeasesPromise", suite::aFollowerThatRecoversKeepsTheLeasesPromise),
                new TestCase("RaftClusterTest.aKeepAliveOnItsWayHoldsTheFloor", suite::aKeepAliveOnItsWayHoldsTheFloor),
                new TestCase("RaftClusterTest.registeredClientsKeepEveryInvariantUnderFaultsAndABound", suite::registeredClientsKeepEveryInvariantUnderFaultsAndABound),
                new TestCase("RaftClusterTest.everyServerAppliesWhatItCommitsByTheEndOfEachTick", suite::everyServerAppliesWhatItCommitsByTheEndOfEachTick)
        );
    }

    /** n6's writes {@code x=1} to {@code x=16}. */
    private static List<String> sixteenWrites() {
        var writes = new ArrayList<String>();
        for (int write = 1; write <= 16; write++) {
            writes.add("x=" + write);
        }
        return writes;
    }

    /**
     * Five servers and client n6 on a full mesh with latency 2. Run to t=80; crash the leader then, if there is
     * one, until t=140; cut n1 and n2 off from t=160 to t=220; run to t=600. The run's metrics.
     */
    private static RunMetrics fifoRunUnderFaults(ClientPolicy policy, NetworkConditions conditions, List<String> violations) {
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), CONFIG, conditions,
                Map.of(new NodeId(6), new RaftClient(servers, sixteenWrites(), policy)));
        long events = cluster.network().runUntil(new SimTime(80), 1_000_000);
        cluster.currentLeader().ifPresent(leader -> {
            cluster.network().scheduleCrash(new SimTime(80), leader);
            cluster.network().scheduleRecover(new SimTime(140), leader);
        });
        cluster.network().schedulePartition(new SimTime(160), List.of(new NodeId(1), new NodeId(2)));
        cluster.network().scheduleHeal(new SimTime(220));
        events += cluster.network().runUntil(new SimTime(1000), 1_000_000);
        violations.addAll(cluster.violations());
        return RunMetrics.of(new ScenarioRun(cluster, events));
    }

    private void fifoClientsNeverReorderUnderFaults() {
        // ADR-0028: a FIFO client with four or eight writes in flight, under jitter 3 and loss of 0, 100, or 200 per
        // thousand, a leader crash, and a partition, seeds 1-20. Its writes never execute out of order, none runs
        // twice, the monitors (the FIFO rule included) find nothing, and every run finishes by t=1000; at t=600, 4 of 60
        // at 200 per thousand with window 4 were still working, since a lost write holds its successors until it is
        // retried. The same runs without FIFO order do reorder.
        for (int window : List.of(4, 8)) {
            var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 40, 20).withWindow(window);
            long plainRunsReordered = 0;
            for (int loss : List.of(0, 100, 200)) {
                for (long seed = 1; seed <= 20; seed++) {
                    var conditions = new NetworkConditions(seed, 3, loss);
                    var violations = new ArrayList<String>();
                    var fifo = fifoRunUnderFaults(policy.withFifo(true), conditions, violations);
                    assertEquals(List.of(), violations);
                    assertEquals(0L, fifo.get(Metric.REORDERED_WRITES).orElseThrow());
                    assertEquals(0L, fifo.get(Metric.CLIENT_DUPLICATES).orElseThrow());
                    assertEquals(16L, fifo.get(Metric.CLIENT_COMPLETED).orElseThrow());
                    var plain = fifoRunUnderFaults(policy, conditions, violations);
                    assertEquals(List.of(), violations);
                    plainRunsReordered += plain.get(Metric.REORDERED_WRITES).orElseThrow() > 0 ? 1 : 0;
                }
            }
            assertTrue(plainRunsReordered > 0);
        }
    }

    private void aRegisteredFifoClientKeepsItsOrderAcrossAnExpiry() {
        // ADR-0028 with ADR-0023: sessions expire after 60 ticks; client n6 keeps its session alive every 30 ticks
        // and registers again after an expiry. Cut off from t=60 to t=160, its session expires in most runs; it then
        // resends its outstanding writes in the order it issued them. Nothing executes out of order, across the
        // expiry too, and the monitors find nothing.
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 40, 20).withWindow(4).withFifo(true)
                .withSession(new SessionPolicy(30, SessionPolicy.AfterExpiry.REREGISTER));
        long runsWithAnExpiry = 0;
        for (long seed = 1; seed <= 20; seed++) {
            var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), CONFIG.withSessionTimeout(60),
                    new NetworkConditions(seed, 2, 50), Map.of(new NodeId(6), new RaftClient(servers, sixteenWrites(), policy)));
            cluster.network().schedulePartition(new SimTime(60), List.of(new NodeId(6)));
            cluster.network().scheduleHeal(new SimTime(160));
            long events = cluster.network().runUntil(new SimTime(700), 1_000_000);
            assertEquals(List.of(), cluster.violations());
            assertEquals(0L, RunMetrics.of(new ScenarioRun(cluster, events)).get(Metric.REORDERED_WRITES).orElseThrow());
            runsWithAnExpiry += cluster.network().trace().stream()
                    .anyMatch(event -> event instanceof TraceEvent.Observed(_, _, SessionLost _)) ? 1 : 0;
        }
        assertTrue(runsWithAnExpiry > 0);
    }

    private void currentLeaderIgnoresCrashedNodes() {
        var cluster = cluster(CONFIG, 2, NetworkConditions.FIXED);
        assertEquals(CONFIG, cluster.config()); // the timeline's window comes from it (ADR-0025)
        cluster.network().runUntil(new SimTime(100), 100_000);
        NodeId leader = cluster.currentLeader().orElseThrow();
        cluster.network().scheduleCrash(new SimTime(100), leader);
        cluster.network().runUntil(new SimTime(101), 100_000);
        // The crashed node still believes it leads, but nobody can reach it.
        assertEquals(Role.LEADER, cluster.node(leader).state().role());
        assertTrue(cluster.currentLeader().isEmpty());
        assertTrue(cluster.currentLeaderAmong(List.of(leader)).isEmpty());
    }

    private void violationsIncludeFinalLogChecks() {
        // An impossible durable state: n1 and n2 hold different term-1 entries at index 1.
        var impossible = Map.of(new NodeId(1), List.of(new LogEntry(1, "a")),
                new NodeId(2), List.of(new LogEntry(1, "b")));
        var cluster = new RaftCluster(Topology.fullMesh(5, 2), CONFIG, NetworkConditions.FIXED, impossible);
        assertEquals(List.of("logs of n1 and n2 have the same term at index 1 but different entries up to it"),
                cluster.violations());
        assertEquals(List.of(new LogEntry(1, "b")), cluster.node(new NodeId(2)).log());
        assertThrows(IllegalArgumentException.class, () -> new RaftCluster(Topology.fullMesh(5, 2), CONFIG,
                NetworkConditions.FIXED, Map.of(new NodeId(6), List.of())));
    }

    private void convergedComparesTheEntriesMembersKeep() {
        // An impossible start: n2's first entry differs, but every log has term 1 at index 2, so the
        // consistency check never repairs it. Every member ends at the same last index and term, applied.
        var first = List.of(new LogEntry(1, "a"), new LogEntry(1, "c"));
        var odd = List.of(new LogEntry(1, "b"), new LogEntry(1, "c"));
        var cluster = new RaftCluster(Topology.fullMesh(5, 2), CONFIG, NetworkConditions.FIXED, Map.of(new NodeId(1), first,
                new NodeId(2), odd, new NodeId(3), first, new NodeId(4), first, new NodeId(5), first));
        cluster.network().runUntil(new SimTime(200), 100_000);
        for (NodeId id : cluster.members()) {
            assertEquals(cluster.node(new NodeId(1)).lastIndex(), cluster.node(id).lastIndex());
            assertEquals(cluster.node(id).lastIndex(), cluster.node(id).appliedIndex());
        }
        assertFalse(cluster.converged());
        assertFalse(cluster.violations().isEmpty());
        // Without snapshots every member starts its log at 1.
        assertEquals(new java.util.TreeMap<>(Map.of(new NodeId(1), 0L, new NodeId(2), 0L, new NodeId(3), 0L,
                new NodeId(4), 0L, new NodeId(5), 0L)), cluster.snapshotIndexes());
        // With snapshots a member keeps only the entries after its own: after this run every member has compacted.
        var compacting = new RaftCluster(Topology.fullMesh(5, 2), CONFIG.withSnapshotThreshold(2), NetworkConditions.FIXED);
        compacting.network().runUntil(new SimTime(60), 100_000);
        NodeId leader = compacting.currentLeader().orElseThrow();
        for (int i = 1; i <= 5; i++) {
            compacting.network().scheduleInput(new SimTime(60 + i), leader, new ClientCommand("x=" + i));
        }
        compacting.network().runUntil(new SimTime(200), 100_000);
        // The no-op and five commands: snapshots at 2, 4, and 6 leave every log empty, yet the members agree.
        assertEquals(new java.util.TreeMap<>(Map.of(new NodeId(1), 6L, new NodeId(2), 6L, new NodeId(3), 6L,
                new NodeId(4), 6L, new NodeId(5), 6L)), compacting.snapshotIndexes());
        assertTrue(compacting.logs().values().stream().allMatch(List::isEmpty));
        assertTrue(compacting.converged());
        assertEquals(List.of(), compacting.violations());
    }

    private static RaftCluster cluster(RaftConfig config, long latency, NetworkConditions conditions) {
        return new RaftCluster(Topology.fullMesh(5, latency), config, conditions);
    }

    private void electsOneStableLeaderUnderFixedLatency() {
        // Timing assumption: latency 2 + heartbeat 8 < minimum timeout 20, no loss.
        for (long seed = 1; seed <= 10; seed++) {
            var cluster = cluster(CONFIG, 2, new NetworkConditions(seed, 0, 0));
            cluster.network().runUntil(new SimTime(400), 100_000);
            var trace = cluster.network().trace();
            assertEquals(List.of(), cluster.violations());
            var leaders = RaftInvariants.leaders(trace);
            assertEquals(1, leaders.size());
            long leaderTerm = leaders.firstKey();
            NodeId leader = leaders.firstEntry().getValue();
            // Once elected, nobody starts another election: no observed term exceeds the leader's.
            assertEquals(leaderTerm, maxObservedTerm(trace));
            assertEquals(new TreeSet<>(List.of(leader)), finalLeaders(trace));
            assertEquals(leader, cluster.currentLeader().orElseThrow());
        }
    }

    private void splitVotesOccurForSomeSeedsAndResolve() {
        // A narrow timeout window makes simultaneous candidates likely.
        var narrow = new RaftConfig(10, 11, 4);
        int splitRuns = 0;
        for (long seed = 1; seed <= 60; seed++) {
            var cluster = cluster(narrow, 1, new NetworkConditions(seed, 0, 0));
            cluster.network().runUntil(new SimTime(300), 100_000);
            var trace = cluster.network().trace();
            assertEquals(List.of(), cluster.violations());
            var leaders = RaftInvariants.leaders(trace);
            assertFalse(leaders.isEmpty());
            if (hasLeaderlessTermWithSeveralCandidates(trace, leaders)) {
                splitRuns++;
                assertTrue(leaders.lastKey() == maxObservedTerm(trace));
            }
        }
        assertTrue(splitRuns > 0);
    }

    private void safetyHoldsUnderLossJitterAndCrashes() {
        // No liveness promise here: only that the invariants hold and nothing fails.
        for (RaftConfig config : ALL) {
            for (long seed = 1; seed <= 25; seed++) {
                var cluster = cluster(config, 2, new NetworkConditions(seed, 3, 200));
                cluster.network().scheduleCrash(new SimTime(90), new NodeId((int) (seed % 5) + 1));
                cluster.network().scheduleCrash(new SimTime(150), new NodeId((int) ((seed + 2) % 5) + 1));
                cluster.network().runUntil(new SimTime(300), 100_000);
                assertFalse(cluster.network().failed());
                assertEquals(List.of(), cluster.violations());
            }
        }
    }

    private void replicatesCommandsToEveryNodeInOrder() {
        for (long seed = 1; seed <= 5; seed++) {
            var cluster = cluster(CONFIG, 2, new NetworkConditions(seed, 0, 0));
            cluster.network().runUntil(new SimTime(100), 100_000);
            NodeId leader = cluster.currentLeader().orElseThrow();
            for (int i = 1; i <= 3; i++) {
                cluster.network().scheduleInput(new SimTime(100 + i), leader, new ClientCommand("x" + i));
            }
            cluster.network().runUntil(new SimTime(200), 100_000);
            assertEquals(List.of(), cluster.violations());
            var expected = cluster.node(leader).log();
            assertEquals(List.of(RaftNode.NOOP, "x1", "x2", "x3"), commands(expected));
            for (NodeId id : cluster.members()) {
                var node = cluster.node(id);
                assertEquals(expected, node.log());
                assertEquals((long) expected.size(), node.commitIndex());
                assertEquals(commands(expected), node.appliedCommands());
            }
        }
    }

    private void recoveredFollowerCatchesUp() {
        var cluster = cluster(CONFIG, 2, NetworkConditions.FIXED);
        cluster.network().runUntil(new SimTime(100), 100_000);
        NodeId leader = cluster.currentLeader().orElseThrow();
        NodeId follower = cluster.members().stream().filter(id -> !id.equals(leader)).findFirst().orElseThrow();
        cluster.network().scheduleCrash(new SimTime(100), follower);
        cluster.network().scheduleInput(new SimTime(110), leader, new ClientCommand("a"));
        cluster.network().scheduleInput(new SimTime(120), leader, new ClientCommand("b"));
        cluster.network().scheduleRecover(new SimTime(150), follower);
        cluster.network().runUntil(new SimTime(149), 100_000);
        // Four of five members are a majority: commits continue while the follower is down.
        assertEquals((long) cluster.node(leader).log().size(), cluster.node(leader).commitIndex());
        assertEquals(List.of(RaftNode.NOOP), cluster.node(follower).appliedCommands());
        cluster.network().runUntil(new SimTime(300), 100_000);
        assertEquals(cluster.node(leader).log(), cluster.node(follower).log());
        assertEquals(List.of(RaftNode.NOOP, "a", "b"), cluster.node(follower).appliedCommands());
        assertEquals(List.of(), cluster.violations());
    }

    private void minorityLeaderCannotCommitAndIsOverwrittenAfterHealing() {
        for (long seed = 1; seed <= 10; seed++) {
            var cluster = cluster(CONFIG, 2, new NetworkConditions(seed, 0, 0));
            cluster.network().runUntil(new SimTime(100), 100_000);
            NodeId oldLeader = cluster.currentLeader().orElseThrow();
            var minority = new TreeSet<NodeId>(List.of(oldLeader));
            minority.add(cluster.members().stream().filter(id -> !id.equals(oldLeader)).findFirst().orElseThrow());
            cluster.network().schedulePartition(new SimTime(100), minority);
            cluster.network().scheduleInput(new SimTime(110), oldLeader, new ClientCommand("minority"));
            cluster.network().runUntil(new SimTime(200), 100_000);
            // The old leader appended the command but can reach only 2 of 5 members.
            var oldLog = cluster.node(oldLeader).log();
            assertEquals("minority", oldLog.get(oldLog.size() - 1).command());
            assertTrue(cluster.node(oldLeader).commitIndex() < oldLog.size());
            NodeId newLeader = cluster.currentLeader().orElseThrow();
            assertFalse(minority.contains(newLeader));
            cluster.network().scheduleInput(new SimTime(200), newLeader, new ClientCommand("majority"));
            cluster.network().scheduleHeal(new SimTime(220));
            cluster.network().runUntil(new SimTime(500), 100_000);
            assertEquals(List.of(), cluster.violations());
            var logs = cluster.logs();
            for (var log : logs.values()) {
                assertEquals(logs.firstEntry().getValue(), log);
                assertTrue(commands(log).contains("majority"));
                assertFalse(commands(log).contains("minority"));
            }
            for (TraceEvent event : cluster.network().trace()) {
                if (event instanceof TraceEvent.Observed(_, _, EntryApplied applied)) {
                    assertFalse(applied.command().equals("minority"));
                }
            }
        }
    }

    private void safetyHoldsUnderEveryFaultWithCommands() {
        // Loss, jitter, crashes, recoveries, partitions, and commands to arbitrary nodes.
        for (RaftConfig config : ALL) {
            for (long seed = 1; seed <= 25; seed++) {
                var cluster = cluster(config, 2, new NetworkConditions(seed, 3, 150));
                var network = cluster.network();
                for (int i = 0; i < 20; i++) {
                    network.scheduleInput(new SimTime(30 + 15L * i), new NodeId((int) ((seed + i) % 5) + 1),
                            new ClientCommand("s" + seed + "-c" + i));
                }
                NodeId first = new NodeId((int) (seed % 5) + 1);
                NodeId second = new NodeId((int) ((seed + 2) % 5) + 1);
                network.scheduleCrash(new SimTime(80), first);
                network.schedulePartition(new SimTime(120), List.of(second, new NodeId((int) ((seed + 3) % 5) + 1)));
                network.scheduleRecover(new SimTime(160), first);
                network.scheduleCrash(new SimTime(200), second);
                network.scheduleHeal(new SimTime(240));
                network.scheduleRecover(new SimTime(260), second);
                network.runUntil(new SimTime(450), 200_000);
                assertFalse(network.failed());
                assertEquals(List.of(), cluster.violations());
            }
        }
    }

    private void preVoteMinorityStillCannotCommit() {
        // The minority-leader split above, with PreVote. Safety holds in every seed. Liveness is
        // not promised: the three-node side needs all three votes, and granting a pre-vote does
        // not reset the voter's timer, so in seed 10 its candidates split again and again and it
        // has no leader until after the heal (an observation, recorded exactly).
        var leaderlessAt200 = new ArrayList<Long>();
        for (long seed = 1; seed <= 10; seed++) {
            var cluster = cluster(CONFIG.withPreVote(true), 2, new NetworkConditions(seed, 0, 0));
            cluster.network().runUntil(new SimTime(100), 100_000);
            NodeId oldLeader = cluster.currentLeader().orElseThrow();
            var minority = new TreeSet<NodeId>(List.of(oldLeader));
            minority.add(cluster.members().stream().filter(id -> !id.equals(oldLeader)).findFirst().orElseThrow());
            var majority = cluster.members().stream().filter(id -> !minority.contains(id)).toList();
            cluster.network().schedulePartition(new SimTime(100), minority);
            cluster.network().scheduleInput(new SimTime(110), oldLeader, new ClientCommand("minority"));
            cluster.network().runUntil(new SimTime(200), 100_000);
            assertTrue(cluster.node(oldLeader).commitIndex() < cluster.node(oldLeader).log().size());
            var newLeader = cluster.currentLeaderAmong(majority);
            if (newLeader.isPresent()) {
                cluster.network().scheduleInput(new SimTime(200), newLeader.get(), new ClientCommand("majority"));
            } else {
                leaderlessAt200.add(seed);
            }
            cluster.network().scheduleHeal(new SimTime(220));
            cluster.network().runUntil(new SimTime(500), 100_000);
            assertEquals(List.of(), cluster.violations());
            var logs = cluster.logs();
            for (var log : logs.values()) {
                assertEquals(logs.firstEntry().getValue(), log);
                assertEquals(newLeader.isPresent(), commands(log).contains("majority"));
                assertFalse(commands(log).contains("minority"));
            }
        }
        assertEquals(List.of(10L), leaderlessAt200);
    }

    private void preVoteStopsTheDisruptiveRejoin() {
        // The leader keeps three of five; the other two are cut off for 100 ticks, then rejoin.
        // Without PreVote they come back with higher terms and depose it in every seed tried;
        // with PreVote their terms never move, and the first leader is the only one.
        for (long seed = 1; seed <= 10; seed++) {
            for (RaftConfig config : BOTH) {
                var cluster = cluster(config, 2, new NetworkConditions(seed, 0, 0));
                var network = cluster.network();
                network.runUntil(new SimTime(100), 100_000);
                NodeId leader = cluster.currentLeader().orElseThrow();
                long term = cluster.node(leader).state().term();
                var cutOff = cluster.members().stream().filter(id -> !id.equals(leader)).limit(2).toList();
                network.schedulePartition(new SimTime(100), cutOff);
                network.scheduleHeal(new SimTime(200));
                network.runUntil(new SimTime(400), 100_000);
                assertEquals(List.of(), cluster.violations());
                var leaders = RaftInvariants.leaders(network.trace());
                if (config.preVote()) {
                    assertEquals(Map.of(term, leader), Map.copyOf(leaders));
                    for (NodeId id : cluster.members()) {
                        assertEquals(term, cluster.node(id).state().term());
                    }
                } else {
                    assertTrue(leaders.size() >= 2 && leaders.lastKey() > term);
                }
            }
        }
    }

    private void checkQuorumStepsDownACutOffLeader() {
        // The leader is cut off alone at t=100 and a client sends it a command every 10 ticks until
        // the heal at t=200. With CheckQuorum it steps down in its own term within two windows of
        // 20 ticks, and every later command is refused. Without PreVote it then stands for higher
        // terms on its own; with PreVote its term does not move before the heal.
        for (RaftConfig config : List.of(CONFIG.withCheckQuorum(true), CONFIG.withPreVote(true).withCheckQuorum(true))) {
            for (long seed = 1; seed <= 10; seed++) {
                var cluster = cluster(config, 2, new NetworkConditions(seed, 0, 0));
                var network = cluster.network();
                network.runUntil(new SimTime(100), 100_000);
                NodeId leader = cluster.currentLeader().orElseThrow();
                long term = cluster.node(leader).state().term();
                network.schedulePartition(new SimTime(100), List.of(leader));
                for (long at = 110; at <= 190; at += 10) {
                    network.scheduleInput(new SimTime(at), leader, new ClientCommand("c" + at));
                }
                network.runUntil(new SimTime(199), 100_000);
                long stepDown = -1;
                for (TraceEvent event : network.trace()) {
                    if (event instanceof TraceEvent.Observed(SimTime time, NodeId node, RaftState state)
                            && node.equals(leader) && time.ticks() > 100 && state.role() != Role.LEADER) {
                        assertEquals(new RaftState(term, Role.FOLLOWER, leader, null), state);
                        stepDown = time.ticks();
                        break;
                    }
                }
                assertTrue(stepDown > 100 && stepDown <= 140);
                for (TraceEvent event : network.trace()) {
                    if (event instanceof TraceEvent.Observed(SimTime time, NodeId node, EntryAppended entry)
                            && node.equals(leader) && time.ticks() > stepDown) {
                        throw new AssertionError("Accepted " + entry + " after stepping down at t=" + stepDown);
                    }
                    if (event instanceof TraceEvent.Observed(SimTime time, NodeId node, CommandRejected rejected)
                            && node.equals(leader)) {
                        assertTrue(time.ticks() > stepDown);
                    }
                }
                if (config.preVote()) {
                    assertEquals(term, cluster.node(leader).state().term());
                } else {
                    assertTrue(cluster.node(leader).state().term() > term);
                }
                network.scheduleHeal(new SimTime(200));
                network.runUntil(new SimTime(400), 100_000);
                assertEquals(List.of(), cluster.violations());
            }
        }
    }

    private void checkQuorumChangesNothingWhileTheLeaderKeepsAMajority() {
        // The rejoin scenario above: the leader keeps three of five, so every check passes and the
        // leaders and final terms are exactly those of the same run without CheckQuorum.
        for (RaftConfig config : BOTH) {
            for (long seed = 1; seed <= 10; seed++) {
                var outcomes = new ArrayList<List<Object>>();
                for (RaftConfig variant : List.of(config, config.withCheckQuorum(true))) {
                    var cluster = cluster(variant, 2, new NetworkConditions(seed, 0, 0));
                    var network = cluster.network();
                    network.runUntil(new SimTime(100), 100_000);
                    NodeId leader = cluster.currentLeader().orElseThrow();
                    network.schedulePartition(new SimTime(100),
                            cluster.members().stream().filter(id -> !id.equals(leader)).limit(2).toList());
                    network.scheduleHeal(new SimTime(200));
                    network.runUntil(new SimTime(400), 100_000);
                    assertEquals(List.of(), cluster.violations());
                    var terms = cluster.members().stream().map(id -> cluster.node(id).state().term()).toList();
                    outcomes.add(List.of(RaftInvariants.leaders(network.trace()), terms));
                }
                assertEquals(outcomes.get(0), outcomes.get(1));
            }
        }
    }

    private void clusterRejectsUnknownNodes() {
        var cluster = cluster(CONFIG, 2, NetworkConditions.FIXED);
        assertThrows(IllegalArgumentException.class, () -> cluster.node(new NodeId(6)));
        assertEquals(5, cluster.members().size());
        assertTrue(cluster.currentLeader().isEmpty());
    }

    private static List<String> commands(List<LogEntry> log) {
        var commands = new ArrayList<String>();
        log.forEach(entry -> commands.add(entry.command()));
        return commands;
    }

    private static long maxObservedTerm(List<TraceEvent> trace) {
        long max = 0;
        for (TraceEvent event : trace) {
            if (event instanceof TraceEvent.Observed(_, _, RaftState state)) {
                max = Math.max(max, state.term());
            }
        }
        return max;
    }

    /** The leader each node last reported knowing. */
    private static TreeSet<NodeId> finalLeaders(List<TraceEvent> trace) {
        var latest = new TreeMap<NodeId, NodeId>();
        for (TraceEvent event : trace) {
            if (event instanceof TraceEvent.Observed(_, NodeId node, RaftState state)) {
                latest.put(node, state.leader());
            }
        }
        return new TreeSet<>(latest.values());
    }

    private static boolean hasLeaderlessTermWithSeveralCandidates(List<TraceEvent> trace,
            TreeMap<Long, NodeId> leaders) {
        var candidatesPerTerm = new TreeMap<Long, TreeSet<NodeId>>();
        for (TraceEvent event : trace) {
            if (event instanceof TraceEvent.Observed(_, NodeId node, RaftState state)
                    && state.role() == Role.CANDIDATE) {
                candidatesPerTerm.computeIfAbsent(state.term(), term -> new TreeSet<>()).add(node);
            }
        }
        return candidatesPerTerm.entrySet().stream()
                .anyMatch(entry -> entry.getValue().size() > 1 && !leaders.containsKey(entry.getKey()));
    }

    /** Three servers and client n4 (ADR-0016), latency 2. */
    private static RaftCluster withClient(RaftConfig config, RaftClient.Mode mode, long timeout, NetworkConditions conditions) {
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3));
        var client = new RaftClient(servers, List.of("a", "b", "c"), mode, 40, timeout);
        return RaftCluster.withClients(Topology.fullMesh(4, 2), config, conditions, Map.of(new NodeId(4), client));
    }

    private void clientsAreNodesButNotMembers() {
        var cluster = withClient(CONFIG, RaftClient.Mode.EXACTLY_ONCE, 20, NetworkConditions.FIXED);
        assertEquals(List.of(new NodeId(1), new NodeId(2), new NodeId(3)), cluster.members());
        assertEquals(List.of(new NodeId(4)), List.copyOf(cluster.clients().keySet()));
        assertThrows(IllegalArgumentException.class, () -> cluster.node(new NodeId(4)));
        cluster.network().runUntil(new SimTime(200), 100_000);
        // Every command was executed once and acknowledged; majorities counted three servers.
        for (NodeId id : cluster.members()) {
            assertEquals(List.of(RaftNode.NOOP, "a", "b", "c"), cluster.node(id).appliedCommands());
        }
        assertEquals(3L, cluster.network().trace().stream()
                .filter(event -> event instanceof TraceEvent.Observed(_, _, CommandCompleted _)).count());
        assertTrue(cluster.converged());
        assertEquals(List.of(), cluster.violations());
        assertEquals(Map.of(), new RaftCluster(Topology.fullMesh(3, 2), CONFIG, NetworkConditions.FIXED).clients());
        // A client must know exactly the members, and live on a topology node.
        var partial = new RaftClient(List.of(new NodeId(1), new NodeId(2)), List.of("a"), RaftClient.Mode.EXACTLY_ONCE, 40, 20);
        assertThrows(IllegalArgumentException.class, () -> RaftCluster.withClients(Topology.fullMesh(4, 2), CONFIG,
                NetworkConditions.FIXED, Map.of(new NodeId(4), partial)));
        var full = new RaftClient(List.of(new NodeId(1), new NodeId(2), new NodeId(3)), List.of("a"),
                RaftClient.Mode.EXACTLY_ONCE, 40, 20);
        assertThrows(IllegalArgumentException.class, () -> RaftCluster.withClients(Topology.fullMesh(3, 2), CONFIG,
                NetworkConditions.FIXED, Map.of(new NodeId(4), full)));
    }

    private void sessionsKeepAnImpatientClientsCommandsToOneExecution() {
        // A one-tick timeout makes the client resend each request before any answer can arrive, so the leader
        // appends copies. Every server ignores the copies, the logs still converge, and the monitor finds nothing.
        for (RaftConfig config : ALL) {
            for (long seed = 1; seed <= 3; seed++) {
                var cluster = withClient(config, RaftClient.Mode.EXACTLY_ONCE, 1, new NetworkConditions(seed, 0, 0));
                cluster.network().runUntil(new SimTime(300), 100_000);
                for (NodeId id : cluster.members()) {
                    assertEquals(List.of(RaftNode.NOOP, "a", "b", "c"), cluster.node(id).appliedCommands());
                    assertTrue(cluster.node(id).log().size() > 4);
                    assertEquals((long) cluster.node(id).log().size(), cluster.node(id).appliedIndex());
                }
                assertTrue(cluster.converged());
                assertEquals(List.of(), cluster.violations());
                // The same impatience without sessions' help: new numbers execute the copies.
                var naive = withClient(config, RaftClient.Mode.AT_LEAST_ONCE, 1, new NetworkConditions(seed, 0, 0));
                naive.network().runUntil(new SimTime(300), 100_000);
                assertTrue(naive.node(new NodeId(1)).appliedCommands().size() > 4);
                assertEquals(List.of(), naive.violations());
            }
        }
    }

    /** Three servers, a writer on n4, and a reader on n5 that reads x four times in {@code mode} (ADR-0018). */
    private static RaftCluster withReader(RaftConfig config, ReadMode mode, NetworkConditions conditions) {
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3));
        var writer = new RaftClient(servers, List.of("x=1", "x=2", "x=3"), RaftClient.Mode.EXACTLY_ONCE, 40, 20);
        var reader = new RaftClient(servers, List.of("?x", "?x", "?x", "?x"), RaftClient.Mode.EXACTLY_ONCE, mode, 42, 20);
        return RaftCluster.withClients(Topology.fullMesh(5, 2), config, conditions,
                Map.of(new NodeId(4), writer, new NodeId(5), reader));
    }

    private void linearizableReadsNeverMissAnAcknowledgedWrite() {
        int answered = 0;
        for (RaftConfig config : ALL) {
            for (long seed = 1; seed <= 10; seed++) {
                var cluster = withReader(config, ReadMode.READ_INDEX, new NetworkConditions(seed, 1, 150));
                cluster.network().runUntil(new SimTime(400), 100_000);
                for (Reads.Outcome outcome : Reads.of(cluster.network().trace())) {
                    assertFalse(outcome.stale());
                    assertTrue(outcome.valueMatches());
                    assertEquals(new NodeId(5), outcome.client());
                    answered++;
                }
                assertEquals(List.of(), cluster.violations());
            }
        }
        // Most of the 160 reads were answered, so the check had something to judge.
        assertTrue(answered > 120);
        // Without loss every read is answered, and the writes still all run once.
        var calm = withReader(CONFIG, ReadMode.LOCAL, NetworkConditions.FIXED);
        calm.network().runUntil(new SimTime(400), 100_000);
        assertEquals(4, Reads.of(calm.network().trace()).size());
        assertEquals(List.of(RaftNode.NOOP, "x=1", "x=2", "x=3"), calm.node(new NodeId(1)).appliedCommands());
        assertEquals(List.of(), calm.violations());
    }

    private void leaseReadsAreNeverStaleWithExactClocks() {
        // ADR-0024: with exact clocks a lease ends before any other server can be elected, under loss and
        // a crash of the first leader, whichever vote rule the lease rests on.
        var configs = List.of(CONFIG.withVoteLease(true).withLeaseBound(1000), CONFIG.withVoteLease(true).withLeaseBound(1100),
                CONFIG.withPreVote(true).withLeaseBound(1100), CONFIG.withPreVote(true).withCheckQuorum(true).withLeaseBound(1100));
        int underLease = 0;
        int fallbacks = 0;
        for (RaftConfig config : configs) {
            for (long seed = 1; seed <= 10; seed++) {
                var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3));
                var writer = new RaftClient(servers, List.of("x=1", "x=2", "x=3", "x=4"), RaftClient.Mode.EXACTLY_ONCE, 40, 20);
                var reader = new RaftClient(servers, java.util.Collections.nCopies(8, "?x"), RaftClient.Mode.EXACTLY_ONCE,
                        ReadMode.LEASE, 56, 20);
                var cluster = RaftCluster.withClients(Topology.fullMesh(5, 2), config, new NetworkConditions(seed, 1, 150),
                        Map.of(new NodeId(4), writer, new NodeId(5), reader));
                cluster.network().scheduleCrash(new SimTime(60), new NodeId(1));
                cluster.network().scheduleRecover(new SimTime(160), new NodeId(1));
                cluster.network().runUntil(new SimTime(400), 100_000);
                for (Reads.Outcome outcome : Reads.of(cluster.network().trace())) {
                    assertFalse(outcome.stale());
                    assertTrue(outcome.valueMatches());
                    if (outcome.read().lease()) {
                        underLease++;
                    } else {
                        fallbacks++;
                    }
                }
                assertEquals(List.of(), cluster.violations());
            }
        }
        // Both paths were taken, so both were judged: 276 reads under a lease and 28 by ReadIndex when written.
        assertTrue(underLease > 200);
        assertTrue(fallbacks > 10);
    }

    private void aSingleServerConfirmsReadsAlone() {
        var n1 = new NodeId(1);
        var reader = new RaftClient(List.of(n1), List.of("?x"), RaftClient.Mode.EXACTLY_ONCE, ReadMode.READ_INDEX, 40, 20);
        var cluster = RaftCluster.withClients(Topology.fullMesh(2, 2), CONFIG, NetworkConditions.FIXED,
                Map.of(new NodeId(2), reader));
        cluster.network().runUntil(new SimTime(100), 100_000);
        // Its own vote and its own commit make a majority: the read is answered one round trip after it was sent.
        var outcomes = Reads.of(cluster.network().trace());
        assertEquals(1, outcomes.size());
        assertEquals(new QueryAnswered("x", null, 1, ReadMode.READ_INDEX, 40, 1), outcomes.getFirst().read());
        assertEquals(4L, outcomes.getFirst().ticks());
    }

    /** n1 to n3 are members, n4 and n5 spares, and n6 a client writing {@code writes} commands from t=40. */
    private static RaftCluster withSpares(RaftConfig config, NetworkConditions conditions, int writes) {
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        var commands = new ArrayList<String>();
        for (int write = 1; write <= writes; write++) {
            commands.add("x=" + write);
        }
        return RaftCluster.withSpares(Topology.fullMesh(6, 2), config, conditions, Map.of(new NodeId(6),
                new RaftClient(servers, commands, RaftClient.Mode.EXACTLY_ONCE, 40, 20)), List.of(new NodeId(4), new NodeId(5)));
    }

    /** Hands {@code change} to the current leader at {@code at}, or at the first tick after with one, up to 100 later. */
    private static boolean change(RaftCluster cluster, long at, java.util.function.Function<NodeId, MembershipChange> change) {
        for (long tick = at; tick < at + 100; tick++) {
            cluster.network().runUntil(new SimTime(tick), 100_000);
            var leader = cluster.currentLeader();
            if (leader.isPresent()) {
                cluster.network().scheduleInput(new SimTime(tick), leader.get(), change.apply(leader.get()));
                return true;
            }
        }
        return false;
    }

    private void sparesJoinAndALeaderLeavesThroughTheLog() {
        var n4 = new NodeId(4);
        var n5 = new NodeId(5);
        // Until a change commits, the final logs are checked against the initial members: with n3 down, the
        // entries are on two of their three logs, a majority, though on only two of the five servers.
        var reduced = withSpares(CONFIG, NetworkConditions.FIXED, 30);
        reduced.network().scheduleCrash(new SimTime(1), new NodeId(3));
        reduced.network().runUntil(new SimTime(100), 100_000);
        assertTrue(reduced.node(reduced.currentLeader().orElseThrow()).commitIndex() > 1);
        assertEquals(List.of(), reduced.violations());
        var cluster = withSpares(CONFIG, NetworkConditions.FIXED, 30);
        assertEquals(Membership.of(List.of(new NodeId(1), new NodeId(2), new NodeId(3))), cluster.bootstrap());
        assertEquals(5, cluster.members().size());
        assertEquals(Membership.EMPTY, cluster.node(n4).membership());
        cluster.network().runUntil(new SimTime(100), 100_000);
        // The spares never stand: they are followers in term 0, having heard from nobody.
        assertEquals(new RaftState(0, Role.FOLLOWER, null, null), cluster.node(n4).state());
        assertEquals(new RaftState(0, Role.FOLLOWER, null, null), cluster.node(n5).state());
        assertEquals(cluster.bootstrap(), cluster.committedMembership());
        assertTrue(change(cluster, 100, leader -> new AddServer(n4)));
        assertTrue(change(cluster, 200, leader -> new AddServer(n5)));
        cluster.network().runUntil(new SimTime(300), 100_000);
        var all = Membership.of(cluster.members());
        assertEquals(all, cluster.committedMembership());
        for (NodeId id : cluster.members()) {
            assertEquals(all, cluster.node(id).membership());
        }
        assertTrue(cluster.converged());
        assertEquals(List.of(), cluster.violations());
        // The leader removes itself; the others elect one of them, and the removed server no longer counts.
        NodeId leaving = cluster.currentLeader().orElseThrow();
        assertTrue(change(cluster, 300, leader -> new RemoveServer(leader)));
        cluster.network().runUntil(new SimTime(600), 100_000);
        assertEquals(all.without(leaving), cluster.committedMembership());
        NodeId next = cluster.currentLeader().orElseThrow();
        assertFalse(next.equals(leaving));
        assertEquals(Role.FOLLOWER, cluster.node(leaving).state().role());
        assertTrue(cluster.node(leaving).lastIndex() < cluster.node(next).lastIndex());
        assertTrue(cluster.converged());
        assertEquals(List.of(), cluster.violations());
    }

    private void sparesAreValidatedServers() {
        var three = List.of(new NodeId(1), new NodeId(2), new NodeId(3));
        assertThrows(IllegalArgumentException.class, () -> RaftCluster.withSpares(Topology.fullMesh(3, 2), CONFIG,
                NetworkConditions.FIXED, Map.of(), List.of(new NodeId(4))));
        assertThrows(IllegalArgumentException.class, () -> RaftCluster.withSpares(Topology.fullMesh(3, 2), CONFIG,
                NetworkConditions.FIXED, Map.of(), three));
        // A client knows every server, spares included.
        var membersOnly = new RaftClient(List.of(new NodeId(1), new NodeId(2)), List.of("a"), RaftClient.Mode.EXACTLY_ONCE, 40, 20);
        assertThrows(IllegalArgumentException.class, () -> RaftCluster.withSpares(Topology.fullMesh(4, 2), CONFIG,
                NetworkConditions.FIXED, Map.of(new NodeId(4), membersOnly), List.of(new NodeId(3))));
        var cluster = RaftCluster.withSpares(Topology.fullMesh(3, 2), CONFIG, NetworkConditions.FIXED, Map.of(),
                List.of(new NodeId(3)));
        assertEquals(Membership.of(List.of(new NodeId(1), new NodeId(2))), cluster.bootstrap());
        // Without spares, every server is an initial member.
        assertEquals(Membership.of(three), new RaftCluster(Topology.fullMesh(3, 2), CONFIG, NetworkConditions.FIXED).bootstrap());
    }

    private void membershipChangesKeepEveryInvariantUnderFaults() {
        // Two additions, a follower's removal, and the leader's own, under loss, jitter, and a crash, in all eight
        // configurations: the monitors must find nothing, and changes must actually happen.
        var configs = new ArrayList<RaftConfig>(ALL);
        ALL.forEach(config -> configs.add(config.withVoteLease(true)));
        long committed = 0;
        for (RaftConfig config : configs) {
            for (long seed = 1; seed <= 4; seed++) {
                var cluster = withSpares(config, new NetworkConditions(seed, 2, 50), 40);
                var n3 = new NodeId(3);
                cluster.network().scheduleCrash(new SimTime(150), n3);
                cluster.network().scheduleRecover(new SimTime(260), n3);
                change(cluster, 80, leader -> new AddServer(new NodeId(4)));
                change(cluster, 200, leader -> new AddServer(new NodeId(5)));
                change(cluster, 340, leader -> new RemoveServer(leader.equals(new NodeId(2)) ? new NodeId(1) : new NodeId(2)));
                change(cluster, 460, RemoveServer::new);
                cluster.network().runUntil(new SimTime(800), 1_000_000);
                assertEquals(List.of(), cluster.violations());
                committed += cluster.network().trace().stream()
                        .filter(event -> event instanceof TraceEvent.Observed(_, _, MembershipChangeCommitted _)).count();
            }
        }
        // Every one of the 32 runs commits all four changes.
        assertEquals(128L, committed);
    }

    private void pipelinedClientsKeepEveryInvariantAndForgetBelowTheirFloors() {
        // Two exactly-once clients, each with four operations in flight: twenty writes and four reads apiece, under
        // jitter, loss, and a follower's crash, with snapshots, in the four configurations. The monitors must find
        // nothing, every operation must complete, and the snapshots must keep sessions below twenty numbers.
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        for (RaftConfig config : ALL) {
            for (long seed = 1; seed <= 4; seed++) {
                var clients = new java.util.TreeMap<NodeId, RaftClient>();
                for (int number : List.of(6, 7)) {
                    var operations = new ArrayList<String>();
                    for (int write = 1; write <= 20; write++) {
                        operations.add("x" + number + "=" + write);
                        if (write % 5 == 0) {
                            operations.add("?x" + number);
                        }
                    }
                    clients.put(new NodeId(number), new RaftClient(servers, operations,
                            ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 40, 20).withWindow(4)));
                }
                var cluster = RaftCluster.withClients(Topology.fullMesh(7, 2), config.withSnapshotThreshold(8),
                        new NetworkConditions(seed, 2, 50), clients);
                cluster.network().scheduleCrash(new SimTime(100), new NodeId(3));
                cluster.network().scheduleRecover(new SimTime(200), new NodeId(3));
                cluster.network().runUntil(new SimTime(800), 1_000_000);
                assertEquals(List.of(), cluster.violations());
                long completed = cluster.network().trace().stream().filter(event -> event instanceof TraceEvent.Observed(
                        _, _, CommandCompleted _)).count();
                long answered = cluster.network().trace().stream().filter(event -> event instanceof TraceEvent.Observed(
                        _, _, QueryAnswered _)).count();
                assertEquals(40L, completed);
                assertEquals(8L, answered);
                for (NodeId id : servers) {
                    var snapshot = cluster.node(id).snapshot().orElseThrow();
                    assertFalse(snapshot.floors().isEmpty());
                    snapshot.sessions().values().forEach(kept -> assertTrue(kept.size() < 20));
                }
            }
        }
    }

    private void followerReadsAreNeverStaleUnderFaults() {
        // A writer and three readers at followers (homes n2 to n4), each reader with four reads in flight, under
        // jitter, loss, and the crash of a home server, in the four configurations. The monitor checks every read
        // against the writes acknowledged before it; reads must be answered, and followers must have served some.
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        long servedByFollowers = 0;
        for (RaftConfig config : ALL) {
            for (long seed = 1; seed <= 4; seed++) {
                var clients = new java.util.TreeMap<NodeId, RaftClient>();
                var writes = new ArrayList<String>();
                for (int write = 1; write <= 12; write++) {
                    writes.add("x=" + write);
                }
                clients.put(new NodeId(6), new RaftClient(servers, writes, ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 40, 20)));
                for (int reader = 0; reader < 3; reader++) {
                    clients.put(new NodeId(7 + reader), new RaftClient(servers, java.util.Collections.nCopies(12, "?x"),
                            ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 45, 20).readingAt(servers.get(1 + reader))
                                    .withWindow(4)));
                }
                var cluster = RaftCluster.withClients(Topology.fullMesh(9, 2), config, new NetworkConditions(seed, 2, 50),
                        clients);
                cluster.network().scheduleCrash(new SimTime(80), new NodeId(3));
                cluster.network().scheduleRecover(new SimTime(160), new NodeId(3));
                cluster.network().runUntil(new SimTime(700), 1_000_000);
                assertEquals(List.of(), cluster.violations());
                long answered = cluster.network().trace().stream().filter(event -> event instanceof TraceEvent.Observed(
                        _, _, QueryAnswered _)).count();
                assertEquals(36L, answered);
                servedByFollowers += cluster.network().trace().stream().filter(event -> event instanceof TraceEvent.Sent(
                        _, var message) && message.body() instanceof RaftMessage.ReadIndexReply reply && reply.granted())
                        .count();
            }
        }
        assertTrue(servedByFollowers > 100);
    }

    /**
     * Five servers, latency 2, timeouts 20-40, heartbeat 8, and a lease bound of 1100 (a lease of 18
     * ticks); a writer n6 and a lease reader n7, exactly-once with a retry timeout of 20. The reader
     * learns the leader with a read handed to it at t=45.
     */
    private static RaftCluster leaseCluster(RaftConfig config, long seed) {
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 20);
        var clients = new TreeMap<NodeId, RaftClient>();
        clients.put(new NodeId(6), new RaftClient(servers, List.of(), policy));
        clients.put(new NodeId(7), new RaftClient(servers, List.of(), policy.withReads(ReadMode.LEASE)));
        var cluster = RaftCluster.withClients(Topology.fullMesh(7, 2), config.withLeaseBound(1100),
                new NetworkConditions(seed, 0, 0), clients);
        cluster.network().scheduleInput(new SimTime(45), new NodeId(7), new ClientCommand("?x"));
        return cluster;
    }

    /** Whether a message on {@code route} (such as {@code n3->n1}) printing {@code body} was sent at {@code tick}. */
    private static boolean sentAt(RaftCluster cluster, long tick, String route, String body) {
        return cluster.network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Sent sent
                && sent.time().ticks() == tick && TraceFormat.line(event).endsWith(" " + route + " " + body));
    }

    private void aPreVoteGrantedBeforeAnEchoBecomesNoVoteAfterIt() {
        // ADR-0024 (corrected in v1.18), found by the v1.18 plan audit. PreVote alone, seed 1: n4 leads
        // term 1. From t=60 n1, n5, and the writer are cut off from n4, n2, n3, and the reader; from
        // t=250 n3 joins n1's side, and it switches sides every tick at t=280-283. n1 asks for pre-votes
        // at t=277, and n3 grants at t=279. n4's round 32 starts at t=278 and reaches n3 at t=280; n2
        // and n3 echo it, which gives n4 a lease to t=296 (18 ticks). n1 asks for votes at t=281.
        // Before the correction n3 granted at t=283, n1 led term 2 at t=285, x=2 (handed at t=284) was
        // acknowledged, and n4 answered the read handed at t=293 under its lease: stale. Now n3, which
        // heard from n4 at t=280, refuses; n1 wins no majority, the read misses no acknowledged write,
        // and the next leader, n5, leads term 3 only at t=312.
        var cluster = leaseCluster(CONFIG.withPreVote(true), 1);
        var network = cluster.network();
        var n4side = List.of(new NodeId(2), new NodeId(4), new NodeId(7));
        var withN3 = List.of(new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(7));
        network.schedulePartition(new SimTime(60), withN3);
        network.schedulePartition(new SimTime(250), n4side);
        network.schedulePartition(new SimTime(280), withN3);
        network.schedulePartition(new SimTime(281), n4side);
        network.schedulePartition(new SimTime(282), withN3);
        network.schedulePartition(new SimTime(283), n4side);
        network.scheduleInput(new SimTime(284), new NodeId(6), new ClientCommand("x=2"));
        network.scheduleInput(new SimTime(293), new NodeId(7), new ClientCommand("?x"));
        network.runUntil(new SimTime(330), 100_000);
        assertTrue(sentAt(cluster, 279, "n3->n1", "PreVoteReply[term=2, granted=true]"));
        assertTrue(sentAt(cluster, 280, "n3->n4", "AppendReply[term=1, success=true, matchIndex=1, probe=32]"));
        assertTrue(sentAt(cluster, 283, "n3->n1", "VoteReply[term=1, granted=false]"));
        assertTrue(sentAt(cluster, 295, "n4->n7",
                "QueryReply[sequence=3, answered=true, value=null, index=1, leaderHint=n4, lease=true]"));
        assertEquals(Map.of(1L, new NodeId(4), 3L, new NodeId(5)), RaftInvariants.leaders(network.trace()));
        assertEquals(List.of(), cluster.violations());
    }

    private void aFollowerThatRecoversKeepsTheLeasesPromise() {
        // ADR-0024 (corrected in v1.18), found by the v1.18 plan audit. Vote lease, seed 2: n2 leads
        // term 1. From t=60 n1, n5, and the writer are cut off. n2's round 15 starts at t=142; n3 and
        // n4 echo it at t=144, which gives n2 a lease to t=160. n4 crashes at t=145 and recovers at
        // t=146; from t=147 it is on n1's side, where n1's RequestVote of term 5, sent at t=145,
        // reaches it. Before the correction a recovered server had no leader contact: n4 granted, n1
        // led term 5 at t=149, x=2 (handed at t=148) was acknowledged at t=156, and n2 answered the
        // read handed at t=157 under its lease at t=159: stale. Now n4 counts its restart at t=146 as
        // contact and refuses; n1 wins no majority, the read misses no acknowledged write, and n5
        // leads term 6 only at t=172.
        var cluster = leaseCluster(CONFIG.withVoteLease(true), 2);
        var network = cluster.network();
        network.schedulePartition(new SimTime(60), List.of(new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(7)));
        network.scheduleCrash(new SimTime(145), new NodeId(4));
        network.scheduleRecover(new SimTime(146), new NodeId(4));
        network.schedulePartition(new SimTime(147), List.of(new NodeId(2), new NodeId(3), new NodeId(7)));
        network.scheduleInput(new SimTime(148), new NodeId(6), new ClientCommand("x=2"));
        network.scheduleInput(new SimTime(157), new NodeId(7), new ClientCommand("?x"));
        network.runUntil(new SimTime(200), 100_000);
        assertTrue(sentAt(cluster, 144, "n4->n2", "AppendReply[term=1, success=true, matchIndex=1, probe=15]"));
        assertTrue(sentAt(cluster, 147, "n4->n1", "VoteReply[term=1, granted=false]"));
        assertTrue(sentAt(cluster, 159, "n2->n7",
                "QueryReply[sequence=3, answered=true, value=null, index=1, leaderHint=n2, lease=true]"));
        assertEquals(Map.of(1L, new NodeId(2), 6L, new NodeId(5)), RaftInvariants.leaders(network.trace()));
        assertEquals(List.of(), cluster.violations());
    }

    private void aKeepAliveOnItsWayHoldsTheFloor() {
        // ADR-0022 and ADR-0023 (corrected before v1.19), found by the v1.19 planner. Seed 42, latency 2,
        // jitter 4, a session timeout of 100. Client n6, a window of 2, registers at t=40 (session 2, opened
        // at t=55) and keeps alive every 10 ticks. Its keep-alive n6#2 leaves at t=65 for n1, the leader;
        // x=0, handed over at t=66, leaves as n6#3. The jitter draws give the keep-alive 3 extra ticks and
        // x=0 none: x=0 arrives at t=68 and is appended at index 3, the keep-alive at t=70, at index 4.
        // Before the correction x=0 carried floor 3 (the lowest unanswered write), so applying index 3
        // forgot number 2, and every server ignored the keep-alive at index 4 as a duplicate it had never
        // executed. Now the keep-alive's number holds the floor until it is answered: x=0 carries floor 2,
        // and the keep-alive runs.
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 40, 20).withWindow(2)
                .withSession(new SessionPolicy(10, SessionPolicy.AfterExpiry.STOP));
        var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), CONFIG.withSessionTimeout(100),
                new NetworkConditions(42, 4, 0), Map.of(new NodeId(6), new RaftClient(servers, List.of(), policy)));
        cluster.network().scheduleInput(new SimTime(66), new NodeId(6), new ClientCommand("x=0"));
        cluster.network().runUntil(new SimTime(120), 100_000);
        assertTrue(sentAt(cluster, 65, "n6->n1", "ClientRequest[sequence=2, command=keepalive, session=2]"));
        assertTrue(sentAt(cluster, 66, "n6->n1", "ClientRequest[sequence=3, command=x=0, session=2, floor=2]"));
        var appliedAtN1 = cluster.network().trace().stream()
                .filter(event -> event instanceof TraceEvent.Observed(_, NodeId node, EntryApplied applied)
                        && node.equals(new NodeId(1)) && applied.index() >= 3 && applied.index() <= 4)
                .map(event -> ((EntryApplied) ((TraceEvent.Observed) event).observation()).toString()).toList();
        assertEquals(List.of(
                "EntryApplied[index=3, term=1, command=x=0, request=n6#3, session=2, floor=2, duplicate=false, time=68]",
                "EntryApplied[index=4, term=1, command=keepalive, request=n6#2, session=2, duplicate=false, time=70]"),
                appliedAtN1);
        assertEquals(List.of(), cluster.violations());
    }

    private void registeredClientsKeepEveryInvariantUnderFaultsAndABound() {
        // ADR-0030, a property check: five servers and six registered clients, n6 to n11 (client i is n(6+i)): four
        // writes each from t=30+15i, a retry timeout of 15, a keep-alive every 12 ticks for even i and none for odd,
        // stopping for i divisible by 3 and registering again otherwise, retried session requests for all but n11,
        // which keeps ADR-0023's rules; a window of 3 with FIFO order, or of 1. The leader at t=70 crashes until
        // t=130; n1, n2, and n7 are cut off from t=150 to t=210; late=8 is handed to n8 at t=160 and late=9 to n9 at
        // t=230. Over the four base configurations, snapshots or none, a bound of 3 or none, a timeout of 40 or none,
        // and 100 per thousand loss or none (jitter 2): every invariant holds, and no server ever has more sessions
        // open than the bound. Copies, evictions, retried keep-alives, and installed snapshots all occur somewhere.
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        long copies = 0;
        long evictions = 0;
        long retries = 0;
        long installs = 0;
        for (RaftConfig base : List.of(CONFIG, CONFIG.withPreVote(true), CONFIG.withCheckQuorum(true),
                CONFIG.withVoteLease(true))) {
            for (int snapshot : List.of(0, 4)) {
                for (int bound : List.of(0, 3)) {
                    for (long expiry : List.of(0L, 40L)) {
                        for (int loss : List.of(0, 100)) {
                            for (long seed = 1; seed <= 2; seed++) {
                                for (boolean fifo : List.of(false, true)) {
                                    var config = base.withSnapshotThreshold(snapshot).withMaxSessions(bound)
                                            .withSessionTimeout(expiry);
                                    var clients = new TreeMap<NodeId, RaftClient>();
                                    for (int i = 0; i < 6; i++) {
                                        NodeId id = new NodeId(6 + i);
                                        var writes = new ArrayList<String>();
                                        for (int write = 1; write <= 4; write++) {
                                            writes.add("k" + id.number() + "=" + write);
                                        }
                                        var policy = ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 30 + 15L * i, 15)
                                                .withWindow(fifo ? 3 : 1).withFifo(fifo)
                                                .withSession(new SessionPolicy(i % 2 == 0 ? 12 : 0, i % 3 == 0
                                                        ? SessionPolicy.AfterExpiry.STOP : SessionPolicy.AfterExpiry.REREGISTER,
                                                        i != 5));
                                        clients.put(id, new RaftClient(servers, writes, policy));
                                    }
                                    var cluster = RaftCluster.withClients(Topology.fullMesh(11, 2), config,
                                            new NetworkConditions(seed, 2, loss), clients);
                                    var network = cluster.network();
                                    network.runUntil(new SimTime(70), 2_000_000);
                                    cluster.currentLeader().ifPresent(leader -> {
                                        network.scheduleCrash(new SimTime(70), leader);
                                        network.scheduleRecover(new SimTime(130), leader);
                                    });
                                    network.schedulePartition(new SimTime(150),
                                            List.of(new NodeId(1), new NodeId(2), new NodeId(7)));
                                    network.scheduleHeal(new SimTime(210));
                                    network.scheduleInput(new SimTime(160), new NodeId(8), new ClientCommand("late=8"));
                                    network.scheduleInput(new SimTime(230), new NodeId(9), new ClientCommand("late=9"));
                                    network.runUntil(new SimTime(500), 2_000_000);
                                    String run = config + " seed=" + seed + " loss=" + loss + " fifo=" + fifo;
                                    if (!cluster.violations().isEmpty()) {
                                        throw new AssertionError(run + ": " + cluster.violations());
                                    }
                                    var metrics = RunMetrics.of(new ScenarioRun(cluster, 0));
                                    long peak = metrics.get(Metric.SESSIONS_PEAK).orElseThrow();
                                    if (bound > 0 && peak > bound) {
                                        throw new AssertionError(run + ": " + peak + " sessions open at once");
                                    }
                                    copies += metrics.get(Metric.DUPLICATE_REGISTRATIONS).orElseThrow();
                                    evictions += metrics.get(Metric.SESSIONS_EVICTED).orElseThrow();
                                    retries += metrics.get(Metric.KEEPALIVE_RETRIES).orElseThrow();
                                    installs += metrics.get(Metric.SNAPSHOTS_INSTALLED).orElseThrow();
                                }
                            }
                        }
                    }
                }
            }
        }
        assertTrue(copies > 0 && evictions > 0 && retries > 0 && installs > 0);
    }

    /**
     * ADR-0031 rests on this coupling: a server applies what it commits in the same handler, so a leader's
     * {@code EntryApplied} of an entry of its term is its commit of that entry, and the timeline's {@code committing}
     * series may read commits from applies. A writer handed {@code x=i} every 10 ticks, at 300 per mille, seeds 1
     * to 3, in all four configurations, and once more with a snapshot threshold of 8 and the leader of t=149
     * crashed at t=150 and recovered at t=200: at the end of every tick every up server has applied exactly its
     * commit index. A later change that defers applying fails here before the timeline measures the wrong thing.
     */
    private void everyServerAppliesWhatItCommitsByTheEndOfEachTick() {
        var servers = List.of(new NodeId(1), new NodeId(2), new NodeId(3), new NodeId(4), new NodeId(5));
        var configs = new ArrayList<>(ALL);
        configs.add(CONFIG.withSnapshotThreshold(8));
        for (RaftConfig config : configs) {
            boolean faults = config.snapshotThreshold() > 0;
            for (long seed = 1; seed <= 3; seed++) {
                var client = new RaftClient(servers, List.of(),
                        ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, 1, 40).withWindow(39));
                var cluster = RaftCluster.withClients(Topology.fullMesh(6, 2), config, new NetworkConditions(seed, 0, 300),
                        Map.of(new NodeId(6), client));
                var network = cluster.network();
                for (int write = 1; write <= 39; write++) {
                    network.scheduleInput(new SimTime(10L * write), new NodeId(6), new ClientCommand("x=" + write));
                }
                NodeId crashed = null;
                for (long tick = 1; tick <= 400; tick++) {
                    network.runUntil(new SimTime(tick), 1_000_000);
                    if (faults && tick == 149) {
                        crashed = cluster.currentLeader().orElse(new NodeId(1));
                        network.scheduleCrash(new SimTime(150), crashed);
                    }
                    if (faults && tick == 199) {
                        network.scheduleRecover(new SimTime(200), crashed);
                    }
                    for (NodeId server : servers) {
                        if (!network.isCrashed(server)) {
                            RaftNode node = cluster.node(server);
                            assertEquals(node.commitIndex(), node.appliedIndex());
                        }
                    }
                }
                assertEquals(List.of(), cluster.violations());
            }
        }
    }
}
