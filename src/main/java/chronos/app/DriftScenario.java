package chronos.app;

import chronos.consensus.ClientCommand;
import chronos.consensus.ClientPolicy;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import java.util.ArrayList;
import java.util.List;
import java.util.TreeMap;

/**
 * v1.13 demonstration (ADR-0024) of lease-based reads and a clock that drifts (Ongaro 2014,
 * §6.4.1): servers with a lease bound, a writer and a reader numbered after them, both
 * exactly-once with a retry timeout of {@link #TIMEOUT}. Every fault and input happens at a fixed
 * tick:
 * <ul>
 *   <li>the writer is handed {@code x=1} at t=50, {@code x=2} at t=90, and {@code x=3} at t=150;</li>
 *   <li>the reader is handed {@code ?x} at t=55, every ten ticks from t=85 to t=195, and at t=215
 *       and t=235;</li>
 *   <li>at {@link #CUT_AT} the server leading then (n1 if none leads) is cut off with the reader, and
 *       its clock runs at the demo's rate from then on; the cut heals at {@link #HEAL_AT}.</li>
 * </ul>
 * Only the fault's target depends on the run. The run ends at {@link #HORIZON}. A configuration
 * without a vote rule gets the vote lease, and one without a lease bound gets {@link #BOUND}.
 */
public final class DriftScenario {
    public static final String NAME = "raft-drift";
    /** The assumed drift bound unless a configuration names one: no clock 1.1 times as fast as another. */
    public static final int BOUND = 1100;
    /** The cut-off leader's clock rates the catalog runs, in parts per thousand: exact, inside the bound, and beyond it. */
    public static final List<Integer> RATES = List.of(1000, 950, 500, 250, 100);
    /** The read modes the catalog runs: ReadIndex, and lease reads. */
    public static final List<ReadMode> MODES = List.of(ReadMode.READ_INDEX, ReadMode.LEASE);
    public static final SimTime CUT_AT = new SimTime(80);
    public static final SimTime HEAL_AT = new SimTime(200);
    public static final SimTime HORIZON = new SimTime(300);
    static final long TIMEOUT = 20;
    static final long START = 40;
    static final int MINIMUM_NODES = 3;
    static final List<Long> WRITES_AT = List.of(50L, 90L, 150L);
    static final List<Long> READS_AT = reads();

    private DriftScenario() {}

    private static List<Long> reads() {
        var ticks = new ArrayList<Long>(List.of(55L));
        for (long tick = 85; tick <= 195; tick += 10) {
            ticks.add(tick);
        }
        ticks.addAll(List.of(215L, 235L));
        return List.copyOf(ticks);
    }

    /** A finished run: the cluster, its event count, the server cut off, the writer, and the reader. */
    record Run(RaftCluster cluster, long events, NodeId cutOff, NodeId writer, NodeId reader) {}

    /** {@code config} with the vote lease if it has no vote rule, and {@link #BOUND} if it has no lease bound. */
    static RaftConfig leasing(RaftConfig config) {
        RaftConfig voting = config.voteLease() || config.preVote() ? config : config.withVoteLease(true);
        return voting.leaseBound() > 0 ? voting : voting.withLeaseBound(BOUND);
    }

    /** Runs on the demos' {@link RaftScenario#NODES} servers and {@link RaftScenario#LATENCY}. */
    static Run run(ReadMode reads, int rate, RaftConfig config, NetworkConditions conditions) {
        return run(reads, rate, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    /** Runs with {@link #leasing(RaftConfig)} of {@code config}. */
    static Run run(ReadMode reads, int rate, int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + " needs at least " + MINIMUM_NODES + " nodes, not " + nodes);
        }
        if (reads != ReadMode.READ_INDEX && reads != ReadMode.LEASE) {
            throw new IllegalArgumentException(NAME + " reads by ReadIndex or under a lease, not " + reads.label());
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        NodeId writer = new NodeId(nodes + 1);
        NodeId reader = new NodeId(nodes + 2);
        var clients = new TreeMap<NodeId, RaftClient>();
        clients.put(writer, new RaftClient(servers, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, START,
                TIMEOUT)));
        clients.put(reader, new RaftClient(servers, List.of(), ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, START,
                TIMEOUT).withReads(reads)));
        var cluster = RaftCluster.withClients(Topology.fullMesh(nodes + clients.size(), latency), leasing(config),
                conditions, clients);
        var network = cluster.network();
        for (int i = 0; i < WRITES_AT.size(); i++) {
            network.scheduleInput(new SimTime(WRITES_AT.get(i)), writer, new ClientCommand("x=" + (i + 1)));
        }
        for (long tick : READS_AT) {
            network.scheduleInput(new SimTime(tick), reader, new ClientCommand("?x"));
        }
        long events = network.runUntil(new SimTime(CUT_AT.ticks() - 1), RaftScenario.EVENT_BUDGET);
        NodeId cutOff = cluster.currentLeader().orElse(servers.getFirst());
        network.schedulePartition(CUT_AT, List.of(cutOff, reader));
        network.scheduleClockRate(CUT_AT, cutOff, rate);
        network.scheduleHeal(HEAL_AT);
        events += network.runUntil(HORIZON, RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, cutOff, writer, reader);
    }

    /**
     * The trace, per-node states, and a summary: whom the cut took, the reads answered under a
     * lease, by ReadIndex, and stale, and the writes.
     */
    public static List<String> render(ReadMode reads, int rate, RaftConfig config, NetworkConditions conditions) {
        Run run = run(reads, rate, config, conditions);
        RaftCluster cluster = run.cluster();
        RaftConfig used = leasing(config);
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + reads.label() + "-" + rate, used), cluster, run.events());
        var metrics = RunMetrics.of(new ScenarioRun(cluster, run.events()));
        var writes = new ArrayList<String>();
        for (int i = 1; i <= WRITES_AT.size(); i++) {
            writes.add("x=" + i + ":" + ClientScenario.outcome(cluster, "x=" + i));
        }
        lines.add("# drift reads=" + reads.label() + " rate=" + rate + " bound=" + used.leaseBound()
                + " lease=" + used.leaseTicks() + " cut=" + run.cutOff()
                + " reads=" + metrics.get(Metric.CLIENT_READS).orElseThrow()
                + " under-lease=" + metrics.get(Metric.LEASE_READS).orElseThrow()
                + " fallbacks=" + metrics.get(Metric.LEASE_FALLBACKS).orElseThrow()
                + " stale=" + metrics.get(Metric.STALE_READS).orElseThrow()
                + " writes=" + String.join(",", writes)
                + " leaders=" + RaftReport.leaders(cluster)
                + " converged=" + (cluster.converged() ? "yes" : "no")
                + " " + RaftReport.invariants(cluster));
        return List.copyOf(lines);
    }
}
