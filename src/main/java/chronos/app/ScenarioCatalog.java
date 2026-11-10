package chronos.app;

import chronos.consensus.RaftClient;
import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.consensus.SessionPolicy;
import chronos.experiment.ClusterShape;
import chronos.experiment.ExperimentPlan;
import chronos.experiment.ExperimentRunner;
import chronos.experiment.Scenario;
import chronos.experiment.ScenarioRun;
import chronos.network.NetworkConditions;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.TreeMap;
import java.util.function.BiFunction;
import java.util.stream.Stream;

/**
 * The scenarios experiments can name (ADR-0011): the Raft demos (since v1.5 also
 * {@code client-at-most-once}, {@code client-at-least-once}, and {@code client-exactly-once};
 * ADR-0016; since v1.7 {@code stale-read-local} and {@code stale-read-read-index}; ADR-0018;
 * since v1.8 {@code handover-transfer}, {@code handover-crash}, and {@code handover-lost-target};
 * ADR-0019; since v1.22 {@code handover-auto}, {@code handover-down-target}, and {@code handover-down-auto},
 * after them; ADR-0033; since v1.9 {@code catch-up}; ADR-0020; since v1.23 {@code catch-up-wide}, after it, a
 * key per write; ADR-0034; since v1.10 {@code membership-add},
 * {@code membership-remove}, and {@code membership-remove-leader}; ADR-0021; since v1.21
 * {@code membership-add-ahead}, {@code membership-replace}, and {@code membership-replace-joint}, after
 * them; ADR-0032; since v1.11
 * {@code pipeline-1}, {@code pipeline-2}, {@code pipeline-4}, {@code pipeline-8},
 * {@code readers-read-index}, and {@code readers-follower}; ADR-0022; since v1.24 {@code readers-serializable}, after
 * them; ADR-0035; since v1.25 {@code read-back-read-index}, {@code read-back-follower}, and
 * {@code read-back-serializable}, then the three with {@code -seen}, after the readers demos; ADR-0036; {@code -seen}
 * is a scenario parameter, as {@code -fifo} is; since v1.12 {@code sessions-stop}
 * and {@code sessions-reregister}; ADR-0023; since v1.19 {@code sessions-stop-retried} and
 * {@code sessions-reregister-retried}, after them, whose clients retry their registrations and
 * keep-alives; ADR-0030; {@code -retried} is a scenario parameter; since v1.17 {@code pipeline-1-fifo} to {@code pipeline-8-fifo},
 * after the plain pipeline demos; ADR-0028; {@code -fifo} is a scenario parameter, part of the name before
 * the configuration's suffixes, as the window is), each also with
 * PreVote as {@code NAME-prevote} (ADR-0012), with CheckQuorum as {@code NAME-checkquorum}
 * (ADR-0013), with both as {@code NAME-prevote-checkquorum}, and each of these four with the vote
 * lease as {@code ...-leasevote} (ADR-0021); since v1.13 {@code drift-MODE-RATE} for lease and
 * ReadIndex reads and each of {@link DriftScenario#RATES}, only in the six configurations with
 * PreVote or the vote lease, which a lease needs (ADR-0024); since v1.18
 * {@code drift-MODE-followers-RATE} for each of {@link DriftScenario#FOLLOWER_RATES}, after them, with every
 * follower's clock changed at the cut instead (ADR-0029); since v1.16
 * {@code readers-read-index-batchreads} and {@code readers-follower-batchreads} in all eight
 * configurations, after the drift demos (ADR-0027); {@code -batchreads} is a configuration flag and
 * comes after the configuration's suffixes, while a scenario's own parameters (a mode, a window) come
 * before them; since v1.23 {@code catch-up-anchor} and {@code catch-up-wide-anchor} in all eight configurations,
 * after the batching readers, with AppendEntries anchored at the snapshot for a follower one reply behind
 * (ADR-0034), {@code -anchor} being a configuration flag like {@code -batchreads}; and {@code script:PATH} for a
 * lab script, whose
 * setup keeps its cluster and options but takes each run's seed and conditions. A plan's
 * {@code cluster} lines replace the nodes and timing of either kind (ADR-0015), and the
 * latency (ADR-0017), the snapshot threshold (ADR-0020), the session timeout (ADR-0023), and the
 * bound on open sessions (ADR-0030) if they name them, and since ADR-0035 the regions of the servers and the latency
 * between two. A bound needs a scenario whose clients register
 * under it: a {@code sessions-*} demo, or a script with clients and a session timeout.
 */
