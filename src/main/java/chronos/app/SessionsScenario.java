package chronos.app;

import chronos.consensus.ClientCommand;
import chronos.consensus.ClientPolicy;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.SessionPolicy;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.experiment.Metric;
import chronos.experiment.RunMetrics;
import chronos.experiment.ScenarioRun;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import java.util.ArrayList;
import java.util.List;
import java.util.TreeMap;

/**
 * v1.12 demonstration (ADR-0023) of session expiry (Ongaro 2014, §6.3): servers, and registered
 * clients numbered after them, all exactly-once with a retry timeout of {@link #TIMEOUT}. Every
 * fault and input happens at a fixed tick, whatever the clients have done by then:
 * <ul>
 *   <li>a steady client, the first after the servers, registers at {@link #REGISTER_AT} and keeps
 *       alive every {@link #KEEP_ALIVE} ticks, so that the log's time moves;</li>
 *   <li>the next client registers then too, writes {@code x=1} to {@code x=5}, keeps alive, and is
 *       handed {@code y=1} at {@link #Y_AT} and {@code z=1} at {@link #Z_AT}; it is cut off from every
 *       server from {@link #CUT_AT} to {@link #HEAL_AT}, and after an expiry follows the demo's
 *       policy;</li>
 *   <li>four visitors register at t=40, 60, 80, and 100, write three commands each, and go quiet.</li>
 * </ul>
 * The run ends at {@link #HORIZON}. Unless a configuration names one, the session timeout is
 * {@link #EXPIRY}. The steady client and the visitors register again after an expiry.
 *
 * <p>Since v1.19 (ADR-0030) every client may retry its registration and keep-alives like an
 * exactly-once write ({@code retried}, the trace name's {@code -retried}), and a configuration may
 * bound the open sessions ({@code -maxsessionsN}); the summary line then adds the registrations
 * applied as copies, the sessions evicted, the most sessions open at once, and the sessions clients
 * lost. Without either, the demo and its output are as in v1.12.
 */
public final class SessionsScenario {
    public static final String NAME = "raft-sessions";
    /** The session timeout of the demo unless one is named: shorter than the cut-off client's silence. */
    public static final long EXPIRY = 60;
    public static final SimTime REGISTER_AT = new SimTime(40);
    public static final long KEEP_ALIVE = 20;
    public static final SimTime Y_AT = new SimTime(117);
    public static final SimTime CUT_AT = new SimTime(120);
    public static final SimTime HEAL_AT = new SimTime(220);
    public static final SimTime Z_AT = new SimTime(260);
    public static final SimTime HORIZON = new SimTime(400);
    static final long TIMEOUT = 20;
    static final int MINIMUM_NODES = 3;
    /** When each visitor registers; each writes {@link #VISITOR_WRITES} commands. */
    static final List<Long> VISITORS_AT = List.of(40L, 60L, 80L, 100L);
    static final int VISITOR_WRITES = 3;
    static final int WRITES = 5;

    private SessionsScenario() {}

    /** A finished run: the cluster, its event count, the steady client, and the client that was cut off. */
    record Run(RaftCluster cluster, long events, NodeId steady, NodeId cutOff) {}

    /** Runs on the demos' {@link RaftScenario#NODES} servers and {@link RaftScenario#LATENCY}. */
    static Run run(SessionPolicy.AfterExpiry afterExpiry, RaftConfig config, NetworkConditions conditions) {
        return run(afterExpiry, false, RaftScenario.NODES, RaftScenario.LATENCY, config, conditions);
    }

    /** Runs with {@code config}'s session timeout as it is: 0 never expires a session. */
    static Run run(SessionPolicy.AfterExpiry afterExpiry, int nodes, long latency, RaftConfig config,
            NetworkConditions conditions) {
        return run(afterExpiry, false, nodes, latency, config, conditions);
    }

    /**
     * Runs with {@code config}'s session timeout and bound as they are; with {@code retried}, every client
     * retries its registration and keep-alives like an exactly-once write (ADR-0030).
     */
    static Run run(SessionPolicy.AfterExpiry afterExpiry, boolean retried, int nodes, long latency, RaftConfig config,
            NetworkConditions conditions) {
        return run(afterExpiry, retried, nodes, Mesh.uniform(latency), config, conditions);
    }

