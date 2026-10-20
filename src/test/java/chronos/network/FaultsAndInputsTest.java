package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import chronos.testing.TestSupport.TestCase;
import static chronos.testing.TestSupport.*;

/** v0.4 scenario control (ADR-0009): recovery, partitions, and client input. */
public final class FaultsAndInputsTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);
    private static final NodeId N3 = new NodeId(3);

    private record Note(String text) implements MessageBody {}

    /** Logs every callback; sends its planned notes at start and at its "later" timer. */
    private static final class Recorder implements NodeBehavior {
        private final List<String> log = new ArrayList<>();
        private final List<NodeId> sendAtStart;
        private final long laterDelay;
        private final List<NodeId> sendLater;

        private Recorder(List<NodeId> sendAtStart, long laterDelay, List<NodeId> sendLater) {
            this.sendAtStart = sendAtStart;
            this.laterDelay = laterDelay;
            this.sendLater = sendLater;
        }

        static Recorder quiet() {
            return new Recorder(List.of(), 0, List.of());
        }

        @Override
        public void onStart(NodeContext context) {
            log.add("start@" + context.now().ticks());
            sendAtStart.forEach(to -> context.send(to, new Note("early")));
            if (laterDelay > 0) {
                context.startTimer("later", laterDelay);
            }
        }

        @Override
        public void onTimer(NodeContext context, String timer) {
            sendLater.forEach(to -> context.send(to, new Note("late")));
        }

        @Override
        public void onMessage(NodeContext context, Message message) {
            log.add("message@" + context.now().ticks());
        }

        @Override
        public void onRecover(NodeContext context) {
            log.add("recover@" + context.now().ticks());
        }

        @Override
        public void onInput(NodeContext context, MessageBody input) {
            log.add("input@" + context.now().ticks() + " " + input);
            context.send(N1.equals(context.self()) ? N2 : N1, new Note("ack"));
        }
    }

    public static List<TestCase> cases() {
        var suite = new FaultsAndInputsTest();
        return List.of(
                new TestCase("FaultsAndInputsTest.recoveryRestartsTheNodeAndResumesDelivery", suite::recoveryRestartsTheNodeAndResumesDelivery),
                new TestCase("FaultsAndInputsTest.defaultRecoveryStartsAgainAndLiveRecoveryIsANoOp", suite::defaultRecoveryStartsAgainAndLiveRecoveryIsANoOp),
                new TestCase("FaultsAndInputsTest.partitionsDropAtDeliveryTimeAndHealRestores", suite::partitionsDropAtDeliveryTimeAndHealRestores),
                new TestCase("FaultsAndInputsTest.faultControlIsValidated", suite::faultControlIsValidated),
                new TestCase("FaultsAndInputsTest.inputsReachLiveNodesAndAreTracedForDownNodes", suite::inputsReachLiveNodesAndAreTracedForDownNodes)
        );
    }

    private static SimulatedNetwork network(Topology topology, Map<NodeId, Recorder> recorders) {
        var network = new SimulatedNetwork(topology,
                id -> recorders.containsKey(id) ? recorders.get(id) : Recorder.quiet());
        network.start();
        return network;
    }

    private void recoveryRestartsTheNodeAndResumesDelivery() {
        // n1 sends at t=0 (arrives t=3, n2 down) and at t=6 (arrives t=9, n2 back since t=5).
        var n1 = new Recorder(List.of(N2), 6, List.of(N2));
        var n2 = Recorder.quiet();
        var network = network(Topology.fullMesh(2, 3), Map.of(N1, n1, N2, n2));
        network.scheduleCrash(new SimTime(1), N2);
        network.scheduleRecover(new SimTime(5), N2);
        network.runUntilIdle(100);
        assertEquals(List.of("start@0", "recover@5", "message@9"), n2.log);
        assertFalse(network.isCrashed(N2));
        assertEquals(List.of(DropReason.NODE_DOWN), dropReasons(network));
        assertTrue(network.trace().contains(new TraceEvent.Recovered(new SimTime(5), N2)));
    }

    private void defaultRecoveryStartsAgainAndLiveRecoveryIsANoOp() {
        var starts = new ArrayList<String>();
        var network = new SimulatedNetwork(Topology.fullMesh(2, 1), id -> new NodeBehavior() {
            @Override
            public void onStart(NodeContext context) {
                starts.add(context.self() + "@" + context.now().ticks());
            }

            @Override
            public void onMessage(NodeContext context, Message message) {}
        });
        network.start();
        network.scheduleRecover(new SimTime(1), N1);
        network.scheduleCrash(new SimTime(2), N2);
        network.scheduleRecover(new SimTime(4), N2);
        network.runUntilIdle(100);
        assertEquals(List.of("n1@0", "n2@0", "n2@4"), starts);
        long recoveries = network.trace().stream().filter(TraceEvent.Recovered.class::isInstance).count();
        assertEquals(1, recoveries);
    }

    private void partitionsDropAtDeliveryTimeAndHealRestores() {
        // Latency 2. Partition {n1} during [1, 3); heal at 3.
        var n1 = new Recorder(List.of(N2), 2, List.of(N2));
        var n2 = new Recorder(List.of(N3), 0, List.of());
        var n3 = Recorder.quiet();
        var network = network(Topology.fullMesh(3, 2), Map.of(N1, n1, N2, n2, N3, n3));
        network.schedulePartition(new SimTime(1), List.of(N1));
        network.scheduleHeal(new SimTime(3));
        network.runUntilIdle(100);
        // n1's t=0 send arrives at t=2 during the partition: dropped. Its t=2 send arrives at t=4 after the heal.
        assertEquals(List.of("start@0", "message@4"), n2.log);
        assertEquals(List.of("start@0", "message@2"), n3.log);
        assertEquals(List.of(DropReason.PARTITIONED), dropReasons(network));
        var partition = network.trace().stream().filter(TraceEvent.Partitioned.class::isInstance).findFirst().orElseThrow();
        assertEquals(new TraceEvent.Partitioned(new SimTime(1), List.of(N1), List.of(N2, N3)), partition);
        assertTrue(network.trace().contains(new TraceEvent.Healed(new SimTime(3))));
    }

    private void faultControlIsValidated() {
        var network = network(Topology.fullMesh(3, 1), Map.of());
        assertThrows(IllegalArgumentException.class, () -> network.schedulePartition(new SimTime(1), List.of()));
        assertThrows(IllegalArgumentException.class, () -> network.schedulePartition(new SimTime(1), List.of(N1, N2, N3)));
        assertThrows(IllegalArgumentException.class, () -> network.schedulePartition(new SimTime(1), List.of(new NodeId(9))));
        assertThrows(IllegalArgumentException.class, () -> network.scheduleRecover(new SimTime(1), new NodeId(9)));
        assertThrows(IllegalArgumentException.class, () -> network.scheduleInput(new SimTime(1), new NodeId(9), new Note("x")));
        assertThrows(NullPointerException.class, () -> network.scheduleInput(new SimTime(1), N1, null));
        network.scheduleHeal(new SimTime(1));
        network.runUntilIdle(10);
        assertEquals(0, network.trace().stream().filter(TraceEvent.Healed.class::isInstance).count());

        var holder = new ArrayList<SimulatedNetwork>();
        var meddling = new SimulatedNetwork(Topology.fullMesh(2, 1), id -> new NodeBehavior() {
            @Override
            public void onStart(NodeContext context) {
                holder.get(0).schedulePartition(new SimTime(1), List.of(N1));
            }

            @Override
            public void onMessage(NodeContext context, Message message) {}
        });
        holder.add(meddling);
        meddling.start();
        assertThrows(IllegalStateException.class, () -> meddling.runUntilIdle(10));
    }

    private void inputsReachLiveNodesAndAreTracedForDownNodes() {
        var n1 = Recorder.quiet();
        var n2 = Recorder.quiet();
        var network = network(Topology.fullMesh(2, 1), Map.of(N1, n1, N2, n2));
        network.scheduleCrash(new SimTime(1), N2);
        network.scheduleInput(new SimTime(2), N1, new Note("cmd"));
        network.scheduleInput(new SimTime(2), N2, new Note("lost-cmd"));
        network.runUntilIdle(100);
        assertEquals(List.of("start@0", "input@2 Note[text=cmd]"), n1.log);
        assertEquals(List.of("start@0"), n2.log);
        assertTrue(network.trace().contains(new TraceEvent.Input(new SimTime(2), N1, new Note("cmd"), true)));
        assertTrue(network.trace().contains(new TraceEvent.Input(new SimTime(2), N2, new Note("lost-cmd"), false)));

        var noHandler = new SimulatedNetwork(Topology.fullMesh(2, 1), id -> new NodeBehavior() {
            @Override
            public void onMessage(NodeContext context, Message message) {}
        });
        noHandler.start();
        noHandler.scheduleInput(new SimTime(1), N1, new Note("x"));
        assertThrows(UnsupportedOperationException.class, () -> noHandler.runUntilIdle(10));
        assertTrue(noHandler.failed());
    }

    private static List<DropReason> dropReasons(SimulatedNetwork network) {
        return network.trace().stream().filter(TraceEvent.Dropped.class::isInstance)
                .map(event -> ((TraceEvent.Dropped) event).reason()).toList();
    }
}
