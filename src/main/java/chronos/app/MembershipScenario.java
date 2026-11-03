package chronos.app;

import chronos.app.PartitionScenario.Start;
import chronos.consensus.AddServer;
import chronos.consensus.CatchUp;
import chronos.consensus.CatchUpStarted;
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
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.network.TraceEvent;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.Optional;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * v1.10 demonstration (ADR-0021) of membership changes, one server at a time (Ongaro 2014,
 * chapter 4). The servers and a writer client on the node after them, handed a write every
 * {@link #WRITE_EVERY} ticks from {@link #WRITES_FROM}. At {@link #REQUEST_AT} (or the first tick
 * after with a leader) the leader L is asked to change the membership, in one of the
 * {@link Variant}s, and the run ends {@link #RUN_AFTER} ticks after the request. The writes keep
 * their ticks whatever happens. Since v1.21 (ADR-0032) three more variants catch a spare up ahead
 * of its addition, or replace every member but L, step by step or in one joint change (§4.3).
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
    /** ADR-0032: how long before its addition {@link Variant#ADD_AHEAD} catches the spare up. */
    static final long AHEAD = 100;
    /** ADR-0032: how long a replacement waits on an unresolved change before handing it again. */
    static final long STEP_RETRY = 40;

    /** The change L is asked to make. */
    public enum Variant {
        /** The last server starts as a spare, outside the membership, and L is asked to add it. */
        ADD,
        /** L is asked to remove the member after it, which keeps running and stops hearing from L. */
        REMOVE,
        /** L is asked to remove itself. */
        REMOVE_LEADER,
        /**
         * ADR-0032: like {@link #ADD}, but L is first asked to catch the spare up ahead, and the leader
         * {@link #AHEAD} ticks later to add it.
         */
        ADD_AHEAD,
        /**
         * ADR-0032: the last (n - 1) / 2 servers start as spares; L keeps its place and every other member is
         * replaced by the spares, one server at a time: each addition, then each removal, handed to the
         * leader of the moment once the step before has committed. A removed server is shut down once its
         * removal commits (§4.1). A step aborted, or refused and not resolved, is handed again.
         */
        REPLACE,
        /** ADR-0032: the same replacement in one joint change (§4.3), handed again in the same way. */
        REPLACE_JOINT;

        /**
         * {@code add}, {@code remove}, {@code remove-leader}, {@code add-ahead}, {@code replace}, or
         * {@code replace-joint}.
         */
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
            throw new IllegalArgumentException("Expected add, remove, remove-leader, add-ahead, replace, or"
                    + " replace-joint but got " + label);
        }
    }

    private MembershipScenario() {}

    /**
     * A finished run: the cluster, its event count, the wait for a leader, the leader, its change, and when it
     * was asked; for {@link Variant#REPLACE}, the first step.
     */
    record Run(RaftCluster cluster, long events, long delay, NodeId leader, MembershipChange change, SimTime at) {}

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
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + "-" + variant.label() + " needs at least " + MINIMUM_NODES
                    + " nodes, not " + nodes);
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        List<NodeId> spares = switch (variant) {
            case ADD, ADD_AHEAD -> List.of(servers.getLast());
            case REPLACE, REPLACE_JOINT -> List.copyOf(servers.subList(nodes - (nodes - 1) / 2, nodes));
            case REMOVE, REMOVE_LEADER -> List.of();
        };
        var members = new ArrayList<>(servers);
        members.removeAll(spares);
        NodeId client = new NodeId(nodes + 1);
        var cluster = RaftCluster.withSpares(RaftScenario.topology(mesh, nodes, 1), config, conditions, Map.of(
                client, new RaftClient(servers, List.of(), RaftClient.Mode.EXACTLY_ONCE, WRITES_FROM.ticks(), TIMEOUT)),
                spares);
        var network = cluster.network();
        for (int write = 0; write < WRITES; write++) {
            network.scheduleInput(WRITES_FROM.plus(write * WRITE_EVERY), client, new ClientCommand("x=" + (write + 1)));
        }
        Start start = PartitionScenario.runToFirstLeader(cluster, REQUEST_AT, REQUEST_AT.plus(RUN_AFTER));
        NodeId leader = cluster.currentLeader().orElseThrow();
        var target = new TreeSet<NodeId>(spares);
        target.add(leader);
        MembershipChange change = switch (variant) {
            case ADD, ADD_AHEAD -> new AddServer(spares.getFirst());
            case REMOVE -> new RemoveServer(members.get((members.indexOf(leader) + 1) % members.size()));
            case REMOVE_LEADER -> new RemoveServer(leader);
            case REPLACE -> new AddServer(spares.getFirst());
            case REPLACE_JOINT -> new JointChange(Membership.of(target));
        };
        long events = start.events();
        if (variant == Variant.ADD_AHEAD) {
            network.scheduleInput(start.at(), leader, new CatchUp(spares.getFirst()));
            Start added = PartitionScenario.runToFirstLeader(cluster, start.at().plus(AHEAD),
                    start.at().plus(AHEAD + RUN_AFTER));
            events += added.events();
            network.scheduleInput(added.at(), cluster.currentLeader().orElseThrow(), change);
            events += network.runUntil(added.at().plus(RUN_AFTER), RaftScenario.EVENT_BUDGET);
            return new Run(cluster, events, start.delay(REQUEST_AT), leader, change, added.at());
        }
        if (variant == Variant.REPLACE || variant == Variant.REPLACE_JOINT) {
            events += replace(cluster, variant == Variant.REPLACE, members, Membership.of(target), start.at(),
                    start.at().plus(RUN_AFTER));
            return new Run(cluster, events, start.delay(REQUEST_AT), leader, change, start.at());
        }
        network.scheduleInput(start.at(), leader, change);
        events += network.runUntil(start.at().plus(RUN_AFTER), RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, start.delay(REQUEST_AT), leader, change, start.at());
    }

    /**
     * ADR-0032: runs tick by tick from {@code from} to {@code end}, handing the leader of the moment the next
     * change towards {@code target}: with {@code stepwise}, a single-server step (additions first, in node order,
     * then removals), else one joint change to {@code target}. A change is handed again once it is resolved:
     * the committed membership changed to a simple one, the change was aborted, or {@link #STEP_RETRY} ticks
     * passed (after a refusal, or with no answer). A member of {@code old} outside the committed membership is
     * shut down the next tick (§4.1).
     */
    private static long replace(RaftCluster cluster, boolean stepwise, List<NodeId> old, Membership target,
            SimTime from, SimTime end) {
        var network = cluster.network();
        long events = 0;
        SimTime handed = null;
        Membership handedFrom = null;
        int traced = network.trace().size();
        for (SimTime now = from; now.compareTo(end) < 0; now = now.plus(1)) {
            if (now.compareTo(from) > 0) {
                events += network.runUntil(now, RaftScenario.EVENT_BUDGET);
            }
            Membership committed = cluster.committedMembership();
            for (NodeId server : old) {
                if (!committed.contains(server) && !network.isCrashed(server)) {
                    network.scheduleCrash(now.plus(1), server);
                }
            }
            var trace = network.trace();
            boolean aborted = false;
            for (int i = traced; i < trace.size(); i++) {
                if (trace.get(i) instanceof TraceEvent.Observed(_, _, MembershipChangeAborted _)) {
                    aborted = true;
                }
            }
            traced = trace.size();
            if (committed.equals(target)) {
                continue;
            }
            boolean resolved = handed == null || aborted || (!committed.equals(handedFrom) && !committed.isJoint())
                    || now.ticks() - handed.ticks() >= STEP_RETRY;
            Optional<NodeId> leader = cluster.currentLeader();
            if (resolved && leader.isPresent()) {
                handed = now;
                handedFrom = committed;
                network.scheduleInput(now, leader.get(), stepwise ? step(committed, target) : new JointChange(target));
            }
        }
        return events + network.runUntil(end, RaftScenario.EVENT_BUDGET);
    }

    /** The next single-server step from {@code committed} to {@code target}: an addition first, else a removal. */
    private static MembershipChange step(Membership committed, Membership target) {
        Optional<NodeId> missing = target.members().stream().filter(server -> !committed.contains(server)).findFirst();
        return missing.<MembershipChange>map(AddServer::new).orElseGet(() -> new RemoveServer(
                committed.members().stream().filter(server -> !target.contains(server)).findFirst().orElseThrow()));
    }

    /** The trace, per-node states, and a summary: the request, how the change went, its cost, and the monitor result. */
    public static List<String> render(Variant variant, RaftConfig config, NetworkConditions conditions) {
        return render(variant, Mesh.uniform(RaftScenario.LATENCY), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    public static List<String> render(Variant variant, Mesh mesh, RaftConfig config, NetworkConditions conditions) {
        Run run = run(variant, RaftScenario.NODES, mesh, config, conditions);
        RaftCluster cluster = run.cluster();
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + variant.label(), config, mesh), cluster, run.events());
        var scenarioRun = new ScenarioRun(cluster, run.events());
        var metrics = RunMetrics.of(scenarioRun);
        lines.add("# membership variant=" + variant.label() + (run.delay() > 0 ? " delay=" + run.delay() : "")
                + " request=" + label(run.change()) + "@" + run.at().ticks()
                + (variant == Variant.ADD_AHEAD ? " ahead=" + ahead(cluster) : "")
                + " changes=" + changes(cluster)
                + (variant == Variant.REPLACE || variant == Variant.REPLACE_JOINT ? " stopped=" + stopped(cluster) : "")
                + " membership=" + cluster.committedMembership()
                + " unavailable=" + Timeline.of(scenarioRun).metric(TimeMetric.UNAVAILABLE_TICKS).orElseThrow()
                + " final-term=" + metrics.get(Metric.FINAL_TERM).orElseThrow()
                + " writes=" + HandoverScenario.completed(cluster) + "/" + WRITES
                + " leaders=" + RaftReport.leaders(cluster)
                + " converged=" + (cluster.converged() ? "yes" : "no")
                + " " + RaftReport.invariants(cluster));
        return List.copyOf(lines);
    }

    /** ADR-0032: each catch-up ahead, {@code leader:server@tick}; {@code none} without one. */
    static String ahead(RaftCluster cluster) {
        var started = new ArrayList<String>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Observed(SimTime time, NodeId node, CatchUpStarted catchUp)) {
                started.add(node + ":" + catchUp.server() + "@" + time.ticks());
            }
        }
        return started.isEmpty() ? "none" : String.join(",", started);
    }

    /** ADR-0032: each server shut down, {@code server@tick}; {@code none} without one. */
    static String stopped(RaftCluster cluster) {
        var stopped = new ArrayList<String>();
        for (TraceEvent event : cluster.network().trace()) {
            if (event instanceof TraceEvent.Crashed(SimTime time, NodeId node)) {
                stopped.add(node + "@" + time.ticks());
            }
        }
        return stopped.isEmpty() ? "none" : String.join(",", stopped);
    }

    /** {@code add-n4}, {@code remove-n2}, or {@code joint-n1+n4+n5} (ADR-0032). */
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
