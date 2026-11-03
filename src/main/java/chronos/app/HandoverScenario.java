package chronos.app;

import chronos.app.PartitionScenario.Start;
import chronos.consensus.AutoTransfer;
import chronos.consensus.AutoTransferRejected;
import chronos.consensus.ClientCommand;
import chronos.consensus.CommandCompleted;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.Role;
import chronos.consensus.TransferAborted;
import chronos.consensus.TransferLeadership;
import chronos.consensus.Transfers;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.TimeMetric;
import chronos.experiment.Timeline;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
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
 * tick after with a leader) the leader L faces maintenance in one of three {@link Variant}s; since
 * v1.22 (ADR-0033) also with a target the leader chooses, and with the server after L down for
 * {@link #DOWN_TIMEOUTS} minimum election timeouts before the leader of that tick is asked.
 * After a transfer, the leader asked is crashed one tick after it stops leading its term or observes
 * the abort; the abort timer bounds that wait. An automatic request the leader refuses starts no transfer,
 * so it is crashed one tick after the refusal. Every crashed server recovers {@link #RECOVER_AFTER}
 * ticks after that crash, and the run ends {@link #RUN_AFTER} ticks after it. The writes keep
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
    /**
     * ADR-0033: how many minimum election timeouts the server after L has been down when a {@code down-}
     * variant's leader is asked to transfer. Two are enough for the leader to know, on any cluster whose
     * largest link latency and jitter together stay below one (on servers in regions, the far latency; ADR-0035):
     * its last reply has then aged past the leader's window.
     */
    static final long DOWN_TIMEOUTS = 2;

    /** What happens to the leader at the maintenance tick. */
    public enum Variant {
        /** L is asked to transfer its leadership to the server after it. */
        TRANSFER,
        /** L is crashed at once, as without the extension. */
        CRASH,
        /** The server after L is crashed, and L is asked to transfer to it in the same tick. */
        LOST_TARGET,
        /** ADR-0033: L is asked to transfer its leadership to a target it chooses itself. */
        AUTO,
        /**
         * ADR-0033: the server after L is crashed at the maintenance tick, and {@link #DOWN_TIMEOUTS} minimum
         * election timeouts later the leader of that tick is asked to transfer to it.
         */
        DOWN_TARGET,
        /**
         * ADR-0033: the server after L is crashed at the maintenance tick, and {@link #DOWN_TIMEOUTS} minimum
         * election timeouts later the leader of that tick is asked to transfer to a target it chooses itself.
         */
        DOWN_AUTO;

        /**
         * The smallest cluster whose servers left after the maintenance are a majority: three,
         * or five when the target is lost or down too.
         */
        public int minimumNodes() {
            return this == LOST_TARGET || this == DOWN_TARGET || this == DOWN_AUTO ? 5 : 3;
        }

        /** {@code transfer}, {@code crash}, {@code lost-target}, {@code auto}, {@code down-target}, or {@code down-auto}. */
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
            throw new IllegalArgumentException("Expected transfer, crash, lost-target, auto, down-target, or down-auto"
                    + " but got " + label);
        }

        /** True when the leader chooses the target (ADR-0033). */
        boolean automatic() {
            return this == AUTO || this == DOWN_AUTO;
        }

        /** True when the server after L is down from the maintenance tick until it recovers with the leader asked. */
        boolean targetDown() {
            return this == LOST_TARGET || this == DOWN_TARGET || this == DOWN_AUTO;
        }

        /** True when the leader is asked {@link #DOWN_TIMEOUTS} minimum election timeouts after the maintenance tick. */
        boolean askedLater() {
            return this == DOWN_TARGET || this == DOWN_AUTO;
        }
    }

    private HandoverScenario() {}

    /**
     * A finished run: the cluster, its event count, the wait for a leader, the leader asked (and crashed), the
     * server after the leader of the maintenance tick (the named target, or the one that goes down), the
     * client, when the leader was asked, and when it was crashed.
     */
    record Run(RaftCluster cluster, long events, long delay, NodeId leader, NodeId target, NodeId client,
            SimTime askedAt, SimTime crashAt) {}

    /** Runs on the demos' {@link RaftScenario#NODES} servers and {@link RaftScenario#LATENCY}. */
    static Run run(Variant variant, RaftConfig config, NetworkConditions conditions) {
        return run(variant, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    /** Runs the phases in time order; each decision uses only the state reached so far. */
    static Run run(Variant variant, int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        return run(variant, nodes, Mesh.uniform(latency), config, conditions);
    }

    /** Like the other, on {@code mesh}: one latency for every link, or regions for the servers (ADR-0035). */
    static Run run(Variant variant, int nodes, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        if (nodes < variant.minimumNodes()) {
            throw new IllegalArgumentException(NAME + "-" + variant.label() + " needs at least " + variant.minimumNodes()
                    + " nodes, not " + nodes);
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        NodeId client = new NodeId(nodes + 1);
        var cluster = RaftCluster.withClients(RaftScenario.topology(mesh, nodes, 1), config, conditions, Map.of(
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
        if (variant.targetDown()) {
            network.scheduleCrash(at, target);
        }
        if (variant.askedLater()) {
            // ADR-0033: the leader of the asking tick is asked once the down server's last reply has aged past its
            // window; under loss it may no longer be L.
            SimTime asked = at.plus(DOWN_TIMEOUTS * config.electionTimeoutMin());
            Start later = PartitionScenario.runToFirstLeader(cluster, asked, asked.plus(RUN_AFTER));
            events += later.events();
            at = later.at();
            leader = cluster.currentLeader().orElseThrow();
        }
        SimTime askedAt = at;
        SimTime crashAt = at;
        if (variant != Variant.CRASH) {
            network.scheduleInput(at, leader, variant.automatic() ? new AutoTransfer() : new TransferLeadership(target));
            events += network.runUntil(at, RaftScenario.EVENT_BUDGET);
            while (leads(cluster, leader) && !aborted(cluster) && !refused(cluster)) {
                crashAt = crashAt.plus(1);
                events += network.runUntil(crashAt, RaftScenario.EVENT_BUDGET);
            }
            crashAt = crashAt.plus(1);
        }
        network.scheduleCrash(crashAt, leader);
        SimTime recoverAt = crashAt.plus(RECOVER_AFTER);
        network.scheduleRecover(recoverAt, leader);
        if (variant.targetDown()) {
            network.scheduleRecover(recoverAt, target);
        }
        events += network.runUntil(crashAt.plus(RUN_AFTER), RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, start.delay(MAINTENANCE_AT), leader, target, client, askedAt, crashAt);
    }

    /** The trace, per-node states, and a summary: the maintenance, the transfer, the cost, and the monitor result. */
    public static List<String> render(Variant variant, RaftConfig config, NetworkConditions conditions) {
        return render(variant, Mesh.uniform(RaftScenario.LATENCY), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    public static List<String> render(Variant variant, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        Run run = run(variant, RaftScenario.NODES, mesh, config, conditions);
        RaftCluster cluster = run.cluster();
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + variant.label(), config, mesh), cluster, run.events());
        var network = cluster.network();
        var timeline = Timeline.of(network.trace(), cluster.members(), network.now().ticks(),
                cluster.config().electionTimeoutMin());
        lines.add("# handover variant=" + variant.label() + (run.delay() > 0 ? " delay=" + run.delay() : "")
                + (variant.askedLater() ? " down=" + run.target() + "@" + MAINTENANCE_AT.plus(run.delay()).ticks() : "")
                + " maintenance=" + run.leader() + "@" + run.askedAt().ticks()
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

    /**
     * True while {@code node} leads. Checked every tick: a leader that steps down cannot lead
     * again within the same tick, so this is the term it led at the maintenance.
     */
    private static boolean leads(RaftCluster cluster, NodeId node) {
        return cluster.node(node).state().role() == Role.LEADER;
    }

    /** True once an automatic request was refused (ADR-0033): no transfer started, so there is no abort to wait for. */
    private static boolean refused(RaftCluster cluster) {
        return cluster.network().trace().stream()
                .anyMatch(event -> event instanceof TraceEvent.Observed(_, _, AutoTransferRejected _));
    }

    /** True once the transfer has been aborted; the scenario starts only one. */
    private static boolean aborted(RaftCluster cluster) {
        return cluster.network().trace().stream()
                .anyMatch(event -> event instanceof TraceEvent.Observed(_, _, TransferAborted _));
    }
}
