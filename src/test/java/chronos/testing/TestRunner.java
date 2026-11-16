package chronos.testing;

import chronos.app.AxisCheckTest;
import chronos.app.RunCommandsTest;
import chronos.app.RunFileTest;
import chronos.app.CommandLineTest;
import chronos.app.ExperimentCommandsTest;
import chronos.app.FloodScenarioTest;
import chronos.app.LabCommandsTest;
import chronos.app.PartitionScenarioTest;
import chronos.app.RaftScenarioTest;
import chronos.app.ReplicationScenarioTest;
import chronos.app.ClientScenarioTest;
import chronos.app.StaleReadScenarioTest;
import chronos.app.CatchUpScenarioTest;
import chronos.app.CatchUpSizesTest;
import chronos.app.MembershipScenarioTest;
import chronos.app.PipelineScenarioTest;
import chronos.app.DriftScenarioTest;
import chronos.app.SessionsScenarioTest;
import chronos.app.ReadersScenarioTest;
import chronos.app.ReadBackScenarioTest;
import chronos.app.RegionsScenarioTest;
import chronos.app.HandoverScenarioTest;
import chronos.app.StaleLeaderScenarioTest;
import chronos.chart.BarChartTest;
import chronos.chart.LineChartTest;
import chronos.consensus.ClientFeaturesTest;
import chronos.consensus.ClusterSetupTest;
import chronos.consensus.FifoOrderTest;
import chronos.consensus.SessionExpiryTest;
import chronos.consensus.LeaseReadTest;
import chronos.consensus.ClockDriftTest;
import chronos.consensus.ReadBatchTest;
import chronos.consensus.SeenTest;
import chronos.consensus.DiskTest;
import chronos.app.PowerLossScenarioTest;
import chronos.experiment.DiskPlanTest;
import chronos.visualization.DiskLabTest;
import chronos.network.DiskStreamTest;
import chronos.consensus.SerializableReadTest;
import chronos.consensus.SessionClientTest;
import chronos.consensus.SessionRetentionTest;
import chronos.consensus.MembershipTest;
import chronos.consensus.AutoTransferTest;
import chronos.consensus.SnapshotPartsTest;
import chronos.consensus.SnapshotTransferTest;
import chronos.consensus.JointConsensusTest;
import chronos.consensus.RaftClusterTest;
import chronos.consensus.RaftClientTest;
import chronos.consensus.RaftNodeTest;
import chronos.consensus.RaftValuesTest;
import chronos.core.NodeIdTest;
import chronos.core.SimTimeTest;
import chronos.experiment.ClusterShapeTest;
import chronos.experiment.RegionsTest;
import chronos.experiment.ExperimentPlanTest;
import chronos.experiment.ExperimentRunnerTest;
import chronos.experiment.ResultTableTest;
import chronos.experiment.RunMetricsTest;
import chronos.experiment.SizesTest;
import chronos.experiment.TimelineTest;
import chronos.network.ClockTest;
import chronos.network.ControlLogTest;
import chronos.network.FaultsAndInputsTest;
import chronos.network.MeshTest;
import chronos.network.NetworkValuesTest;
import chronos.network.NodeFacilitiesTest;
import chronos.network.BandwidthTest;
import chronos.network.SeededNetworkTest;
import chronos.network.SimulatedNetworkTest;
import chronos.network.TopologyTest;
import chronos.network.TraceFormatTest;
import chronos.simulation.DeterministicSchedulerTest;
import chronos.simulation.SplitMix64Test;
import chronos.ui.LabControllerTest;
import chronos.ui.LabPanelTest;
import chronos.ui.RunLabTest;
import chronos.visualization.ClusterViewTest;
import chronos.visualization.LabScriptTest;
import chronos.visualization.LabClientsTest;
import chronos.visualization.LabMembershipTest;
import chronos.visualization.LabSessionTest;
import chronos.visualization.TimeAxisTest;
import java.util.ArrayList;

/** Explicitly registered, dependency-free test suites; nonzero exit on any failure. */
public final class TestRunner {
    private TestRunner() {}

