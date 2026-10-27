package chronos.app;

import chronos.app.PartitionScenario.Start;
import chronos.consensus.AddServer;
import chronos.consensus.ClientCommand;
import chronos.consensus.JointChange;
import chronos.consensus.Membership;
import chronos.consensus.MembershipChange;
import chronos.consensus.MembershipChangeAborted;
import chronos.consensus.MembershipChangeCommitted;
import chronos.consensus.MembershipChangeRejected;
import chronos.consensus.MembershipChangeStarted;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.RemoveServer;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.experiment.TimeMetric;
import chronos.experiment.Timeline;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.TreeMap;

/**
 * v1.10 demonstration (ADR-0021) of membership changes, one server at a time (Ongaro 2014,
 * chapter 4). The servers and a writer client on the node after them, handed a write every
 * {@link #WRITE_EVERY} ticks from {@link #WRITES_FROM}. At {@link #REQUEST_AT} (or the first tick
 * after with a leader) the leader L is asked to change the membership, in one of three
 * {@link Variant}s, and the run ends {@link #RUN_AFTER} ticks after the request. The writes keep
 * their ticks whatever happens.
 */
public final class MembershipScenario {
    public static final String NAME = "raft-membership";
    public static final SimTime WRITES_FROM = new SimTime(40);
    static final long WRITE_EVERY = 10;
    static final int WRITES = 30;
    public static final SimTime REQUEST_AT = new SimTime(60);
    static final long RUN_AFTER = 300;
    static final long TIMEOUT = 20;
    /** The smallest cluster: with fewer servers, a removal leaves a single member. */
    static final int MINIMUM_NODES = 3;

    /** The change L is asked to make. */
    public enum Variant {
        /** The last server starts as a spare, outside the membership, and L is asked to add it. */
        ADD,
        /** L is asked to remove the member after it, which keeps running and stops hearing from L. */
        REMOVE,
        /** L is asked to remove itself. */
        REMOVE_LEADER;

