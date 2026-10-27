package chronos.app;

import chronos.consensus.AddServer;
import chronos.consensus.JointChange;
import chronos.consensus.Membership;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.RaftState;
import chronos.consensus.RemoveServer;
import chronos.consensus.Role;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import java.util.List;
import java.util.Map;
import java.util.stream.Stream;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** The membership demo (ADR-0021): a spare added, a follower removed, and a leader removing itself. */
public final class MembershipScenarioTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N5 = new NodeId(5);
    private static final RaftConfig LEASED = RaftScenario.CONFIG.withVoteLease(true);

    public static List<TestCase> cases() {
        var suite = new MembershipScenarioTest();
        return List.of(
                new TestCase("MembershipScenarioTest.aSpareIsCaughtUpAndAdded", suite::aSpareIsCaughtUpAndAdded),
                new TestCase("MembershipScenarioTest.aRemovedServerDisruptsUnlessTheLeaseOrPreVoteStopsIt", suite::aRemovedServerDisruptsUnlessTheLeaseOrPreVoteStopsIt),
                new TestCase("MembershipScenarioTest.theLeaderRemovesItselfAndNeverStandsAgain", suite::theLeaderRemovesItselfAndNeverStandsAgain),
                new TestCase("MembershipScenarioTest.everyVariantOverSeedsAndConfigurations", suite::everyVariantOverSeedsAndConfigurations),
                new TestCase("MembershipScenarioTest.runsOnOtherClusterSizesAndParsesItsVariants", suite::runsOnOtherClusterSizesAndParsesItsVariants),
                new TestCase("MembershipScenarioTest.changesListRefusalsAndAborts", suite::changesListRefusalsAndAborts),
                new TestCase("MembershipScenarioTest.aSpareCaughtUpAheadIsAddedInOneRoundTrip", suite::aSpareCaughtUpAheadIsAddedInOneRoundTrip),
                new TestCase("MembershipScenarioTest.twoServersAreReplacedInFourStepsOrOneJointChange", suite::twoServersAreReplacedInFourStepsOrOneJointChange),
                new TestCase("MembershipScenarioTest.changesGoAgainAndToTheLeaderOfTheMoment", suite::changesGoAgainAndToTheLeaderOfTheMoment)
        );
    }

    private static List<Long> membershipMetrics(MembershipScenario.Run run) {
        var metrics = RunMetrics.of(new ScenarioRun(run.cluster(), run.events()));
        return Stream.of(Metric.MEMBERSHIP_CHANGES, Metric.MEMBERSHIP_COMMITTED, Metric.MEMBERSHIP_ABORTED,
                Metric.MEMBERSHIP_TICKS, Metric.ACCEPTED, Metric.APPLIED).map(metric -> metrics.get(metric).orElseThrow())
                .toList();
    }

    /** Roles {@code node} was observed in from {@code from} on. */
    private static List<Role> rolesOf(RaftCluster cluster, NodeId node, long from) {
        return cluster.network().trace().stream()
                .filter(event -> event.time().ticks() >= from
                        && event instanceof TraceEvent.Observed(_, NodeId at, RaftState _) && at.equals(node))
                .map(event -> ((RaftState) ((TraceEvent.Observed) event).observation()).role()).toList();
    }

    private void aSpareIsCaughtUpAndAdded() {
        var run = MembershipScenario.run(MembershipScenario.Variant.ADD, RaftScenario.CONFIG, NetworkConditions.FIXED);
        var cluster = run.cluster();
        assertEquals(N1, run.leader());
        assertEquals(new AddServer(N5), run.change());
        assertEquals(new SimTime(60), run.at());
        assertEquals(Membership.of(List.of(N1, N2, new NodeId(3), new NodeId(4))), cluster.bootstrap());
        // n5 stood for nothing before it was a member, and follows from then on.
        assertEquals(List.of(Role.FOLLOWER), rolesOf(cluster, N5, 0).stream().distinct().toList());
        assertEquals(Membership.of(cluster.members()), cluster.committedMembership());
        assertEquals(Membership.of(cluster.members()), cluster.node(N5).membership());
        assertEquals(cluster.node(N1).log(), cluster.node(N5).log());
        assertTrue(cluster.converged());
        assertEquals(List.of(), cluster.violations());
        // One change, committed 8 ticks after it started; the configuration entry is not a client command.
        assertEquals(List.of(1L, 1L, 0L, 8L, 30L, 30L), membershipMetrics(run));
    }

    private void aRemovedServerDisruptsUnlessTheLeaseOrPreVoteStopsIt() {
        // n2 is removed before it receives the new configuration, so it keeps standing, in ever higher terms.
        var plain = MembershipScenario.render(MembershipScenario.Variant.REMOVE, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals("# membership variant=remove request=remove-n2@60 changes=n1:remove-n2@60:committed@64"
                + " membership=n1,n3,n4,n5 unavailable=92 final-term=10 writes=24/30"
                + " leaders=term1:n1,term3:n4,term5:n1,term7:n3,term9:n5 converged=no invariants=ok", plain.getLast());
        // The lease keeps its terms from reaching the members; PreVote keeps it from raising its term at all.
        assertEquals("# membership variant=remove request=remove-n2@60 changes=n1:remove-n2@60:committed@64"
                + " membership=n1,n3,n4,n5 unavailable=0 final-term=10 writes=30/30 leaders=term1:n1 converged=yes"
                + " invariants=ok", MembershipScenario.render(MembershipScenario.Variant.REMOVE, LEASED,
                        NetworkConditions.FIXED).getLast());
        assertEquals("# membership variant=remove request=remove-n2@60 changes=n1:remove-n2@60:committed@64"
                + " membership=n1,n3,n4,n5 unavailable=0 final-term=1 writes=30/30 leaders=term1:n1 converged=yes"
                + " invariants=ok", MembershipScenario.render(MembershipScenario.Variant.REMOVE,
                        RaftScenario.CONFIG.withPreVote(true), NetworkConditions.FIXED).getLast());
        assertTrue(plain.getFirst().contains("scenario=raft-membership-remove "));
        assertTrue(MembershipScenario.render(MembershipScenario.Variant.REMOVE, LEASED, NetworkConditions.FIXED).getFirst()
                .contains("scenario=raft-membership-remove-leasevote "));
        // The removed server's log stops where it was cut off: it never learns that it was removed.
        var run = MembershipScenario.run(MembershipScenario.Variant.REMOVE, LEASED, NetworkConditions.FIXED);
        assertEquals(new RemoveServer(N2), run.change());
        assertEquals(3, run.cluster().node(N2).log().size());
        assertTrue(run.cluster().node(N2).membership().contains(N2));
    }

    private void theLeaderRemovesItselfAndNeverStandsAgain() {
        var run = MembershipScenario.run(MembershipScenario.Variant.REMOVE_LEADER, RaftScenario.CONFIG,
                NetworkConditions.FIXED);
        var cluster = run.cluster();
        assertEquals(new RemoveServer(N1), run.change());
        // From its removal's commit at t=64, n1 only follows.
        assertEquals(List.of(Role.FOLLOWER), rolesOf(cluster, N1, 64));
        assertEquals(Membership.of(List.of(N2, new NodeId(3), new NodeId(4), N5)), cluster.committedMembership());
        assertEquals(new NodeId(4), cluster.currentLeader().orElseThrow());
        assertTrue(cluster.converged());
        // x=3 is accepted twice: at index 5 just before n1 steps down, and at index 7 when the client retries it
        // with n4, which ignores it as a duplicate.
        assertEquals(List.of(1L, 1L, 0L, 4L, 31L, 31L), membershipMetrics(run));
        assertEquals("# membership variant=remove-leader request=remove-n1@60 changes=n1:remove-n1@60:committed@64"
                + " membership=n2,n3,n4,n5 unavailable=28 final-term=2 writes=30/30 leaders=term1:n1,term2:n4"
                + " converged=yes invariants=ok", MembershipScenario.render(MembershipScenario.Variant.REMOVE_LEADER,
                        RaftScenario.CONFIG, NetworkConditions.FIXED).getLast());
    }

    private void everyVariantOverSeedsAndConfigurations() {
        // Safety in every configuration under jitter and loss; liveness is not claimed, so no counts here.
        var configs = new java.util.ArrayList<RaftConfig>();
        for (RaftConfig config : ScenarioCatalog.CONFIGS) {
            configs.add(config);
            configs.add(config.withSnapshotThreshold(4));
        }
        for (MembershipScenario.Variant variant : MembershipScenario.Variant.values()) {
            for (RaftConfig config : configs) {
                for (long seed = 1; seed <= 3; seed++) {
                    var run = MembershipScenario.run(variant, config, new NetworkConditions(seed, 2, 100));
                    assertEquals(List.of(), run.cluster().violations());
                }
            }
        }
    }

    private void runsOnOtherClusterSizesAndParsesItsVariants() {
        var timing = new RaftConfig(30, 50, 12);
        for (MembershipScenario.Variant variant : MembershipScenario.Variant.values()) {
            for (int nodes : new int[] {3, 7}) {
                var run = MembershipScenario.run(variant, nodes, 3, timing, NetworkConditions.FIXED);
                assertEquals(nodes, run.cluster().members().size());
                assertEquals(List.of(), run.cluster().violations());
                long changes = switch (variant) {
                    case REPLACE -> 2L * ((nodes - 1) / 2);
                    default -> 1L;
                };
                assertEquals(changes, (long) membershipMetrics(run).get(1));
            }
            assertThrows(IllegalArgumentException.class,
                    () -> MembershipScenario.run(variant, 2, 3, timing, NetworkConditions.FIXED));
            assertEquals(variant, MembershipScenario.Variant.parse(variant.label()));
        }
        assertEquals("remove-leader", MembershipScenario.Variant.REMOVE_LEADER.label());
        assertThrows(IllegalArgumentException.class, () -> MembershipScenario.Variant.parse("swap"));
        assertEquals("add-n4", MembershipScenario.label(new AddServer(new NodeId(4))));
        assertEquals("remove-n2", MembershipScenario.label(new RemoveServer(N2)));
    }

    private void changesListRefusalsAndAborts() {
        // n3 is a spare that is down: a follower refuses to add it, and the leader's attempt times out.
        var cluster = RaftCluster.withSpares(Topology.fullMesh(3, 2), RaftScenario.CONFIG, NetworkConditions.FIXED,
                Map.of(), List.of(new NodeId(3)));
        cluster.network().runUntil(new SimTime(100), 100_000);
        NodeId leader = cluster.currentLeader().orElseThrow();
        NodeId follower = leader.equals(N1) ? N2 : N1;
        cluster.network().scheduleCrash(new SimTime(100), new NodeId(3));
        cluster.network().scheduleInput(new SimTime(100), follower, new AddServer(new NodeId(3)));
        cluster.network().scheduleInput(new SimTime(101), leader, new AddServer(new NodeId(3)));
        assertEquals("none", MembershipScenario.changes(cluster));
        cluster.network().runUntil(new SimTime(150), 100_000);
        assertEquals(follower + ":add-n3:rejected-not-leader@100," + leader + ":add-n3@101:aborted-timeout@121",
                MembershipScenario.changes(cluster));
        // The metrics count the start and the abort; a refusal is no change.
        var metrics = RunMetrics.of(new ScenarioRun(cluster, 0));
        assertEquals(List.of(1L, 0L, 1L, 0L), Stream.of(Metric.MEMBERSHIP_CHANGES, Metric.MEMBERSHIP_COMMITTED,
                Metric.MEMBERSHIP_ABORTED, Metric.MEMBERSHIP_TICKS).map(metric -> metrics.get(metric).orElseThrow()).toList());
        // A change still open when the run ends shows only its start.
        cluster.network().scheduleRecover(new SimTime(150), new NodeId(3));
        cluster.network().scheduleInput(new SimTime(151), leader, new AddServer(new NodeId(3)));
        cluster.network().runUntil(new SimTime(151), 100_000);
        assertTrue(MembershipScenario.changes(cluster).endsWith("," + leader + ":add-n3@151"));
    }

    private void aSpareCaughtUpAheadIsAddedInOneRoundTrip() {
        // n5 is caught up from t=60. Asked at t=160, n1 finds it holding every entry (the write handed over at
        // t=160 reaches n1 at t=162), so the configuration entry goes out at once and commits 2L = 4 ticks later.
        var run = MembershipScenario.run(MembershipScenario.Variant.ADD_AHEAD, RaftScenario.CONFIG, NetworkConditions.FIXED);
        assertEquals(new SimTime(160), run.at());
        assertEquals(List.of(1L, 1L, 0L, 4L, 30L, 30L), membershipMetrics(run));
        assertEquals("# membership variant=add-ahead request=add-n5@160 ahead=n1:n5@60 changes=n1:add-n5@160:committed@164"
                + " membership=n1,n2,n3,n4,n5 unavailable=0 final-term=1 writes=30/30 leaders=term1:n1 converged=yes"
                + " invariants=ok", MembershipScenario.render(MembershipScenario.Variant.ADD_AHEAD, RaftScenario.CONFIG,
                        NetworkConditions.FIXED).getLast());
    }

    private void twoServersAreReplacedInFourStepsOrOneJointChange() {
        // n1 leads at t=60 and keeps its place; n2 and n3 are replaced by the spares n4 and n5. Step by step: each
        // addition takes 4L = 8 ticks (catch-up and commit) and each removal 2L = 4, handed over on the tick the
        // step before commits: 24 ticks. Jointly: one round catches both up (t=64), C_old,new commits at t=68 and
        // C_new at t=72: 6L = 12 ticks. Each removed server is shut down the tick after its removal commits.
        var steps = MembershipScenario.run(MembershipScenario.Variant.REPLACE, RaftScenario.CONFIG, NetworkConditions.FIXED);
        var joint = MembershipScenario.run(MembershipScenario.Variant.REPLACE_JOINT, RaftScenario.CONFIG,
                NetworkConditions.FIXED);
        assertEquals(List.of(4L, 4L, 0L, 24L, 30L, 30L), membershipMetrics(steps));
        assertEquals(List.of(1L, 1L, 0L, 12L, 30L, 30L), membershipMetrics(joint));
        assertEquals("# membership variant=replace request=add-n4@60 changes=n1:add-n4@60:committed@68,"
                + "n1:add-n5@68:committed@76,n1:remove-n2@76:committed@80,n1:remove-n3@80:committed@84 stopped=n2@81,n3@85"
                + " membership=n1,n4,n5 unavailable=0 final-term=1 writes=30/30 leaders=term1:n1 converged=yes invariants=ok",
                MembershipScenario.render(MembershipScenario.Variant.REPLACE, RaftScenario.CONFIG, NetworkConditions.FIXED)
                        .getLast());
        assertEquals("# membership variant=replace-joint request=joint-n1+n4+n5@60 changes=n1:joint-n1+n4+n5@60:committed@72"
                + " stopped=n2@73,n3@73 membership=n1,n4,n5 unavailable=0 final-term=1 writes=30/30 leaders=term1:n1"
                + " converged=yes invariants=ok", MembershipScenario.render(MembershipScenario.Variant.REPLACE_JOINT,
                        RaftScenario.CONFIG, NetworkConditions.FIXED).getLast());
        assertEquals("joint-n1+n4+n5", MembershipScenario.label(new JointChange(Membership.of(List.of(N1,
                new NodeId(4), N5)))));
    }

    /**
     * The build audit's gaps (v1.21). At latency 10 the learners' first replies arrive on the tick the catch-up timer
     * fires, after it, so the joint change aborts at t=80; the driver hands it again on that tick, and replies to the
     * first attempt's heartbeats, still on their way, make it ready at t=87; C_new commits at t=127. At t=120 the
     * change has been open 40 ticks and is handed again, refused BUSY. In add-ahead at latency 9 and seed 8, n2
     * catches n5 up from t=74 but n3 leads at t=174 and is the one asked: a plain addition, 4L.
     */
    private void changesGoAgainAndToTheLeaderOfTheMoment() {
        var far = MembershipScenario.run(MembershipScenario.Variant.REPLACE_JOINT, 5, 10, RaftScenario.CONFIG,
                NetworkConditions.FIXED);
        assertEquals("n1:joint-n1+n4+n5@60:aborted-timeout@80,n1:joint-n1+n4+n5@80:committed@127,"
                + "n1:joint-n1+n4+n5:rejected-busy@120", MembershipScenario.changes(far.cluster()));
        var moved = MembershipScenario.run(MembershipScenario.Variant.ADD_AHEAD, 5, 9, new RaftConfig(20, 60, 8),
                new NetworkConditions(8, 0, 0));
        assertEquals("n2:n5@74", MembershipScenario.ahead(moved.cluster()));
        assertEquals("n3:add-n5@174:committed@210", MembershipScenario.changes(moved.cluster()));
        assertEquals(List.of(), moved.cluster().violations());
    }
}
