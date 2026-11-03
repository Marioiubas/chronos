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
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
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
 *
 * <p>Since ADR-0029 the fault may instead change every other server's clock ({@code clock=followers},
 * {@link Clock#FOLLOWERS}), and it scales the clock it finds: each named clock runs RATE/1000 times as
 * fast as before, which with exact clocks is RATE itself. Under seeded drift a RATE of 1000 changes no
 * clock.
 */
public final class DriftScenario {
    public static final String NAME = "raft-drift";
    /** The assumed drift bound unless a configuration names one: no clock 1.1 times as fast as another. */
    public static final int BOUND = 1100;
    /** The cut-off leader's clock rates the catalog runs, in parts per thousand: exact, inside the bound, and beyond it. */
    public static final List<Integer> RATES = List.of(1000, 950, 500, 250, 100);
    /** The read modes the catalog runs: ReadIndex, and lease reads. */
    public static final List<ReadMode> MODES = List.of(ReadMode.READ_INDEX, ReadMode.LEASE);
    /** The followers' clock rates the catalog runs (ADR-0029): at the bound, twice, and four times true time. */
    public static final List<Integer> FOLLOWER_RATES = List.of(1100, 2000, 4000);

    /** Whose clock the fault at the cut changes (ADR-0029): the server cut off, or every other server. */
    public enum Clock {
        LEADER, FOLLOWERS;

        /** The name the command line and the catalog use, for example {@code followers}. */
        public String label() {
            return name().toLowerCase(Locale.ROOT);
        }

        /** The clock named {@code label}, {@code leader} or {@code followers}; fails for any other text. */
        public static Clock parse(String label) {
            for (Clock clock : values()) {
                if (clock.label().equals(label)) {
                    return clock;
                }
            }
            throw new IllegalArgumentException("Expected clock=leader or clock=followers, not " + label);
        }
    }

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

    /**
     * Fails unless {@code rate} / 1000 of every clock rate the drift can draw, up to {@code 1000 + maxDrift}, stays
     * within 1 to 4000 per thousand (ADR-0029): the fault scales the rate it finds. The command line checks it before
     * anything runs; a plan that pairs such a rate with such a drift fails at its first such run, before any output.
     */
    static void requireRate(int rate, int maxDrift) {
        long fastest = (long) rate * (1000 + maxDrift) / 1000;
        if (rate < 1 || fastest > 4000) {
            throw new IllegalArgumentException("A rate of " + rate + " under drift " + maxDrift
                    + " could run a clock at " + fastest + " per thousand, beyond 1 to 4000");
        }
    }

    /** Runs on the demos' {@link RaftScenario#NODES} servers and {@link RaftScenario#LATENCY}, the leader's clock changed. */
    static Run run(ReadMode reads, int rate, RaftConfig config, NetworkConditions conditions) {
        return run(reads, Clock.LEADER, rate, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    /** Runs with the leader's clock changed at the cut, as before ADR-0029. */
    static Run run(ReadMode reads, int rate, int nodes, long latency, RaftConfig config, NetworkConditions conditions) {
        return run(reads, Clock.LEADER, rate, nodes, latency, config, conditions);
    }

    /**
     * Runs with {@link #leasing(RaftConfig)} of {@code config}. At the cut each clock {@code clock} names runs
     * {@code rate} / 1000 times as fast as before, rounded down and at least 1 (ADR-0029): with exact clocks, at
     * {@code rate} itself. Fails before anything runs if the drift could push a clock beyond 4000 per thousand.
     */
    static Run run(ReadMode reads, Clock clock, int rate, int nodes, long latency, RaftConfig config,
            NetworkConditions conditions) {
        return run(reads, clock, rate, nodes, Mesh.uniform(latency), config, conditions);
    }

    /** Like the other, on {@code mesh}: one latency for every link, or regions for the servers (ADR-0035). */
    static Run run(ReadMode reads, Clock clock, int rate, int nodes, Mesh mesh, RaftConfig config,
            NetworkConditions conditions) {
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + " needs at least " + MINIMUM_NODES + " nodes, not " + nodes);
        }
        if (reads != ReadMode.READ_INDEX && reads != ReadMode.LEASE) {
            throw new IllegalArgumentException(NAME + " reads by ReadIndex or under a lease, not " + reads.label());
        }
        requireRate(rate, conditions.maxDriftPerMille());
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
        var cluster = RaftCluster.withClients(RaftScenario.topology(mesh, nodes, clients.size()), leasing(config),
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
        // ADR-0029: the fault scales each clock it names, read at t=79; a rate equal to the current one is no fault.
        for (NodeId server : servers) {
            if (server.equals(cutOff) == (clock == Clock.LEADER)) {
                network.scheduleClockRate(CUT_AT, server, Math.max(1, network.clockRate(server) * rate / 1000));
            }
        }
        network.scheduleHeal(HEAL_AT);
        events += network.runUntil(HORIZON, RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, cutOff, writer, reader);
    }

    /**
     * The trace, per-node states, and a summary: whom the cut took, the reads answered under a
     * lease, by ReadIndex, and stale, and the writes.
     */
    public static List<String> render(ReadMode reads, int rate, RaftConfig config, NetworkConditions conditions) {
        return render(reads, Clock.LEADER, rate, config, conditions);
    }

    /**
     * As {@link #render(ReadMode, int, RaftConfig, NetworkConditions)}, with the clocks {@code clock} names changed at
     * the cut (ADR-0029); the scenario name and the summary say {@code followers} only when they are the followers'.
     */
    public static List<String> render(ReadMode reads, Clock clock, int rate, RaftConfig config,
            NetworkConditions conditions) {
        return render(reads, clock, rate, Mesh.uniform(RaftScenario.LATENCY), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    public static List<String> render(ReadMode reads, Clock clock, int rate, Mesh mesh, RaftConfig config,
            NetworkConditions conditions) {
        Run run = run(reads, clock, rate, RaftScenario.NODES, mesh, config, conditions);
        RaftCluster cluster = run.cluster();
        RaftConfig used = leasing(config);
        String variant = clock == Clock.FOLLOWERS ? "-followers" : "";
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + reads.label() + variant + "-" + rate, used, mesh),
                cluster, run.events());
        var metrics = RunMetrics.of(new ScenarioRun(cluster, run.events()));
        var writes = new ArrayList<String>();
        for (int i = 1; i <= WRITES_AT.size(); i++) {
            writes.add("x=" + i + ":" + ClientScenario.outcome(cluster, "x=" + i));
        }
        lines.add("# drift reads=" + reads.label() + (clock == Clock.FOLLOWERS ? " clock=followers" : "")
                + " rate=" + rate + " bound=" + used.leaseBound()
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