    public static void main(String[] args) {
        var cases = new ArrayList<TestSupport.TestCase>();
        cases.addAll(SimTimeTest.cases());
        cases.addAll(NodeIdTest.cases());
        cases.addAll(DeterministicSchedulerTest.cases());
        cases.addAll(SplitMix64Test.cases());
        cases.addAll(NetworkValuesTest.cases());
        cases.addAll(TopologyTest.cases());
        cases.addAll(MeshTest.cases());
        cases.addAll(TraceFormatTest.cases());
        cases.addAll(SimulatedNetworkTest.cases());
        cases.addAll(SeededNetworkTest.cases());
        cases.addAll(BandwidthTest.cases());
        cases.addAll(NodeFacilitiesTest.cases());
        cases.addAll(FaultsAndInputsTest.cases());
        cases.addAll(ClockTest.cases());
        cases.addAll(FloodScenarioTest.cases());
        cases.addAll(RaftValuesTest.cases());
        cases.addAll(RaftNodeTest.cases());
        cases.addAll(MembershipTest.cases());
        cases.addAll(JointConsensusTest.cases());
        cases.addAll(AutoTransferTest.cases());
        cases.addAll(SnapshotTransferTest.cases());
        cases.addAll(SnapshotPartsTest.cases());
        cases.addAll(ClientFeaturesTest.cases());
        cases.addAll(FifoOrderTest.cases());
        cases.addAll(SessionExpiryTest.cases());
        cases.addAll(SessionClientTest.cases());
        cases.addAll(SessionRetentionTest.cases());
        cases.addAll(LeaseReadTest.cases());
        cases.addAll(ClockDriftTest.cases());
        cases.addAll(ReadBatchTest.cases());
        cases.addAll(SerializableReadTest.cases());
        cases.addAll(SeenTest.cases());
        cases.addAll(DiskTest.cases());
        cases.addAll(PowerLossScenarioTest.cases());
        cases.addAll(DiskPlanTest.cases());
        cases.addAll(DiskLabTest.cases());
        cases.addAll(DiskStreamTest.cases());
        cases.addAll(RaftClientTest.cases());
        cases.addAll(RaftClusterTest.cases());
        cases.addAll(RaftScenarioTest.cases());
        cases.addAll(ReplicationScenarioTest.cases());
        cases.addAll(PartitionScenarioTest.cases());
        cases.addAll(StaleLeaderScenarioTest.cases());
        cases.addAll(ClientScenarioTest.cases());
        cases.addAll(StaleReadScenarioTest.cases());
        cases.addAll(HandoverScenarioTest.cases());
        cases.addAll(CatchUpScenarioTest.cases());
        cases.addAll(CatchUpSizesTest.cases());
        cases.addAll(MembershipScenarioTest.cases());
        cases.addAll(PipelineScenarioTest.cases());
        cases.addAll(SessionsScenarioTest.cases());
        cases.addAll(DriftScenarioTest.cases());
        cases.addAll(ReadersScenarioTest.cases());
        cases.addAll(RegionsScenarioTest.cases());
        cases.addAll(ReadBackScenarioTest.cases());
        cases.addAll(CommandLineTest.cases());
        cases.addAll(LabScriptTest.cases());
        cases.addAll(LabSessionTest.cases());
        cases.addAll(LabClientsTest.cases());
        cases.addAll(LabMembershipTest.cases());
        cases.addAll(ClusterViewTest.cases());
        cases.addAll(LabControllerTest.cases());
        cases.addAll(LabPanelTest.cases());
        cases.addAll(LabCommandsTest.cases());
        cases.addAll(TimeAxisTest.cases());
        cases.addAll(AxisCheckTest.cases());
        cases.addAll(ControlLogTest.cases());
        cases.addAll(ClusterSetupTest.cases());
        cases.addAll(RunFileTest.cases());
        cases.addAll(RunCommandsTest.cases());
        cases.addAll(RunLabTest.cases());
        cases.addAll(ClusterShapeTest.cases());
        cases.addAll(RegionsTest.cases());
        cases.addAll(ExperimentPlanTest.cases());
        cases.addAll(ResultTableTest.cases());
        cases.addAll(RunMetricsTest.cases());
        cases.addAll(TimelineTest.cases());
        cases.addAll(SizesTest.cases());
        cases.addAll(ExperimentRunnerTest.cases());
        cases.addAll(BarChartTest.cases());
        cases.addAll(LineChartTest.cases());
        cases.addAll(ExperimentCommandsTest.cases());
        if (cases.isEmpty()) {
            throw new IllegalStateException("No tests registered");
        }
        int failed = 0;
        for (var test : cases) {
            try {
                test.body().run();
                System.out.println("PASS " + test.name());
            } catch (Throwable failure) {
                failed++;
                System.err.println("FAIL " + test.name());
                failure.printStackTrace(System.err);
            }
        }
        System.out.printf("Tests: %d passed, %d failed, %d total%n",
                cases.size() - failed, failed, cases.size());
        if (failed != 0) {
            System.exit(1);
        }
    }
}
