package chronos.visualization;

import chronos.consensus.ClientCommand;
import chronos.consensus.RaftCluster;
import chronos.consensus.TransferLeadership;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.SimulatedNetwork;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Objects;
import java.util.Optional;

/**
 * An interactive Raft run that can always be replayed (ADR-0010). Time moves only through
 * {@link #advance} and {@link #advanceTo}. Each control applies at the current tick: it is
 * scheduled at {@code now}, run at once, and recorded as a {@link LabAction}. The recorded
 * {@link #script()} therefore reproduces the identical trace headlessly.
 *
 * <p>Single writer: not thread-safe. The Swing shell calls it only on the Event Dispatch
 * Thread. Invalid controls fail explicitly and are not recorded.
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
        this.cluster = new RaftCluster(setup.topology(), setup.config(), setup.conditions());
    }

    /** Runs a script headlessly: advance to each action's tick, apply it, then advance to the end. */
    public static LabSession replay(LabScript script) {
        var session = new LabSession(script.setup());
        for (LabAction action : script.actions()) {
            session.advanceTo(action.at());
            session.apply(action);
        }
        session.advanceTo(script.end());
        return session;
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
            case LabAction.Command command -> {
                requireKnown(command.node());
                network.scheduleInput(now(), command.node(), new ClientCommand(command.command()));
            }
            case LabAction.Transfer transfer -> {
                requireKnown(transfer.node());
                requireKnown(transfer.target());
                network.scheduleInput(now(), transfer.node(), new TransferLeadership(transfer.target()));
            }
        }
        actions.add(action);
        events += network.runUntil(now(), EVENT_BUDGET);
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
