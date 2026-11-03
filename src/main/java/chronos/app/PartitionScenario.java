package chronos.app;

import chronos.consensus.ClientCommand;
import chronos.consensus.EntryApplied;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.TreeSet;
import java.util.stream.Collectors;

/**
 * v0.4 demonstration of EXP-0002: at {@link #PARTITION_AT} the five nodes split 2/3 with
 * the current leader on the chosen side. (With no leader then, the schedule starts at the
 * first tick with one; see {@link #run}.) The old leader receives a command, later each
 * side receives one, and at {@link #HEAL_AT} the network heals. Only the majority side
 * can commit; the minority's uncommitted entries are overwritten after healing. On a larger
 * cluster (ADR-0015) the minority keeps two nodes and the majority holds the rest.
 */
public final class PartitionScenario {
    /** Where the leader at {@link #PARTITION_AT} ends up. */
    public enum Placement {
        MINORITY_LEADER, MAJORITY_LEADER;

        public String label() {
            return name().toLowerCase(Locale.ROOT).replace('_', '-');
        }

        /** {@code minority-leader} or {@code majority-leader}. */
        public static Placement parse(String label) {
            for (Placement placement : values()) {
                if (placement.label().equals(label)) {
                    return placement;
                }
            }
            throw new IllegalArgumentException("Expected minority-leader or majority-leader but got " + label);
        }
    }

    public static final String NAME = "raft-partition";
    /** A two-node side is a minority only from five nodes up. */
    static final int MINIMUM_NODES = 5;
    public static final SimTime PARTITION_AT = new SimTime(80);
    static final SimTime OLD_LEADER_COMMAND_AT = new SimTime(90);
    static final SimTime SIDE_COMMANDS_AT = new SimTime(150);
    public static final SimTime HEAL_AT = new SimTime(170);
    public static final SimTime HORIZON = new SimTime(300);

    private PartitionScenario() {}

    /** One command a client handed to a node. */
    record Sent(String command, NodeId target, SimTime at) {
        @Override
        public String toString() {
            return command + "@" + target + "@" + at.ticks();
        }
    }

    /**
     * A finished run: the cluster, its event count, how many ticks the schedule waited for a
     * leader, the old leader, the two-node side, and the commands.
     */
    record Run(RaftCluster cluster, long events, long delay, NodeId oldLeader, List<NodeId> minority, List<Sent> sent) {}

    /** The tick a fault schedule starts at, and the scheduler events run to reach it. */
    record Start(SimTime at, long events) {
        /** How many ticks later than {@code planned} the schedule starts. */
        long delay(SimTime planned) {
            return at.ticks() - planned.ticks();
        }
    }

    /**
     * Runs to {@code planned}, then tick by tick until some node leads, and returns that tick.
     * Liveness is not guaranteed (ADR-0012), so a run with no leader by {@code limit} fails.
     */
    static Start runToFirstLeader(RaftCluster cluster, SimTime planned, SimTime limit) {
        var network = cluster.network();
        long events = network.runUntil(planned, RaftScenario.EVENT_BUDGET);
        SimTime start = planned;
        while (cluster.currentLeader().isEmpty()) {
            if (start.compareTo(limit) >= 0) {
                throw new IllegalStateException("No leader from t=" + planned.ticks() + " to t="
                        + limit.ticks() + " to place the partition around");
            }
            start = start.plus(1);
            events += network.runUntil(start, RaftScenario.EVENT_BUDGET);
        }
        return new Start(start, events);
    }