final class ScenarioCatalog {
    static final String SCRIPT_PREFIX = "script:";
    /** The sessions demos (ADR-0023), whose clients always register. */
    private static final String SESSIONS_PREFIX = "sessions-";

    private ScenarioCatalog() {}

    /** A scenario made from a name, its own cluster, its smallest one, and a function, so each demo needs no class of its own. */
    record Named(String name, ClusterShape shape, int minimumNodes,
            BiFunction<NetworkConditions, ClusterShape, ScenarioRun> body) implements Scenario {
        Named {
            Objects.requireNonNull(name, "name");
            Objects.requireNonNull(shape, "shape");
            Objects.requireNonNull(body, "body");
        }

        @Override
        public ScenarioRun run(NetworkConditions conditions, ClusterShape cluster) {
            return body.apply(conditions, cluster);
        }
    }

    /** The demos' own cluster: {@link RaftScenario#NODES} nodes with {@link RaftScenario#CONFIG}'s timing. */
    static final ClusterShape DEMO_SHAPE = ClusterShape.of(RaftScenario.NODES, RaftScenario.CONFIG);

    /** The demos' four configurations: neither option, PreVote, CheckQuorum, and both. */
    private static final List<RaftConfig> OPTIONS = List.of(RaftScenario.CONFIG, RaftScenario.CONFIG.withPreVote(true),
            RaftScenario.CONFIG.withCheckQuorum(true), RaftScenario.CONFIG.withPreVote(true).withCheckQuorum(true));

    /** The demos' eight configurations: {@link #OPTIONS}, then each of them with the vote lease (ADR-0021). */
    static final List<RaftConfig> CONFIGS = Stream.concat(OPTIONS.stream(),
            OPTIONS.stream().map(config -> config.withVoteLease(true))).toList();

