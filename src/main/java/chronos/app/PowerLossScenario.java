package chronos.app;

import chronos.consensus.CommandCompleted;
import chronos.consensus.DiskRestored;
import chronos.consensus.EntryApplied;
import chronos.consensus.RaftClient;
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
import java.util.Map;
import java.util.TreeMap;

/**
 * v1.27 demonstration (ADR-0038): every server loses power at once and comes back, so whatever their disks had not
 * synced is gone. Five servers with a disk ({@link #DISK} ticks to sync unless the configuration names another) and a
 * client on a sixth node (on other sizes, the node after the servers) that sends {@link ClientScenario#COMMANDS},
 * exactly once, from {@link ClientScenario#START_AT}. The power fails one tick after a moment the variant names, or at
 * {@link #DEADLINE} if that moment has not come by then; every server crashes then and recovers {@link #OFF} ticks
 * later; the run ends at {@link #HORIZON}.
 * <ul>
 *   <li>{@link Variant#WRITES}: the moment the leader applies the third command. A server that answers before it
 *       persists has acknowledged entries its disk may not hold yet, so the cluster can lose a committed entry and
 *       apply another at its index.</li>
 *   <li>{@link Variant#ELECTION}: the moment the first leader is observed. Its voters may not have synced their votes
 *       yet, so after the restart they can vote again in that term and elect a second leader of it.</li>
 * </ul>
 * A server that persists before it answers loses only what it has told nobody.
 */
public final class PowerLossScenario {
    public static final String NAME = "raft-power-loss";
    /** A majority must survive the restart with every committed entry, so a cluster of 3 at least. */
    static final int MINIMUM_NODES = 3;
    /** The demo's disk: ticks from a server's first unsynced write to the sync that makes it durable. */
    public static final int DISK = 4;
    /** Ticks without power. */
    static final long OFF = 20;
    static final SimTime DEADLINE = new SimTime(150);
    public static final SimTime HORIZON = new SimTime(300);
    /** The command whose application by the leader cuts the power in {@link Variant#WRITES}: the third. */
    static final int CUT_COMMAND = 2;

    /** The moment after which the power fails. */
    public enum Variant {
        WRITES, ELECTION;

        public String label() {
            return name().toLowerCase(Locale.ROOT);
        }

        static Variant parse(String text) {
            for (Variant variant : values()) {
                if (variant.label().equals(text)) {
                    return variant;
                }
            }
            throw new IllegalArgumentException("Expected writes or election but got " + text);
        }
    }

    private PowerLossScenario() {}

    /** A finished run: the cluster, its event count, the client's node, and the ticks the power failed and returned. */
    record Run(RaftCluster cluster, long events, NodeId client, SimTime off, SimTime on) {}

    /** The configuration with the demo's disk unless it names one. */
    static RaftConfig withDisk(RaftConfig config) {
        return config.diskDelay() > 0 ? config : config.withDiskDelay(DISK);
    }

    /** Runs the phases in time order on {@code mesh}; each decision uses only the state reached so far. */
    static Run run(Variant variant, int nodes, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + " needs at least " + MINIMUM_NODES + " nodes, not " + nodes);
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        NodeId client = new NodeId(nodes + 1);
        var cluster = RaftCluster.withClients(RaftScenario.topology(mesh, nodes, 1), withDisk(config), conditions,
                Map.of(client, new RaftClient(servers, ClientScenario.COMMANDS, RaftClient.Mode.EXACTLY_ONCE,
                        ClientScenario.START_AT.ticks(), ClientScenario.TIMEOUT)));
        var network = cluster.network();
        long events = 0;
        SimTime tick = SimTime.ZERO;
        while (tick.compareTo(DEADLINE) < 0 && !reached(variant, cluster)) {
            tick = tick.plus(1);
            events += network.runUntil(tick, RaftScenario.EVENT_BUDGET);
        }
        SimTime off = tick.plus(1);
        SimTime on = off.plus(OFF);
        for (NodeId server : servers) {
            network.scheduleCrash(off, server);
            network.scheduleRecover(on, server);
        }
        events += network.runUntil(HORIZON, RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, client, off, on);
    }

    /** Whether the variant's moment has come: the third command applied by a leader, or a leader observed. */
    private static boolean reached(Variant variant, RaftCluster cluster) {
        return switch (variant) {
            case ELECTION -> cluster.currentLeader().isPresent();
            case WRITES -> cluster.network().trace().stream().anyMatch(event ->
                    event instanceof TraceEvent.Observed(_, NodeId node, EntryApplied applied)
                            && applied.command().equals(ClientScenario.COMMANDS.get(CUT_COMMAND))
                            && cluster.currentLeader().map(node::equals).orElse(false));
        };
    }

    /** The trace, per-node states, and a summary: the power cut, the writes lost, each command's fate, the monitor. */
    public static List<String> render(Variant variant, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        Run run = run(variant, RaftScenario.NODES, mesh, config, conditions);
        RaftConfig used = run.cluster().config();
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + variant.label(), used, mesh), run.cluster(),
                run.events());
        var fates = new ArrayList<String>();
        for (String command : ClientScenario.COMMANDS) {
            fates.add(command + ":" + ClientScenario.outcome(run.cluster(), command) + ":executed="
                    + ClientScenario.executions(run.cluster(), command));
        }
        lines.add("# power-loss variant=" + variant.label() + " disk=" + used.diskDelay()
                + " persist=" + (used.persistLater() ? "later" : "first") + (used.tornWrites() ? " torn=on" : "")
                + " off=" + run.off().ticks() + " on=" + run.on().ticks()
                + " lost=" + lost(run.cluster()) + " acknowledged=" + acknowledged(run.cluster())
                + " commands=" + String.join(",", fates)
                + " leaders=" + RaftReport.leaders(run.cluster())
                + " converged=" + (run.cluster().converged() ? "yes" : "no")
                + " " + RaftReport.invariants(run.cluster()));
        return List.copyOf(lines);
    }

    /** Each server's writes lost at the restart, as {@code n1:2,n3:5}, or {@code none}. */
    static String lost(RaftCluster cluster) {
        var lost = new TreeMap<NodeId, Integer>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(_, NodeId node, DiskRestored restored) && restored.lost() > 0) {
                lost.merge(node, restored.lost(), Integer::sum);
            }
        }
        if (lost.isEmpty()) {
            return "none";
        }
        var parts = new ArrayList<String>();
        lost.forEach((node, count) -> parts.add(node + ":" + count));
        return String.join(",", parts);
    }

    /** How many commands the client heard succeed. */
    static long acknowledged(RaftCluster cluster) {
        return cluster.network().trace().stream()
                .filter(event -> event instanceof TraceEvent.Observed(_, _, CommandCompleted _)).count();
    }
}
