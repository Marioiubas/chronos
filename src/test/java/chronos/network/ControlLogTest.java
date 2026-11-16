package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.testing.TestSupport.TestCase;
import java.util.ArrayList;
import java.util.List;
import static chronos.testing.TestSupport.*;

/**
 * ADR-0039: the network keeps every call its driver makes, in order, as data; consecutive runs merge; a refused control
 * is not kept; and the tick a control was given decides where it falls among the events of its own tick.
 */
public final class ControlLogTest {
    private static final NodeId N1 = new NodeId(1);
    private static final NodeId N2 = new NodeId(2);

    public static List<TestCase> cases() {
        var suite = new ControlLogTest();
        return List.of(
                new TestCase("ControlLogTest.callsAreKeptInOrderAndRunsMerge", suite::callsAreKeptInOrderAndRunsMerge),
                new TestCase("ControlLogTest.theGivenTickDecidesTheOrderWithinATick",
                        suite::theGivenTickDecidesTheOrderWithinATick),
                new TestCase("ControlLogTest.aRunThatStoppedOrAControlBeforeTheStartCannotBeReplayed",
                        suite::aRunThatStoppedOrAControlBeforeTheStartCannotBeReplayed),
                new TestCase("ControlLogTest.aRunRefusedForItsArgumentsIsNotOneThatStopped",
                        suite::aRunRefusedForItsArgumentsIsNotOneThatStopped),
                new TestCase("ControlLogTest.eventsAndDrawsByDomainAreCounted", suite::eventsAndDrawsByDomainAreCounted)
        );
    }

    /** n1 sends one note to n2 when it starts; n2 echoes nothing. */
    private static SimulatedNetwork pinger() {
        return new SimulatedNetwork(Topology.fullMesh(2, 2), id -> new NodeBehavior() {
            @Override
            public void onStart(NodeContext context) {
                if (context.self().equals(N1)) {
                    context.send(N2, new Note("ping"));
                }
            }

            @Override
            public void onMessage(NodeContext context, Message message) {}

            @Override
            public void onInput(NodeContext context, MessageBody input) {}
        });
    }

    private record Note(String text) implements MessageBody {}

    private void callsAreKeptInOrderAndRunsMerge() {
        SimulatedNetwork network = pinger();
        network.start();
        assertEquals(List.of(), network.controls());
        network.scheduleInput(new SimTime(5), N2, new Note("later")); // given at 0, before any run
        network.runUntil(new SimTime(3), 100);
        network.runUntil(new SimTime(4), 100); // merges with the run to 3
        network.scheduleCrash(new SimTime(4), N1);
        network.runUntil(new SimTime(4), 100);
        network.schedulePartition(new SimTime(6), List.of(N2, N2));
        network.scheduleClockRate(new SimTime(6), N2, 500);
        network.scheduleHeal(new SimTime(7));
        network.scheduleRecover(new SimTime(8), N1);
        // A control in the past is refused by the scheduler and not kept.
        assertThrows(IllegalArgumentException.class, () -> network.scheduleCrash(new SimTime(3), N2));
        network.runUntil(new SimTime(10), 100);
        assertEquals(List.of(
                new Control.Input(new SimTime(5), N2, new Note("later")),
                new Control.Run(new SimTime(4)),
                new Control.Crash(new SimTime(4), N1),
                new Control.Run(new SimTime(4)),
                new Control.Partition(new SimTime(6), List.of(N2)),
                new Control.Clock(new SimTime(6), N2, 500),
                new Control.Heal(new SimTime(7)),
                new Control.Recover(new SimTime(8), N1),
                new Control.Run(new SimTime(10))), network.controls());
        // A copy: the caller cannot change the record.
        assertThrows(UnsupportedOperationException.class, () -> network.controls().add(new Control.Heal(SimTime.ZERO)));
    }

    /**
     * The trace says when a control took effect, not when it was given. The note n1 sends at its start arrives at t=2.
     * A heal given at t=0, before any run, sits ahead of that delivery in tick 2's queue, so the note is delivered; the
     * same heal given at t=2 after the run reached it comes after the delivery, which the partition drops.
     */
    private void theGivenTickDecidesTheOrderWithinATick() {
        SimulatedNetwork ahead = pinger();
        ahead.start();
        ahead.schedulePartition(SimTime.ZERO, List.of(N1));
        ahead.scheduleHeal(new SimTime(2));
        ahead.runUntil(new SimTime(3), 100);

        SimulatedNetwork atItsTick = pinger();
        atItsTick.start();
        atItsTick.schedulePartition(SimTime.ZERO, List.of(N1));
        atItsTick.runUntil(new SimTime(2), 100);
        atItsTick.scheduleHeal(new SimTime(2));
        atItsTick.runUntil(new SimTime(3), 100);

        // n1 starts (and sends) before the partition given after the start takes effect, both at t=0.
        assertEquals(List.of("t=0 SENT #1 n1->n2 Note[text=ping]", "t=0 PARTITION n1 | n2", "t=2 HEAL",
                "t=2 DELIVERED #1 n1->n2 Note[text=ping]"), lines(ahead));
        assertEquals(List.of("t=0 SENT #1 n1->n2 Note[text=ping]", "t=0 PARTITION n1 | n2",
                "t=2 DROPPED #1 n1->n2 Note[text=ping] partitioned", "t=2 HEAL"), lines(atItsTick));
        // The two records differ only in where the heal was given.
        assertEquals(List.of(new Control.Partition(SimTime.ZERO, List.of(N1)), new Control.Heal(new SimTime(2)),
                new Control.Run(new SimTime(3))), ahead.controls());
        assertEquals(List.of(new Control.Partition(SimTime.ZERO, List.of(N1)), new Control.Run(new SimTime(2)),
                new Control.Heal(new SimTime(2)), new Control.Run(new SimTime(3))), atItsTick.controls());

        // Replaying a record's calls in order on a network built the same way gives the same trace.
        SimulatedNetwork again = pinger();
        again.start();
        for (Control control : ahead.controls()) {
            switch (control) {
                case Control.Partition partition -> again.schedulePartition(partition.at(), partition.side());
                case Control.Heal heal -> again.scheduleHeal(heal.at());
                case Control.Run run -> again.runUntil(run.at(), 100);
                default -> throw new AssertionError(control);
            }
        }
        assertEquals(ahead.trace(), again.trace());
    }