    /**
     * The built-in demos by the names plans use, all forty-five in each of {@link #CONFIGS}, in
     * that order, and the sixteen drift demos after them in each configuration with a vote rule (the
     * leader's five rates, then the followers' three, for each read mode), then the
     * two readers demos with read batching, then the two catch-up demos with AppendEntries anchored at
     * the snapshot (ADR-0034). Each runs on {@link #DEMO_SHAPE} unless a plan names a
     * cluster, whose timing then replaces the configuration's and keeps its PreVote,
     * CheckQuorum, vote lease, and read batching settings. Its latency, if it names one, replaces
     * {@link RaftScenario#LATENCY} (ADR-0017), and its regions, if it names them, place the servers, near within a
     * region and far between two (ADR-0035); its snapshot threshold, if it names one, the
     * configuration's 0 (ADR-0020), and its session timeout, if it names one, the scenario's own:
     * {@link SessionsScenario#EXPIRY} for the sessions demos, 0 for the others (ADR-0023).
     */
    static List<Scenario> demos() {
        var demos = new ArrayList<Scenario>();
        for (RaftConfig config : CONFIGS) {
            demos.add(new Named(RaftReport.name("raft", config), DEMO_SHAPE, RaftScenario.MINIMUM_NODES,
                    (conditions, shape) -> {
                        var run = RaftScenario.run(shape.nodes(), shape.meshOr(RaftScenario.LATENCY),
                                shape.applyTo(config), conditions);
                        return new ScenarioRun(run.cluster(), run.events());
                    }));
            demos.add(new Named(RaftReport.name("replicate", config), DEMO_SHAPE, ReplicationScenario.MINIMUM_NODES,
                    (conditions, shape) -> {
                        var run = ReplicationScenario.run(shape.nodes(), shape.meshOr(RaftScenario.LATENCY),
                                shape.applyTo(config), conditions);
                        return new ScenarioRun(run.cluster(), run.events());
                    }));
            demos.add(partition(PartitionScenario.Placement.MINORITY_LEADER, config));
            demos.add(partition(PartitionScenario.Placement.MAJORITY_LEADER, config));
            demos.add(new Named(RaftReport.name("stale-leader", config), DEMO_SHAPE, StaleLeaderScenario.MINIMUM_NODES,
                    (conditions, shape) -> {
                        var run = StaleLeaderScenario.run(shape.nodes(), shape.meshOr(RaftScenario.LATENCY),
                                shape.applyTo(config), conditions);
                        return new ScenarioRun(run.cluster(), run.events());
                    }));
            for (RaftClient.Mode mode : RaftClient.Mode.values()) {
                demos.add(new Named(RaftReport.name("client-" + mode.label(), config), DEMO_SHAPE,
                        ClientScenario.MINIMUM_NODES, (conditions, shape) -> {
                            var run = ClientScenario.run(mode, shape.nodes(),
                                    shape.meshOr(RaftScenario.LATENCY), shape.applyTo(config), conditions);
                            return new ScenarioRun(run.cluster(), run.events());
                        }));
            }
            for (ReadMode mode : StaleReadScenario.MODES) {
                demos.add(new Named(RaftReport.name("stale-read-" + mode.label(), config), DEMO_SHAPE,
                        StaleReadScenario.MINIMUM_NODES, (conditions, shape) -> {
                            var run = StaleReadScenario.run(mode, shape.nodes(),
                                    shape.meshOr(RaftScenario.LATENCY), shape.applyTo(config), conditions);
                            return new ScenarioRun(run.cluster(), run.events());
                        }));
            }
            for (HandoverScenario.Variant variant : HandoverScenario.Variant.values()) {
                demos.add(new Named(RaftReport.name("handover-" + variant.label(), config), DEMO_SHAPE,
                        variant.minimumNodes(), (conditions, shape) -> {
                            var run = HandoverScenario.run(variant, shape.nodes(),
                                    shape.meshOr(RaftScenario.LATENCY), shape.applyTo(config), conditions);
                            return new ScenarioRun(run.cluster(), run.events());
                        }));
            }
            demos.add(catchUp(false, config));
            demos.add(catchUp(true, config)); // ADR-0034: a key per write
            for (MembershipScenario.Variant variant : MembershipScenario.Variant.values()) {
                demos.add(new Named(RaftReport.name("membership-" + variant.label(), config), DEMO_SHAPE,
                        MembershipScenario.MINIMUM_NODES, (conditions, shape) -> {
                            var run = MembershipScenario.run(variant, shape.nodes(),
                                    shape.meshOr(RaftScenario.LATENCY), shape.applyTo(config), conditions);
                            return new ScenarioRun(run.cluster(), run.events());
                        }));
            }
            for (int window : PipelineScenario.WINDOWS) {
                demos.add(new Named(RaftReport.name("pipeline-" + window, config), DEMO_SHAPE,
                        PipelineScenario.MINIMUM_NODES, (conditions, shape) -> {
                            var run = PipelineScenario.run(window, false, shape.nodes(),
                                    shape.meshOr(RaftScenario.LATENCY), shape.applyTo(config), conditions);
                            return new ScenarioRun(run.cluster(), run.events());
                        }));
            }
            for (int window : PipelineScenario.WINDOWS) {
                demos.add(new Named(RaftReport.name("pipeline-" + window + "-fifo", config), DEMO_SHAPE,
                        PipelineScenario.MINIMUM_NODES, (conditions, shape) -> {
                            var run = PipelineScenario.run(window, true, shape.nodes(),
                                    shape.meshOr(RaftScenario.LATENCY), shape.applyTo(config), conditions);
                            return new ScenarioRun(run.cluster(), run.events());
                        }));
            }
            for (ReadMode mode : ReadersScenario.ALL_MODES) {
                demos.add(new Named(RaftReport.name("readers-" + mode.label(), config), DEMO_SHAPE,
                        ReadersScenario.MINIMUM_NODES, (conditions, shape) -> {
                            var run = ReadersScenario.run(mode, shape.nodes(), shape.meshOr(RaftScenario.LATENCY),
                                    shape.applyTo(config), conditions);
                            return new ScenarioRun(run.cluster(), run.events());
                        }));
            }
            // ADR-0036: clients that write a key and read it back, then the same with clients that track what they saw.
            for (boolean seen : List.of(false, true)) {
                for (ReadMode mode : ReadBackScenario.MODES) {
                    demos.add(new Named(RaftReport.name(ReadBackScenario.label(mode, seen), config), DEMO_SHAPE,
                            ReadBackScenario.MINIMUM_NODES, (conditions, shape) -> {
                                var run = ReadBackScenario.run(mode, seen, shape.nodes(),
                                        shape.meshOr(RaftScenario.LATENCY), shape.applyTo(config), conditions);
                                return new ScenarioRun(run.cluster(), run.events());
                            }));
                }
            }
            for (boolean retried : List.of(false, true)) {
                for (SessionPolicy.AfterExpiry afterExpiry : SessionPolicy.AfterExpiry.values()) {
                    demos.add(new Named(RaftReport.name(SESSIONS_PREFIX + afterExpiry.label() + (retried ? "-retried" : ""),
                            config), DEMO_SHAPE, SessionsScenario.MINIMUM_NODES, (conditions, shape) -> {
                                var run = SessionsScenario.run(afterExpiry, retried, shape.nodes(),
                                        shape.meshOr(RaftScenario.LATENCY),
                                        shape.applyTo(config.withSessionTimeout(SessionsScenario.EXPIRY)), conditions);
                                return new ScenarioRun(run.cluster(), run.events());
                            }));
                }
            }
            if (config.voteLease() || config.preVote()) {
                for (ReadMode mode : DriftScenario.MODES) {
                    for (int rate : DriftScenario.RATES) {
                        demos.add(new Named(RaftReport.name("drift-" + mode.label() + "-" + rate, config), DEMO_SHAPE,
                                DriftScenario.MINIMUM_NODES, (conditions, shape) -> {
                                    var run = DriftScenario.run(mode, DriftScenario.Clock.LEADER, rate, shape.nodes(),
                                            shape.meshOr(RaftScenario.LATENCY), shape.applyTo(config), conditions);
                                    return new ScenarioRun(run.cluster(), run.events());
                                }));
                    }
                }
                // ADR-0029: every follower's clock changed at the cut instead of the leader's.
                for (ReadMode mode : DriftScenario.MODES) {
                    for (int rate : DriftScenario.FOLLOWER_RATES) {
                        demos.add(new Named(RaftReport.name("drift-" + mode.label() + "-followers-" + rate, config),
                                DEMO_SHAPE, DriftScenario.MINIMUM_NODES, (conditions, shape) -> {
                                    var run = DriftScenario.run(mode, DriftScenario.Clock.FOLLOWERS, rate,
                                            shape.nodes(), shape.meshOr(RaftScenario.LATENCY),
                                            shape.applyTo(config), conditions);
                                    return new ScenarioRun(run.cluster(), run.events());
                                }));
                    }
                }
            }
            RaftConfig batching = config.withBatchReads(true);
            for (ReadMode mode : ReadersScenario.MODES) {
                demos.add(new Named(RaftReport.name("readers-" + mode.label(), batching), DEMO_SHAPE,
                        ReadersScenario.MINIMUM_NODES, (conditions, shape) -> {
                            var run = ReadersScenario.run(mode, shape.nodes(), shape.meshOr(RaftScenario.LATENCY),
                                    shape.applyTo(batching), conditions);
                            return new ScenarioRun(run.cluster(), run.events());
                        }));
            }
            // ADR-0034: AppendEntries anchored at the snapshot for a follower one reply behind.
            RaftConfig anchoring = config.withSnapshotAnchor(true);
            demos.add(catchUp(false, anchoring));
            demos.add(catchUp(true, anchoring));
            // ADR-0038: every server loses power at once; the demo's own disk unless a cluster line names one.
            for (PowerLossScenario.Variant variant : PowerLossScenario.Variant.values()) {
                demos.add(new Named(RaftReport.name("power-loss-" + variant.label(), config), DEMO_SHAPE,
                        PowerLossScenario.MINIMUM_NODES, (conditions, shape) -> {
                            var run = PowerLossScenario.run(variant, shape.nodes(), shape.meshOr(RaftScenario.LATENCY),
                                    shape.applyTo(config), conditions);
                            return new ScenarioRun(run.cluster(), run.events());
                        }));
            }
        }
        return List.copyOf(demos);
    }