    /** Like the other, on {@code mesh}: one latency for every link, or regions for the servers (ADR-0035). */
    static Run run(SessionPolicy.AfterExpiry afterExpiry, boolean retried, int nodes, Mesh mesh, RaftConfig config,
            NetworkConditions conditions) {
        if (nodes < MINIMUM_NODES) {
            throw new IllegalArgumentException(NAME + " needs at least " + MINIMUM_NODES + " nodes, not " + nodes);
        }
        var servers = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            servers.add(new NodeId(number));
        }
        var keepingAlive = new SessionPolicy(KEEP_ALIVE, SessionPolicy.AfterExpiry.REREGISTER, retried);
        var quiet = new SessionPolicy(0, SessionPolicy.AfterExpiry.REREGISTER, retried);
        var clients = new TreeMap<NodeId, RaftClient>();
        NodeId steady = new NodeId(nodes + 1);
        clients.put(steady, new RaftClient(servers, List.of(), policy(REGISTER_AT.ticks(), keepingAlive)));
        NodeId cutOff = new NodeId(nodes + 2);
        var writes = new ArrayList<String>();
        for (int write = 1; write <= WRITES; write++) {
            writes.add("x=" + write);
        }
        clients.put(cutOff, new RaftClient(servers, writes,
                policy(REGISTER_AT.ticks(), new SessionPolicy(KEEP_ALIVE, afterExpiry, retried))));
        for (int visitor = 0; visitor < VISITORS_AT.size(); visitor++) {
            NodeId id = new NodeId(nodes + 3 + visitor);
            var commands = new ArrayList<String>();
            for (int write = 1; write <= VISITOR_WRITES; write++) {
                commands.add("v" + id.number() + "=" + write);
            }
            clients.put(id, new RaftClient(servers, commands, policy(VISITORS_AT.get(visitor), quiet)));
        }
        var cluster = RaftCluster.withClients(RaftScenario.topology(mesh, nodes, clients.size()), config, conditions,
                clients);
        var network = cluster.network();
        network.scheduleInput(Y_AT, cutOff, new ClientCommand("y=1"));
        network.schedulePartition(CUT_AT, List.of(cutOff));
        network.scheduleHeal(HEAL_AT);
        network.scheduleInput(Z_AT, cutOff, new ClientCommand("z=1"));
        long events = network.runUntil(HORIZON, RaftScenario.EVENT_BUDGET);
        return new Run(cluster, events, steady, cutOff);
    }

    private static ClientPolicy policy(long start, SessionPolicy session) {
        return ClientPolicy.of(RaftClient.Mode.EXACTLY_ONCE, start, TIMEOUT).withSession(session);
    }

    /**
     * The trace, per-node states, and a summary: the cut-off client's commands and session, and
     * the sessions opened, expired, and still open.
     */
    public static List<String> render(SessionPolicy.AfterExpiry afterExpiry, RaftConfig config,
            NetworkConditions conditions) {
        return render(afterExpiry, false, config, conditions);
    }

    /** Like {@link #render(SessionPolicy.AfterExpiry, RaftConfig, NetworkConditions)}, with retried session requests or not (ADR-0030). */
    public static List<String> render(SessionPolicy.AfterExpiry afterExpiry, boolean retried, RaftConfig config,
            NetworkConditions conditions) {
        return render(afterExpiry, retried, Mesh.uniform(RaftScenario.LATENCY), config, conditions);
    }

    /** Like the other, on {@code mesh} (ADR-0035). */
    public static List<String> render(SessionPolicy.AfterExpiry afterExpiry, boolean retried, Mesh mesh,
            RaftConfig config, NetworkConditions conditions) {
        Run run = run(afterExpiry, retried, RaftScenario.NODES, mesh, config, conditions);
        RaftCluster cluster = run.cluster();
        var lines = RaftReport.body(RaftReport.name(NAME + "-" + afterExpiry.label() + (retried ? "-retried" : ""),
                config, mesh), cluster, run.events());
        var metrics = RunMetrics.of(new ScenarioRun(cluster, run.events()));
        var fates = new ArrayList<String>();
        for (String command : List.of("x=5", "y=1", "z=1")) {
            fates.add(command + ":" + ClientScenario.outcome(cluster, command) + ":executed="
                    + ClientScenario.executions(cluster, command));
        }
        RaftClient cutOff = cluster.clients().get(run.cutOff());
        lines.add("# sessions client=" + run.cutOff() + " policy=" + afterExpiry.label()
                + (retried ? " retried=on" : "")
                + " expiry=" + config.sessionTimeout()
                + (config.maxSessions() > 0 ? " maxsessions=" + config.maxSessions() : "")
                + " commands=" + String.join(",", fates)
                + " session=" + (cutOff.stopped() ? "stopped" : Long.toString(cutOff.session()))
                + " registrations=" + metrics.get(Metric.REGISTRATIONS).orElseThrow()
                + " expired=" + metrics.get(Metric.SESSIONS_EXPIRED).orElseThrow()
                + " expired-replies=" + metrics.get(Metric.EXPIRED_REPLIES).orElseThrow()
                + " live=" + metrics.get(Metric.SESSIONS_LIVE).orElseThrow()
                + (retried || config.maxSessions() > 0
                        ? " copies=" + metrics.get(Metric.DUPLICATE_REGISTRATIONS).orElseThrow()
                                + " evicted=" + metrics.get(Metric.SESSIONS_EVICTED).orElseThrow()
                                + " peak=" + metrics.get(Metric.SESSIONS_PEAK).orElseThrow()
                                + " lost=" + metrics.get(Metric.SESSIONS_LOST).orElseThrow()
                        : "")
                + " duplicates=" + metrics.get(Metric.CLIENT_DUPLICATES).orElseThrow()
                + " leaders=" + RaftReport.leaders(cluster)
                + " converged=" + (cluster.converged() ? "yes" : "no")
                + " " + RaftReport.invariants(cluster));
        return List.copyOf(lines);
    }
}
