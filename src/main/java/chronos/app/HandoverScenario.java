package chronos.app;

import chronos.app.PartitionScenario.Start;
import chronos.consensus.ClientCommand;
import chronos.consensus.CommandCompleted;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.RaftState;
import chronos.consensus.Role;
import chronos.consensus.TransferAborted;
import chronos.consensus.TransferLeadership;
import chronos.consensus.Transfers;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.TimeMetric;
import chronos.experiment.Timeline;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.stream.Collectors;

/**
 * v1.8 demonstration (ADR-0019) of a leader that must go down for maintenance (Ongaro 2014,
 * §3.10). Five servers and a writer client on the node after them, handed a write every
 * {@link #WRITE_EVERY} ticks from {@link #WRITES_FROM}. At {@link #MAINTENANCE_AT} (or the first
 * tick after with a leader) the leader L faces maintenance in one of three {@link Variant}s.
 * After a transfer, L is crashed one tick after it stops leading its term or observes the
 * abort; the abort timer bounds that wait. Every crashed server recovers {@link #RECOVER_AFTER}
 * ticks after L's crash, and the run ends {@link #RUN_AFTER} ticks after it. The writes keep
 * their ticks whatever happens.
 */
public final class HandoverScenario {
    public static final String NAME = "raft-handover";
    public static final SimTime WRITES_FROM = new SimTime(40);
    static final long WRITE_EVERY = 10;
    static final int WRITES = 20;
    public static final SimTime MAINTENANCE_AT = new SimTime(120);
    static final long RECOVER_AFTER = 80;
    static final long RUN_AFTER = 280;
    static final long TIMEOUT = 20;

    /** What happens to the leader at the maintenance tick. */
    public enum Variant {
        /** L is asked to transfer its leadership to the server after it. */
        TRANSFER,
        /** L is crashed at once, as without the extension. */
        CRASH,
        /** The server after L is crashed, and L is asked to transfer to it in the same tick. */
        LOST_TARGET;

        /**
         * The smallest cluster whose servers left after the maintenance are a majority: three,
         * or five when the target is lost too.
         */
        public int minimumNodes() {
            return this == LOST_TARGET ? 5 : 3;
        }

        /** {@code transfer}, {@code crash}, or {@code lost-target}. */
        public String label() {
            return name().toLowerCase(Locale.ROOT).replace('_', '-');
        }

        /** The variant with this label. */
        public static Variant parse(String label) {
            for (Variant variant : values()) {
                if (variant.label().equals(label)) {
                    return variant;
                }
            }
            throw new IllegalArgumentException("Expected transfer, crash, or lost-target but got " + label);
        }
    }

    private HandoverScenario() {}

    /**
     * A finished run: the cluster, its event count, the wait for a leader, the leader and the
     * transfer's target (the server after it), the client, and when the leader was crashed.
     */
    record Run(RaftCluster cluster, long events, long delay, NodeId leader, NodeId target, NodeId client,
            SimTime crashAt) {}

