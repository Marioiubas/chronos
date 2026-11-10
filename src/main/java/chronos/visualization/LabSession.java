package chronos.visualization;

import chronos.consensus.AddServer;
import chronos.consensus.AutoTransfer;
import chronos.consensus.ClientCommand;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RemoveServer;
import chronos.consensus.TransferLeadership;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.SimulatedNetwork;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.TreeMap;

/**
 * An interactive Raft run that can always be replayed (ADR-0010). Time moves only through
 * {@link #advance} and {@link #advanceTo}. Each control applies at the current tick: it is
 * scheduled at {@code now}, run at once, and recorded as a {@link LabAction}. The recorded
 * {@link #script()} therefore reproduces the identical trace headlessly.
 *
 * <p>Single writer: not thread-safe. The Swing shell calls it only on the Event Dispatch
 * Thread. Invalid controls fail explicitly and are not recorded.
 *
 * <p>With clients (ADR-0022) a command handed to a client is one of its operations, and a read
 * ({@code ?key}) can only go to a client. A client can be partitioned but not crashed: it does
 * not recover.
 */
public final class LabSession {
    /** Event budget for one advance; a five-node run uses a few hundred events per 100 ticks. */
    static final long EVENT_BUDGET = 1_000_000;

    private final LabSetup setup;
    private final RaftCluster cluster;
    private final List<LabAction> actions = new ArrayList<>();
    private long events;

    public LabSession(LabSetup setup) {
        this.setup = Objects.requireNonNull(setup, "setup");
        if (setup.clients() == 0 && setup.spares() == 0) {
            this.cluster = new RaftCluster(setup.topology(), setup.config(), setup.conditions());
        } else {
            var clients = new TreeMap<NodeId, RaftClient>();
            for (int i = 1; i <= setup.clients(); i++) {
                clients.put(setup.clientNodes().get(i - 1), new RaftClient(setup.servers(), List.of(), setup.policy(i)));
            }
            this.cluster = RaftCluster.withSpares(setup.topology(), setup.config(), setup.conditions(), clients,
                    setup.spareNodes());
        }
    }

    /**
     * Runs a script headlessly: advance to each action's tick, apply it, then advance to the end. Since ADR-0037 this
     * is {@link #follow} from tick 0, with the same calls in the same order.
     */
    public static LabSession replay(LabScript script) {
        var session = new LabSession(script.setup());
        session.follow(script, script.end());
        return session;
    }

    /**
     * Continues this session along {@code run}, a recorded run it is the beginning of (ADR-0037): advances to each of
     * the run's later actions at or before {@code tick}, applies it, and then advances to {@code tick}, exactly as
     * {@link #replay} does from tick 0. Fails, changing nothing, unless the run has this session's setup, this
     * session's actions are the run's first actions, the run's other actions come no earlier than now, and
     * {@code tick} lies from now to the run's end.
     */
    public void follow(LabScript run, SimTime tick) {
        Objects.requireNonNull(run, "run");
        Objects.requireNonNull(tick, "tick");
        if (!run.setup().equals(setup)) {
            throw new IllegalArgumentException("The run has another setup than this session");
        }
        if (tick.compareTo(now()) < 0 || tick.compareTo(run.end()) > 0) {
            throw new IllegalArgumentException("Cannot follow the run to t=" + tick.ticks() + " from t=" + now().ticks()
                    + "; it ends at t=" + run.end().ticks());
        }
        List<LabAction> recorded = run.actions();
        if (recorded.size() < actions.size() || !recorded.subList(0, actions.size()).equals(actions)
                || (recorded.size() > actions.size() && recorded.get(actions.size()).at().compareTo(now()) < 0)) {
            throw new IllegalArgumentException("This session is not the beginning of the run");
        }
        for (LabAction action : recorded.subList(actions.size(), recorded.size())) {
            if (action.at().compareTo(tick) > 0) {
                break;
            }
            advanceTo(action.at());
            apply(action);
        }
        advanceTo(tick);
    }

    /**
     * A fresh session re-executed up to {@code tick} with the actions recorded so far at
     * or before it. Later actions are dropped: what follows is a new branch.
     */
    public LabSession rewoundTo(SimTime tick) {
        if (tick.compareTo(now()) > 0) {
            throw new IllegalArgumentException("Cannot rewind forward to t=" + tick.ticks());
        }
        var kept = actions.stream().filter(action -> action.at().compareTo(tick) <= 0).toList();
        return replay(new LabScript(setup, kept, tick));
    }

    public LabSetup setup() {
        return setup;
    }

    public SimTime now() {
        return network().now();
    }

    /** The scheduler events processed so far. */
    public long events() {
        return events;
    }

    /** True after a node callback failed; the run cannot continue, but can be rewound. */
    public boolean failed() {
        return network().failed();
    }

    /** The recorded actions, in the order they were applied. */
    public List<LabAction> actions() {
        return List.copyOf(actions);
    }

    /** Everything needed to reproduce this run, ending at the current tick. */
    public LabScript script() {
        return new LabScript(setup, actions, now());
    }

    /** A snapshot of the cluster now. */
    public ClusterView view() {
        return ClusterView.of(cluster);
    }

    /** The wired cluster, for reports and tests; scenario control goes through this session. */
    public RaftCluster cluster() {
        return cluster;
    }

    public void advance(long ticks) {
        if (ticks < 0) {
            throw new IllegalArgumentException("Cannot advance by a negative number of ticks");
        }
        advanceTo(now().plus(ticks));
    }

    public void advanceTo(SimTime tick) {
        requireRunning();
        events += network().runUntil(tick, EVENT_BUDGET);
    }

    public void crash(NodeId node) {
        apply(new LabAction.Crash(now(), node));
    }

    public void recover(NodeId node) {
        apply(new LabAction.Recover(now(), node));
    }