    /**
     * A lab script replayed with each run's seed and conditions instead of its own. Its own
     * cluster is its header's nodes and timing; on a plan's cluster it takes that cluster's
     * nodes and timing, its latency and regions if it names them (ADR-0017, ADR-0035), and its snapshot threshold
     * if it names one (ADR-0020), and keeps its PreVote, CheckQuorum, and vote lease settings, actions,
     * and end. A script whose header places its servers in regions keeps its own links and is refused a cluster line
     * that names a latency.
     */
    static Scenario script(String name, LabScript script) {
        LabSetup setup = script.setup();
        return new Named(name, ClusterShape.of(setup.nodes(), setup.config()), script.minimumNodes(),
                (conditions, shape) -> {
                    LabSession session = LabSession.replay(onRun(name, script, conditions, shape));
                    return new ScenarioRun(session.cluster(), session.events());
                });
    }

    /**
     * The script a run of the scenario {@code name} replays: its actions and end on its setup moved to {@code shape}
     * and {@code conditions}, as {@link #script} describes, with the same refusals; the time axis check replays the
     * same (ADR-0037).
     */
    static LabScript onRun(String name, LabScript script, NetworkConditions conditions, ClusterShape shape) {
        LabSetup setup = script.setup();
        if ((setup.clients() > 0 || setup.spares() > 0) && shape.nodes() != setup.nodes()) {
            // Spares and clients are numbered after the members, so another size would rename them
            // (ADR-0022, ADR-0026).
            throw new IllegalArgumentException(name + " has " + (setup.spares() > 0 ? "spares" : "clients")
                    + " and runs only on its own " + setup.nodes() + " members, not " + shape.nodes());
        }
        if (setup.mesh().isPlaced() && shape.latency().isPresent()) {
            // ADR-0035: a script whose servers sit in regions keeps its own links.
            throw new IllegalArgumentException(name + " places its servers in regions and runs only on its"
                    + " own links, not on a cluster line that names a latency");
        }
        var onShape = setup.mesh().isPlaced() ? setup.on(shape.nodes(), setup.mesh(),
                shape.applyTo(setup.config()), conditions)
                : setup.on(shape.nodes(), shape.meshOr(setup.latency()), shape.applyTo(setup.config()),
                        conditions);
        return new LabScript(onShape, script.actions(), script.end());
    }