    /** Runs on the demos' {@link RaftScenario#NODES} servers and {@link RaftScenario#LATENCY}. */
    static Run run(Variant variant, RaftConfig config, NetworkConditions conditions) {
        return run(variant, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    /** Runs the phases in time order; each decision uses only the state reached so far. */
    static Run run(Variant variant, int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        if (nodes < variant.minimumNodes()) {
            throw new IllegalArgumentException(NAME + "-" + variant.label() + " needs at least " + variant.minimumNodes()
                    + " nodes, not " + nodes);
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        NodeId client = new NodeId(nodes + 1);
        var cluster = RaftCluster.withClients(Topology.fullMesh(nodes + 1, latency), config, conditions, Map.of(
                client, new RaftClient(servers, List.of(), RaftClient.Mode.EXACTLY_ONCE, WRITES_FROM.ticks(), TIMEOUT)));
        var network = cluster.network();
        for (int write = 0; write < WRITES; write++) {
            network.scheduleInput(WRITES_FROM.plus(write * WRITE_EVERY), client, new ClientCommand("x=" + (write + 1)));
        }
        Start start = PartitionScenario.runToFirstLeader(cluster, MAINTENANCE_AT, MAINTENANCE_AT.plus(RUN_AFTER));
        long events = start.events();
        SimTime at = start.at();
        NodeId leader = cluster.currentLeader().orElseThrow();
        NodeId target = servers.get((servers.indexOf(leader) + 1) % servers.size());
        SimTime crashAt = at;
        if (variant != Variant.CRASH) {
            if (variant == Variant.LOST_TARGET) {
                network.scheduleCrash(at, target);
            }
            long term = cluster.node(leader).state().term();
            network.scheduleInput(at, leader, new TransferLeadership(target));
            events += network.runUntil(at, RaftScenario.EVENT_BUDGET);
            while (leads(cluster, leader, term) && !aborted(cluster, leader, term)) {
                crashAt = crashAt.plus(1);
                events += network.runUntil(crashAt, RaftScenario.EVENT_BUDGET);
            }
            crashAt = crashAt.plus(1);
        }
        network.scheduleCrash(crashAt, leader);
        SimTime recoverAt = crashAt.plus(RECOVER_AFTER);
        network.scheduleRecover(recoverAt, leader);
        if (variant == Variant.LOST_TARGET) {
            network.scheduleRecover(recoverAt, target);
        }
        events += network.runUntil(crashAt.plus(RUN_AFTER), RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, start.delay(MAINTENANCE_AT), leader, target, client, crashAt);
    }

    /** The trace, per-node states, and a summary: the maintenance, the transfer, the cost, and the monitor result. */
    public static List<String> render(Variant variant, RaftConfig config, NetworkConditions conditions) {
        Run run = run(variant, config, conditions);
        RaftCluster cluster = run.cluster();
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + variant.label(), config), cluster, run.events());
        var network = cluster.network();
        var timeline = Timeline.of(network.trace(), cluster.members(), network.now().ticks());
        lines.add("# handover variant=" + variant.label() + (run.delay() > 0 ? " delay=" + run.delay() : "")
                + " maintenance=" + run.leader() + "@" + MAINTENANCE_AT.plus(run.delay()).ticks()
                + " crash=" + run.leader() + "@" + run.crashAt().ticks()
                + " transfers=" + transfers(cluster)
                + " unavailable=" + timeline.metric(TimeMetric.UNAVAILABLE_TICKS).orElseThrow()
                + " writes=" + completed(cluster) + "/" + WRITES
                + " leaders=" + RaftReport.leaders(cluster)
                + " converged=" + (cluster.converged() ? "yes" : "no")
                + " " + RaftReport.invariants(cluster));
        return List.copyOf(lines);
    }

    /** Each transfer as {@code leader->target@start:result}, with {@code @end} once decided; {@code none} without. */
    static String transfers(RaftCluster cluster) {
        List<Transfers.Outcome> outcomes = Transfers.of(cluster.network().trace());
        if (outcomes.isEmpty()) {
            return "none";
        }
        return outcomes.stream().map(outcome -> outcome.leader() + "->" + outcome.transfer().target() + "@"
                + outcome.startedAt().ticks() + ":" + outcome.result().name().toLowerCase(Locale.ROOT)
                + (outcome.endedAt() == null ? "" : "@" + outcome.endedAt().ticks())).collect(Collectors.joining(","));
    }

    /** How many writes the client observed completed. */
    static long completed(RaftCluster cluster) {
        return cluster.network().trace().stream()
                .filter(event -> event instanceof TraceEvent.Observed(_, _, CommandCompleted _)).count();
    }

    /** True while {@code node} leads {@code term}; the scenario crashes it only after the transfer. */
    private static boolean leads(RaftCluster cluster, NodeId node, long term) {
        RaftState state = cluster.node(node).state();
        return state.role() == Role.LEADER && state.term() == term;
    }

    /** True once {@code node} has observed its transfer of {@code term} aborted. */
    private static boolean aborted(RaftCluster cluster, NodeId node, long term) {
        return cluster.network().trace().stream().anyMatch(event -> event instanceof TraceEvent.Observed(
                _, NodeId observer, TransferAborted abort) && observer.equals(node) && abort.term() == term);
    }
}
