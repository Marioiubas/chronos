package chronos.app;

import chronos.consensus.ClientCommand;
import chronos.consensus.EntryApplied;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.TreeSet;
import java.util.stream.Collectors;

/**
 * v0.4 demonstration of EXP-0002: at {@link #PARTITION_AT} the five nodes split 2/3 with
 * the current leader on the chosen side. The old leader receives a command, later each
 * side receives one, and at {@link #HEAL_AT} the network heals. Only the majority side
 * can commit; the minority's uncommitted entries are overwritten after healing.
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

    /** A finished run: the cluster, its event count, the old leader, the 2-node side, and the commands. */
    record Run(RaftCluster cluster, long events, NodeId oldLeader, List<NodeId> minority, List<Sent> sent) {}

    /** Runs the phases in time order; each decision uses only the state reached so far. */
    static Run run(Placement placement, RaftConfig config, NetworkConditions conditions) {
        var cluster = new RaftCluster(RaftScenario.topology(), config, conditions);
        var network = cluster.network();
        long events = network.runUntil(PARTITION_AT, RaftScenario.EVENT_BUDGET);
        NodeId oldLeader = cluster.currentLeader().orElseThrow(() -> new IllegalStateException(
                "No leader at t=" + PARTITION_AT.ticks() + " to place the partition around"));
        List<NodeId> others = cluster.members().stream().filter(id -> !id.equals(oldLeader)).toList();
        List<NodeId> minority = placement == Placement.MINORITY_LEADER
                ? List.copyOf(new TreeSet<>(List.of(oldLeader, others.get(0))))
                : List.of(others.get(0), others.get(1));
        List<NodeId> majority = cluster.members().stream().filter(id -> !minority.contains(id)).toList();
        network.schedulePartition(PARTITION_AT, minority);
        var sent = new ArrayList<Sent>();
        events += network.runUntil(OLD_LEADER_COMMAND_AT, RaftScenario.EVENT_BUDGET);
        sent.add(send(cluster, "a=1", oldLeader, OLD_LEADER_COMMAND_AT));
        events += network.runUntil(SIDE_COMMANDS_AT, RaftScenario.EVENT_BUDGET);
        sent.add(send(cluster, "b=2", cluster.currentLeaderAmong(majority).orElse(majority.get(0)), SIDE_COMMANDS_AT));
        NodeId minorityFollower = minority.stream().filter(id -> !id.equals(oldLeader)).findFirst().orElseThrow();
        sent.add(send(cluster, "c=3", minorityFollower, SIDE_COMMANDS_AT));
        network.scheduleHeal(HEAL_AT);
        events += network.runUntil(HORIZON, RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, oldLeader, minority, List.copyOf(sent));
    }

    /** The trace, per-node states, and a partition summary with the invariant result. */
    public static List<String> render(Placement placement, RaftConfig config, NetworkConditions conditions) {
        Run run = run(placement, config, conditions);
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + placement.label(), config), run.cluster(), run.events());
        var outcomes = new ArrayList<String>();
        for (Sent sent : run.sent()) {
            outcomes.add(sent.command() + ":" + (applied(run.cluster(), sent.command()) ? "applied" : "not-applied"));
        }
        lines.add("# partition placement=" + placement.label() + " old-leader=" + run.oldLeader()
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

    private static Sent send(RaftCluster cluster, String command, NodeId target, SimTime at) {
        cluster.network().scheduleInput(at, target, new ClientCommand(command));
        return new Sent(command, target, at);
    }
}
