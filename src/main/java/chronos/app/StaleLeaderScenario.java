package chronos.app;

import chronos.app.PartitionScenario.Sent;
import chronos.app.PartitionScenario.Start;
import chronos.consensus.CommandRejected;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.stream.Collectors;

/**
 * v1.2 demonstration (ADR-0013): at {@link #CUT_AT} the leader is cut off alone from the
 * other four (from all others, on another cluster size). (With no leader then, the schedule starts at the first tick with one, as in
 * {@link PartitionScenario}.) A client sends the old leader a command every
 * {@link #COMMAND_INTERVAL} ticks from {@link #FIRST_COMMAND_AT}, {@link #COMMANDS} in all;
 * the four-node side gets one command at {@link #SIDE_COMMAND_AT}; at {@link #HEAL_AT} the
 * network heals. Without CheckQuorum the old leader accepts every command and can commit
 * none; with it, the old leader steps down and refuses the later ones.
 */
public final class StaleLeaderScenario {
    public static final String NAME = "raft-stale-leader";
    /** The side without the old leader must be a majority. */
    static final int MINIMUM_NODES = 3;
    public static final SimTime CUT_AT = new SimTime(80);
    static final SimTime FIRST_COMMAND_AT = new SimTime(90);
    static final long COMMAND_INTERVAL = 10;
    static final int COMMANDS = 8;
    static final SimTime SIDE_COMMAND_AT = new SimTime(150);
    public static final SimTime HEAL_AT = new SimTime(170);
    public static final SimTime HORIZON = new SimTime(300);

    private StaleLeaderScenario() {}

    /** A finished run: the cluster, its event count, the wait for a leader, the old leader, and the commands. */
    record Run(RaftCluster cluster, long events, long delay, NodeId oldLeader, List<Sent> sent) {}

    /** Runs on the demos' {@link RaftScenario#NODES} nodes. */
    static Run run(RaftConfig config, NetworkConditions conditions) {
        return run(RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    /** Runs the phases in time order; each decision uses only the state reached so far. */
    static Run run(int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        return run(nodes, Mesh.uniform(latency), config, conditions);
    }

    /** Like the other, on {@code mesh}: one latency for every link, or regions for the servers (ADR-0035). */
    static Run run(int nodes, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        var cluster = RaftScenario.cluster(NAME, nodes, MINIMUM_NODES, mesh, config, conditions);
        var network = cluster.network();
        Start start = PartitionScenario.runToFirstLeader(cluster, CUT_AT, HORIZON);
        long events = start.events();
        long delay = start.delay(CUT_AT);
        NodeId oldLeader = cluster.currentLeader().orElseThrow();
        List<NodeId> others = cluster.members().stream().filter(id -> !id.equals(oldLeader)).toList();
        network.schedulePartition(start.at(), List.of(oldLeader));
        var sent = new ArrayList<Sent>();
        SimTime sideAt = SIDE_COMMAND_AT.plus(delay);
        for (int i = 0; i < COMMANDS; i++) {
            SimTime at = FIRST_COMMAND_AT.plus(delay + i * COMMAND_INTERVAL);
            events += network.runUntil(at, RaftScenario.EVENT_BUDGET);
            sent.add(PartitionScenario.send(cluster, "x=" + (i + 1), oldLeader, at));
            if (at.equals(sideAt)) {
                sent.add(PartitionScenario.send(cluster, "y=1", cluster.currentLeaderAmong(others).orElse(others.get(0)), at));
            }
        }
        network.scheduleHeal(HEAL_AT.plus(delay));
        events += network.runUntil(HORIZON.plus(delay), RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, delay, oldLeader, List.copyOf(sent));
    }

    /** The trace, per-node states, and a summary: each command's outcome, the leaders, and the monitor result. */
    public static List<String> render(RaftConfig config, NetworkConditions conditions) {
        return render(Mesh.uniform(RaftScenario.LATENCY), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    public static List<String> render(Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        Run run = run(RaftScenario.NODES, mesh, config, conditions);
        var lines = RaftReport.body(RaftReport.name(NAME, config, mesh), run.cluster(), run.events());
        lines.add("# stale-leader" + (run.delay() > 0 ? " delay=" + run.delay() : "")
                + " old-leader=" + run.oldLeader()
                + " commands=" + run.sent().stream().map(Sent::toString).collect(Collectors.joining(","))
                + " outcome=" + run.sent().stream().map(sent -> sent.command() + ":" + outcome(run.cluster(), sent.command()))
                        .collect(Collectors.joining(","))
                + " leaders=" + RaftReport.leaders(run.cluster())
                + " converged=" + (run.cluster().converged() ? "yes" : "no")
                + " " + RaftReport.invariants(run.cluster()));
        return List.copyOf(lines);
    }

    /** {@code applied}, {@code rejected} (the client was told), or {@code lost} (accepted, never applied). */
    static String outcome(RaftCluster cluster, String command) {
        if (PartitionScenario.applied(cluster, command)) {
            return "applied";
        }
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(_, _, CommandRejected rejected) && rejected.command().equals(command)) {
                return "rejected";
            }
        }
        return "lost";
    }
}