    private void aRunThatStoppedOrAControlBeforeTheStartCannotBeReplayed() {
        SimulatedNetwork stopped = pinger();
        stopped.start();
        // Two events at t=0 (n1's and n2's starts; a send is not an event) and one at t=2: a budget of 1 stops the
        // run inside tick 0.
        assertThrows(IllegalStateException.class, () -> stopped.runUntil(new SimTime(2), 1));
        IllegalStateException refused = assertThrows(IllegalStateException.class, stopped::controls);
        assertTrue(refused.getMessage().startsWith("A run stopped early at t=0"));

        SimulatedNetwork early = pinger();
        early.scheduleCrash(new SimTime(1), N2);
        early.start();
        early.runUntil(new SimTime(2), 100);
        assertThrows(IllegalStateException.class, early::controls);

        // A failed callback stops the run too.
        var failing = new SimulatedNetwork(Topology.fullMesh(1, 1), id -> new NodeBehavior() {
            @Override
            public void onStart(NodeContext context) {
                throw new IllegalStateException("broken");
            }

            @Override
            public void onMessage(NodeContext context, Message message) {}
        });
        failing.start();
        assertThrows(IllegalStateException.class, () -> failing.runUntil(new SimTime(1), 10));
        assertThrows(IllegalStateException.class, failing::controls);
    }

    /**
     * The plan audit's m2: a run the scheduler refuses for its arguments (a horizon in the past, a budget below one)
     * runs nothing, so the network has not stopped inside a tick and its calls still reproduce it; nothing is recorded
     * for it.
     */
    private void aRunRefusedForItsArgumentsIsNotOneThatStopped() {
        SimulatedNetwork network = pinger();
        network.start();
        network.runUntil(new SimTime(3), 100);
        assertThrows(IllegalArgumentException.class, () -> network.runUntil(new SimTime(2), 100));
        assertThrows(IllegalArgumentException.class, () -> network.runUntil(new SimTime(5), 0));
        assertThrows(IllegalArgumentException.class, () -> network.runUntilIdle(0));
        assertEquals(List.of(new Control.Run(new SimTime(3))), network.controls());
        assertEquals(3L, network.events());
        network.scheduleHeal(new SimTime(4));
        network.runUntil(new SimTime(5), 100);
        assertEquals(List.of(new Control.Run(new SimTime(3)), new Control.Heal(new SimTime(4)),
                new Control.Run(new SimTime(5))), network.controls());
    }

    private void eventsAndDrawsByDomainAreCounted() {
        SimulatedNetwork network = pinger();
        network.start();
        // Two starts at t=0 and the delivery at t=2.
        assertEquals(2L, network.runUntil(new SimTime(1), 100));
        assertEquals(1L, network.runUntilIdle(100));
        assertEquals(3L, network.events());
        // runUntilIdle is recorded as a run to the tick it ended at, merged with the run before it.
        assertEquals(List.of(new Control.Run(new SimTime(2))), network.controls());
        assertEquals(new StreamDraws(0, 0, 0, 0), network.streamDraws());

        var drawn = new ArrayList<Long>();
        var seeded = new SimulatedNetwork(Topology.fullMesh(2, 1), id -> new NodeBehavior() {
            @Override
            public void onStart(NodeContext context) {
                drawn.add(context.draw(10));
                if (context.self().equals(N2)) {
                    drawn.add(context.drawDisk(10));
                    drawn.add(context.drawDisk(10));
                    context.send(N1, new Note("x"));
                }
            }

            @Override
            public void onMessage(NodeContext context, Message message) {}
        }, new NetworkConditions(3, 1, 0, 50));
        seeded.driftClocks(List.of(N1));
        seeded.start();
        seeded.runUntil(new SimTime(3), 100);
        // Link: one jitter draw for the send; node: one each; clock: one for the drifting n1; disk: two at n2.
        assertEquals(new StreamDraws(1, 2, 1, 2), seeded.streamDraws());
        assertEquals(6L, seeded.draws());
        assertEquals(4, drawn.size());
    }

    private static List<String> lines(SimulatedNetwork network) {
        return network.trace().stream().map(TraceFormat::line).toList();
    }
}