    /** Runs on the demos' {@link RaftScenario#NODES} nodes. */
    static Run run(Placement placement, RaftConfig config, NetworkConditions conditions) {
        return run(placement, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    /**
     * Runs the phases in time order; each decision uses only the state reached so far.
     * Liveness is not guaranteed (ADR-0012): if no node leads at {@link #PARTITION_AT}, the
     * whole schedule starts at the first later tick that has a leader, with every interval
     * unchanged, and {@link Run#delay()} records the wait.
     */
    static Run run(Placement placement, int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        return run(placement, nodes, Mesh.uniform(latency), config, conditions);
    }

    /** Like the other, on {@code mesh}: one latency for every link, or regions for the servers (ADR-0035). */
    static Run run(Placement placement, int nodes, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        var cluster = RaftScenario.cluster(NAME, nodes, MINIMUM_NODES, mesh, config, conditions);
        var network = cluster.network();
        Start start = runToFirstLeader(cluster, PARTITION_AT, HORIZON);
        long events = start.events();
        long delay = start.delay(PARTITION_AT);
        NodeId oldLeader = cluster.currentLeader().orElseThrow();
        List<NodeId> others = cluster.members().stream().filter(id -> !id.equals(oldLeader)).toList();
        List<NodeId> minority = placement == Placement.MINORITY_LEADER
                ? List.copyOf(new TreeSet<>(List.of(oldLeader, others.get(0))))
                : List.of(others.get(0), others.get(1));
        List<NodeId> majority = cluster.members().stream().filter(id -> !minority.contains(id)).toList();
        network.schedulePartition(start.at(), minority);
        var sent = new ArrayList<Sent>();
        SimTime oldLeaderCommandAt = OLD_LEADER_COMMAND_AT.plus(delay);
        events += network.runUntil(oldLeaderCommandAt, RaftScenario.EVENT_BUDGET);
        sent.add(send(cluster, "a=1", oldLeader, oldLeaderCommandAt));
        SimTime sideCommandsAt = SIDE_COMMANDS_AT.plus(delay);
        events += network.runUntil(sideCommandsAt, RaftScenario.EVENT_BUDGET);
        sent.add(send(cluster, "b=2", cluster.currentLeaderAmong(majority).orElse(majority.get(0)), sideCommandsAt));
        NodeId minorityFollower = minority.stream().filter(id -> !id.equals(oldLeader)).findFirst().orElseThrow();
        sent.add(send(cluster, "c=3", minorityFollower, sideCommandsAt));
        network.scheduleHeal(HEAL_AT.plus(delay));
        events += network.runUntil(HORIZON.plus(delay), RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, delay, oldLeader, minority, List.copyOf(sent));
    }

    /** The trace, per-node states, and a partition summary with the invariant result. */
    public static List<String> render(Placement placement, RaftConfig config, NetworkConditions conditions) {
        return render(placement, Mesh.uniform(RaftScenario.LATENCY), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    public static List<String> render(Placement placement, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        Run run = run(placement, RaftScenario.NODES, mesh, config, conditions);
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + placement.label(), config, mesh), run.cluster(),
                run.events());
        var outcomes = new ArrayList<String>();
        for (Sent sent : run.sent()) {
            outcomes.add(sent.command() + ":" + (applied(run.cluster(), sent.command()) ? "applied" : "not-applied"));
        }
        lines.add("# partition placement=" + placement.label() + (run.delay() > 0 ? " delay=" + run.delay() : "")
                + " old-leader=" + run.oldLeader()
                + " minority=" + run.minority().stream().map(NodeId::toString).collect(Collectors.joining(","))
                + " commands=" + run.sent().stream().map(Sent::toString).collect(Collectors.joining(","))
                + " outcome=" + String.join(",", outcomes)
                + " leaders=" + RaftReport.leaders(run.cluster())
                + " converged=" + (run.cluster().converged() ? "yes" : "no")
                + " " + RaftReport.invariants(run.cluster()));
        return List.copyOf(lines);
    }

    /** True if any node ever applied the command. */
    static boolean applied(RaftCluster cluster, String command) {
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(_, _, EntryApplied entry) && entry.command().equals(command)) {
                return true;
            }
        }
        return false;
    }

    /** Schedules the command as client input to the target at that tick. */
    static Sent send(RaftCluster cluster, String command, NodeId target, SimTime at) {
        cluster.network().scheduleInput(at, target, new ClientCommand(command));
        return new Sent(command, target, at);
    }
}