    /** Separates {@code side} from every other node until {@link #heal()} or a new partition. */
    public void partition(Collection<NodeId> side) {
        apply(new LabAction.Partition(now(), List.copyOf(side)));
    }

    public void heal() {
        apply(new LabAction.Heal(now()));
    }

    /** Hands a client command to {@code node}; a non-leader rejects it visibly. */
    public void command(NodeId node, String command) {
        apply(new LabAction.Command(now(), node, command));
    }

    /** Asks {@code node} to transfer its leadership to {@code target} (ADR-0019); a non-leader rejects it visibly. */
    public void transfer(NodeId node, NodeId target) {
        apply(new LabAction.Transfer(now(), node, target));
    }

    /** Asks {@code node} to transfer its leadership to a target it chooses (ADR-0033); a non-leader refuses it visibly. */
    public void autoTransfer(NodeId node) {
        apply(new LabAction.AutoTransfer(now(), node));
    }

    /** Asks {@code node} to add {@code server} to the membership (ADR-0026); a non-leader refuses it visibly. */
    public void addServer(NodeId node, NodeId server) {
        apply(new LabAction.AddServer(now(), node, server));
    }

    /** Asks {@code node} to remove {@code server} from the membership (ADR-0026); a non-leader refuses it visibly. */
    public void removeServer(NodeId node, NodeId server) {
        apply(new LabAction.RemoveServer(now(), node, server));
    }

    /** From now on {@code node}'s clock runs at {@code rate} parts per thousand (ADR-0024); servers only. */
    public void clock(NodeId node, int rate) {
        apply(new LabAction.Clock(now(), node, rate));
    }

    /** The highest-term live node that believes it leads, if any. */
    public Optional<NodeId> leader() {
        return cluster.currentLeader();
    }

    /**
     * Schedules the action at the current tick, records it, and runs it at once. Both
     * callers stamp the action with the current tick: the controls use {@link #now()},
     * and {@link #replay} advances to the action's tick first.
     */
    private void apply(LabAction action) {
        requireRunning();
        SimulatedNetwork network = network();
        switch (action) {
            case LabAction.Crash crash -> {
                requireKnown(crash.node());
                if (isClient(crash.node())) {
                    throw new IllegalStateException(crash.node() + " is a client, which does not recover from a crash");
                }
                if (network.isCrashed(crash.node())) {
                    throw new IllegalStateException(crash.node() + " is already down");
                }
                network.scheduleCrash(now(), crash.node());
            }
            case LabAction.Recover recover -> {
                requireKnown(recover.node());
                if (!network.isCrashed(recover.node())) {
                    throw new IllegalStateException(recover.node() + " is not down");
                }
                network.scheduleRecover(now(), recover.node());
            }
            case LabAction.Partition partition -> network.schedulePartition(now(), partition.side());
            case LabAction.Heal _ -> {
                if (ClusterView.partitionSide(network.trace()).isEmpty()) {
                    throw new IllegalStateException("There is no partition to heal");
                }
                network.scheduleHeal(now());
            }
            // The network rejects input for an unknown node; a transfer's target it cannot know about.
            case LabAction.Command command -> {
                if (isClient(command.node())) {
                    cluster.clients().get(command.node()).requireNew(command.command());
                } else if (RaftClient.isRead(command.command())) {
                    throw new IllegalArgumentException("Only a client reads: hand " + command.command() + " to a client");
                }
                network.scheduleInput(now(), command.node(), new ClientCommand(command.command()));
            }
            case LabAction.Transfer transfer -> {
                requireKnown(transfer.target());
                if (isClient(transfer.node()) || isClient(transfer.target())) {
                    throw new IllegalArgumentException("Only servers transfer leadership, not a client");
                }
                network.scheduleInput(now(), transfer.node(), new TransferLeadership(transfer.target()));
            }
            case LabAction.AutoTransfer transfer -> {
                if (isClient(transfer.node())) {
                    throw new IllegalArgumentException("Only servers transfer leadership, not a client");
                }
                network.scheduleInput(now(), transfer.node(), new AutoTransfer());
            }
            case LabAction.AddServer add -> {
                requireServers(add.node(), add.server());
                network.scheduleInput(now(), add.node(), new AddServer(add.server()));
            }
            case LabAction.RemoveServer remove -> {
                requireServers(remove.node(), remove.server());
                network.scheduleInput(now(), remove.node(), new RemoveServer(remove.server()));
            }
            case LabAction.Clock clock -> {
                requireKnown(clock.node());
                if (isClient(clock.node())) {
                    throw new IllegalArgumentException("Only a server's clock is set here, not a client's");
                }
                if (network.clockRate(clock.node()) == clock.rate()) {
                    throw new IllegalStateException(clock.node() + "'s clock already runs at " + clock.rate());
                }
                network.scheduleClockRate(now(), clock.node(), clock.rate());
            }
        }
        actions.add(action);
        events += network.runUntil(now(), EVENT_BUDGET);
    }

    /** A membership change names two servers: the one it is handed to and the one it adds or removes. */
    private void requireServers(NodeId node, NodeId server) {
        requireKnown(node);
        requireKnown(server);
        if (isClient(node) || isClient(server)) {
            throw new IllegalArgumentException("Only servers change the membership, not a client");
        }
    }

    private boolean isClient(NodeId node) {
        return setup.clientNodes().contains(node);
    }

    private void requireKnown(NodeId node) {
        if (!network().topology().contains(node)) {
            throw new IllegalArgumentException("Unknown node " + node);
        }
    }

    private void requireRunning() {
        if (failed()) {
            throw new IllegalStateException("The run failed; rewind or start a new session");
        }
    }

    private SimulatedNetwork network() {
        return cluster.network();
    }
}