        /** {@code add}, {@code remove}, or {@code remove-leader}. */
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
            throw new IllegalArgumentException("Expected add, remove, or remove-leader but got " + label);
        }
    }

    private MembershipScenario() {}

    /** A finished run: the cluster, its event count, the wait for a leader, the leader, its change, and when it was asked. */
    record Run(RaftCluster cluster, long events, long delay, NodeId leader, MembershipChange change, SimTime at) {}

    /** Runs on the demos' {@link RaftScenario#NODES} servers and {@link RaftScenario#LATENCY}. */
    static Run run(Variant variant, RaftConfig config, NetworkConditions conditions) {
        return run(variant, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    /** Runs the phases in time order; each decision uses only the state reached so far. */
    static Run run(Variant variant, int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + "-" + variant.label() + " needs at least " + MINIMUM_NODES
                    + " nodes, not " + nodes);
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        List<NodeId> spares = variant == Variant.ADD ? List.of(servers.getLast()) : List.of();
        var members = new ArrayList<>(servers);
        members.removeAll(spares);
        NodeId client = new NodeId(nodes + 1);
        var cluster = RaftCluster.withSpares(Topology.fullMesh(nodes + 1, latency), config, conditions, Map.of(
                client, new RaftClient(servers, List.of(), RaftClient.Mode.EXACTLY_ONCE, WRITES_FROM.ticks(), TIMEOUT)),
                spares);
        var network = cluster.network();
        for (int write = 0; write < WRITES; write++) {
            network.scheduleInput(WRITES_FROM.plus(write * WRITE_EVERY), client, new ClientCommand("x=" + (write + 1)));
        }
        Start start = PartitionScenario.runToFirstLeader(cluster, REQUEST_AT, REQUEST_AT.plus(RUN_AFTER));
        NodeId leader = cluster.currentLeader().orElseThrow();
        MembershipChange change = switch (variant) {
            case ADD -> new AddServer(spares.getFirst());
            case REMOVE -> new RemoveServer(members.get((members.indexOf(leader) + 1) % members.size()));
            case REMOVE_LEADER -> new RemoveServer(leader);
        };
        network.scheduleInput(start.at(), leader, change);
        long events = start.events() + network.runUntil(start.at().plus(RUN_AFTER), RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, start.delay(REQUEST_AT), leader, change, start.at());
    }

    /** The trace, per-node states, and a summary: the request, how the change went, its cost, and the monitor result. */
    public static List<String> render(Variant variant, RaftConfig config, NetworkConditions conditions) {
        Run run = run(variant, config, conditions);
        RaftCluster cluster = run.cluster();
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + variant.label(), config), cluster, run.events());
        var scenarioRun = new ScenarioRun(cluster, run.events());
        var metrics = RunMetrics.of(scenarioRun);
        lines.add("# membership variant=" + variant.label() + (run.delay() > 0 ? " delay=" + run.delay() : "")
                + " request=" + label(run.change()) + "@" + run.at().ticks()
                + " changes=" + changes(cluster)
                + " membership=" + cluster.committedMembership()
                + " unavailable=" + Timeline.of(scenarioRun).metric(TimeMetric.UNAVAILABLE_TICKS).orElseThrow()
                + " final-term=" + metrics.get(Metric.FINAL_TERM).orElseThrow()
                + " writes=" + HandoverScenario.completed(cluster) + "/" + WRITES
                + " leaders=" + RaftReport.leaders(cluster)
                + " converged=" + (cluster.converged() ? "yes" : "no")
                + " " + RaftReport.invariants(cluster));
        return List.copyOf(lines);
    }

    /** {@code add-n4}, {@code remove-n2}, or {@code joint-n1+n4+n5}. */
    static String label(MembershipChange change) {
        return switch (change) {
            case AddServer(NodeId server) -> "add-" + server;
            case RemoveServer(NodeId server) -> "remove-" + server;
            case JointChange(Membership target) -> "joint-" + String.join("+",
                    target.members().stream().map(NodeId::toString).toList());
        };
    }

    /**
     * Each change in trace order: {@code leader:change@start} and how it ended,
     * {@code :committed@tick}, {@code :aborted-reason@tick}, or nothing while open; a refused
     * request as {@code node:change:rejected-reason@tick}; {@code none} without either.
     */
    static String changes(RaftCluster cluster) {
        var changes = new ArrayList<String>();
        // The position in changes of each term's open change; a term has one leader making one change at a time.
        var open = new TreeMap<Long, Integer>();
        for (TraceEvent event : cluster.network().trace()) {
            switch (event) {
                case TraceEvent.Observed(SimTime time, NodeId node, MembershipChangeStarted started) -> {
                    open.put(started.term(), changes.size());
                    changes.add(node + ":" + label(started.change()) + "@" + time.ticks());
                }
                case TraceEvent.Observed(SimTime time, _, MembershipChangeCommitted committed) -> {
                    int position = open.remove(committed.term());
                    changes.set(position, changes.get(position) + ":committed@" + time.ticks());
                }
                case TraceEvent.Observed(SimTime time, _, MembershipChangeAborted aborted) -> {
                    int position = open.remove(aborted.term());
                    changes.set(position, changes.get(position) + ":aborted-" + reason(aborted.reason().name()) + "@"
                            + time.ticks());
                }
                case TraceEvent.Observed(SimTime time, NodeId node, MembershipChangeRejected rejected) ->
                        changes.add(node + ":" + label(rejected.change()) + ":rejected-"
                                + reason(rejected.reason().name()) + "@" + time.ticks());
                default -> { }
            }
        }
        return changes.isEmpty() ? "none" : String.join(",", changes);
    }

    private static String reason(String name) {
        return name.toLowerCase(Locale.ROOT).replace('_', '-');
    }
}
