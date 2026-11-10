package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.simulation.SplitMix64;
import chronos.testing.TestSupport.TestCase;
import java.util.ArrayList;
import java.util.List;
import static chronos.testing.TestSupport.*;

/** ADR-0038: each node's disk stream, keyed apart from its own stream, drawn only on demand and counted in the footer. */
public final class DiskStreamTest {
    public static List<TestCase> cases() {
        var suite = new DiskStreamTest();
        return List.of(new TestCase("DiskStreamTest.aDiskStreamIsKeyedByDomainFourAndCounted",
                suite::aDiskStreamIsKeyedByDomainFourAndCounted));
    }

    private void aDiskStreamIsKeyedByDomainFourAndCounted() {
        var drawn = new ArrayList<Long>();
        var network = new SimulatedNetwork(Topology.fullMesh(2, 1), id -> new NodeBehavior() {
            @Override
            public void onStart(NodeContext context) {
                if (context.self().number() == 2) {
                    drawn.add(context.drawDisk(1000));
                    drawn.add(context.drawDisk(1000));
                    drawn.add(context.draw(1000));
                }
            }

            @Override
            public void onMessage(NodeContext context, Message message) {}
        }, new NetworkConditions(7, 0, 0));
        assertEquals(0L, network.draws());
        network.start();
        network.runUntil(new SimTime(1), 100);
        var disk = SplitMix64.stream(7, SimulatedNetwork.DISK_DOMAIN, 2);
        var own = SplitMix64.stream(7, SimulatedNetwork.NODE_DOMAIN, 2);
        assertEquals(List.of(disk.nextLong(1000), disk.nextLong(1000), own.nextLong(1000)), drawn);
        assertEquals(4L, SimulatedNetwork.DISK_DOMAIN);
        assertEquals(3L, network.draws());
        // Outside its own callback a node may not draw.
        var contexts = new ArrayList<NodeContext>();
        var idle = new SimulatedNetwork(Topology.fullMesh(1, 1), id -> new NodeBehavior() {
            @Override
            public void onStart(NodeContext context) {
                contexts.add(context);
            }

            @Override
            public void onMessage(NodeContext context, Message message) {}
        });
        idle.start();
        idle.runUntil(new SimTime(1), 100);
        assertThrows(IllegalStateException.class, () -> contexts.getFirst().drawDisk(2));
        assertEquals(new NodeId(1), contexts.getFirst().self());
    }
}
