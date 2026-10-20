package chronos.app;

import chronos.consensus.ClientCommand;
import chronos.consensus.RaftCluster;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import java.util.ArrayList;
import java.util.List;

/**
 * v0.4 demonstration: a client sends three commands, each to whichever node leads when
 * it is sent (n1 if none does, which then rejects it visibly). A follower crashes
 * between the first and second command, recovers later, and catches up from the leader.
 */
public final class ReplicationScenario {
    public static final String NAME = "raft-replication";
    static final List<String> COMMANDS = List.of("x=1", "y=2", "x=3");
    static final List<SimTime> COMMAND_TIMES = List.of(new SimTime(60), new SimTime(80), new SimTime(90));
    public static final SimTime CRASH_AT = new SimTime(75);
    public static final SimTime RECOVER_AT = new SimTime(120);
    public static final SimTime HORIZON = new SimTime(200);

    private ReplicationScenario() {}

    /** A finished run: the cluster, its event count, each command's target node, and the crashed follower. */
    record Run(RaftCluster cluster, long events, List<NodeId> targets, NodeId follower) {}

    /** Runs the phases in time order; each decision uses only the state reached so far. */
    static Run run(NetworkConditions conditions) {
        var cluster = new RaftCluster(RaftScenario.topology(), RaftScenario.CONFIG, conditions);
        var network = cluster.network();
        var targets = new ArrayList<NodeId>();
        long events = network.runUntil(COMMAND_TIMES.get(0), RaftScenario.EVENT_BUDGET);
        targets.add(send(cluster, 0));
        events += network.runUntil(CRASH_AT, RaftScenario.EVENT_BUDGET);
        NodeId leader = cluster.currentLeader().orElse(new NodeId(1));
        NodeId follower = cluster.members().stream().filter(id -> !id.equals(leader)).findFirst().orElseThrow();
        network.scheduleCrash(CRASH_AT, follower);
        events += network.runUntil(COMMAND_TIMES.get(1), RaftScenario.EVENT_BUDGET);
        targets.add(send(cluster, 1));
        events += network.runUntil(COMMAND_TIMES.get(2), RaftScenario.EVENT_BUDGET);
        targets.add(send(cluster, 2));
        network.scheduleRecover(RECOVER_AT, follower);
        events += network.runUntil(HORIZON, RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, List.copyOf(targets), follower);
    }

    /** The trace, per-node states, and a replication summary with the invariant result. */
    public static List<String> render(NetworkConditions conditions) {
        Run run = run(conditions);
        var lines = RaftReport.body(NAME, run.cluster(), run.events());
        var sent = new ArrayList<String>();
        for (int i = 0; i < COMMANDS.size(); i++) {
            sent.add(COMMANDS.get(i) + "@" + run.targets().get(i) + "@" + COMMAND_TIMES.get(i).ticks());
        }
        lines.add("# replicate commands=" + String.join(",", sent)
                + " crash=" + run.follower() + "@" + CRASH_AT.ticks()
                + " recover=" + run.follower() + "@" + RECOVER_AT.ticks()
                + " leaders=" + RaftReport.leaders(run.cluster())
                + " converged=" + (RaftReport.converged(run.cluster()) ? "yes" : "no")
                + " " + RaftReport.invariants(run.cluster()));
        return List.copyOf(lines);
    }

    /** Hands command {@code i} to the current leader (or n1) at its time; returns the target. */
    private static NodeId send(RaftCluster cluster, int i) {
        NodeId target = cluster.currentLeader().orElse(new NodeId(1));
        cluster.network().scheduleInput(COMMAND_TIMES.get(i), target, new ClientCommand(COMMANDS.get(i)));
        return target;
    }
}