    /**
     * A runner for the plan: the demos, plus every {@code script:PATH} it names, read
     * relative to the plan's directory. Unknown names, clusters too small for a scenario, and
     * a bound on open sessions with no client to register (ADR-0030) fail here, before anything runs.
     */
    static ExperimentRunner runnerFor(ExperimentPlan plan, Path planDirectory) {
        var scenarios = new ArrayList<Scenario>(demos());
        var scripts = new TreeMap<String, LabScript>();
        for (String name : plan.scenarios()) {
            if (name.startsWith(SCRIPT_PREFIX)) {
                String file = planDirectory.resolve(name.substring(SCRIPT_PREFIX.length())).toString();
                scripts.put(name, LabCommands.read(file));
                scenarios.add(script(name, scripts.get(name)));
            }
        }
        var runner = new ExperimentRunner(scenarios);
        runner.requireRunnable(plan);
        requireRegistering(plan, scripts);
        return runner;
    }

    /**
     * ADR-0030: a cluster line that bounds open sessions needs a scenario whose clients register under it, and every
     * script it runs must have such clients. The sessions demos' clients always register, with or without a session
     * timeout (so {@code expiry=0 maxsessions=N} bounds sessions by recency alone); lab clients register only with one.
     * The other demos' clients do not register, and a bound leaves them as they are. A script that bounds open sessions
     * itself keeps its bound on a cluster line without {@code maxsessions=}, so such a line must leave it a timeout.
     */
    private static void requireRegistering(ExperimentPlan plan, TreeMap<String, LabScript> scripts) {
        for (ClusterShape cluster : plan.clusters()) {
            boolean bounds = cluster.maxSessions().orElse(0) > 0;
            boolean registers = false;
            for (String name : plan.scenarios()) {
                LabScript script = scripts.get(name);
                if (script == null) {
                    registers |= name.startsWith(SESSIONS_PREFIX);
                    continue;
                }
                RaftConfig applied = cluster.applyTo(script.setup().config());
                boolean scriptRegisters = script.setup().clients() > 0 && applied.sessionTimeout() > 0;
                if (bounds && !scriptRegisters) {
                    throw new IllegalArgumentException("Cluster " + cluster.format() + " bounds open sessions (ADR-0030),"
                            + " but " + name + " has no clients that register under it: lab clients register only with"
                            + " expiry=T");
                }
                if (applied.maxSessions() > 0 && !scriptRegisters) {
                    throw new IllegalArgumentException("Cluster " + cluster.format() + " sets expiry=0, but " + name
                            + " bounds open sessions with maxsessions=" + applied.maxSessions()
                            + ", which needs expiry=T in the lab (ADR-0030)");
                }
                registers |= scriptRegisters;
            }
            if (bounds && !registers) {
                throw new IllegalArgumentException("Cluster " + cluster.format() + " bounds open sessions (ADR-0030),"
                        + " but no scenario in the plan has clients that register: the sessions-* scenarios do, and"
                        + " scripts with clients and expiry=T");
            }
        }
    }

    /** The catch-up demo (ADR-0020), with a key per write when {@code wide} (ADR-0034), as {@code catch-up[-wide]}. */
    private static Scenario catchUp(boolean wide, RaftConfig config) {
        return new Named(RaftReport.name(wide ? "catch-up-wide" : "catch-up", config), DEMO_SHAPE,
                CatchUpScenario.MINIMUM_NODES, (conditions, shape) -> {
                    var run = CatchUpScenario.run(wide, shape.nodes(), shape.meshOr(RaftScenario.LATENCY),
                            shape.applyTo(config), conditions);
                    return new ScenarioRun(run.cluster(), run.events());
                });
    }

    private static Scenario partition(PartitionScenario.Placement placement, RaftConfig config) {
        return new Named(RaftReport.name("partition-" + placement.label(), config), DEMO_SHAPE,
                PartitionScenario.MINIMUM_NODES, (conditions, shape) -> {
                    var run = PartitionScenario.run(placement, shape.nodes(),
                            shape.meshOr(RaftScenario.LATENCY), shape.applyTo(config), conditions);
                    return new ScenarioRun(run.cluster(), run.events());
                });
    }
}
