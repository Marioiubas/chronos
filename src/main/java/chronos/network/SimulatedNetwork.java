package chronos.network;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.simulation.DeterministicScheduler;
import chronos.simulation.SplitMix64;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Objects;
import java.util.OptionalLong;
import java.util.TreeMap;
import java.util.TreeSet;
import java.util.function.Function;

/**
 * Fixed-membership virtual network driven by one deterministic scheduler, which it
 * owns by composition. Nodes act only inside their own callbacks (start, message,
 * timer) and only through their {@link NodeContext}.
 *
 * <p>Delivery: under {@link NetworkConditions#FIXED}, each send on an existing link is
 * delivered exactly once at {@code sentAt + latency}. With seeded conditions, each
 * link's own stream may add jitter (which can reorder a link's messages) or lose the
 * message. Same-tick arrivals follow send order. A send on a missing link is recorded
 * as sent, then dropped. With a bandwidth in the conditions (ADR-0034), a message that
 * carries records arrives later by the ticks they take to cross; links do not queue, so
 * messages on one link do not wait for each other.
 *
 * <p>Timers fire only if not superseded or cancelled (ADR-0008). Each node reads its own
 * clock, and its timers count its own ticks (ADR-0024); every clock runs at true time
 * until a clock fault changes its rate, or, with drift in the conditions, from a rate
 * drawn before the start for each node its owner names (ADR-0029). Scenario control can crash and recover nodes,
 * partition and heal the network, change a clock's rate, and hand nodes client input
 * (ADR-0009). A message is delivered only if, at delivery time, its destination
 * is up and not partitioned from its source. A callback failure freezes the run, as
 * in the scheduler. Not thread-safe; traces are reproducible when behaviors are
 * deterministic.
 *
 * <p>The network keeps every call its driver makes after the start, runs and controls in order, as data
 * ({@link #controls()}, ADR-0039): on a network built the same way, the same calls give the same trace.
 */
public final class SimulatedNetwork {
    /** Stream key domain for per-link streams (ADR-0007). */
    static final long LINK_DOMAIN = 1;
    /** Stream key domain for per-node streams used by {@link NodeContext#draw} (ADR-0008). */
    static final long NODE_DOMAIN = 2;
    /** Stream key domain for the per-node clock streams of {@link #driftClocks} (ADR-0029). */
    static final long CLOCK_DOMAIN = 3;
    /** Stream key domain for the per-node disk streams of {@link NodeContext#drawDisk} (ADR-0038). */
    static final long DISK_DOMAIN = 4;

    private final DeterministicScheduler scheduler = new DeterministicScheduler();
    private final Topology topology;
    private final NetworkConditions conditions;
    private final TreeMap<NodeId, Node> nodes = new TreeMap<>();
    private final TreeMap<NodeId, TreeMap<NodeId, SplitMix64>> linkStreams = new TreeMap<>();
    private final TreeMap<NodeId, SplitMix64> nodeStreams = new TreeMap<>();
    /** ADR-0029: the stream each drifting clock drew its rate from; empty without drift. */
    private final TreeMap<NodeId, SplitMix64> clockStreams = new TreeMap<>();
    /** ADR-0038: each node's disk stream, created at its first {@link NodeContext#drawDisk}; empty until then. */
    private final TreeMap<NodeId, SplitMix64> diskStreams = new TreeMap<>();
    /** True once {@link #driftClocks} has accepted its nodes: rates are drawn once per run. */
    private boolean drifted;
    /** Per node, each pending timer's generation and due reading; any other generation is stale. */
    private final TreeMap<NodeId, TreeMap<String, PendingTimer>> timers = new TreeMap<>();
    private final TreeMap<NodeId, NodeClock> clocks = new TreeMap<>();
    private final TreeSet<NodeId> crashed = new TreeSet<>();
    /** One side of the current partition; empty when the network is whole. */
    private TreeSet<NodeId> partitionSide = new TreeSet<>();
    private final List<TraceEvent> trace = new ArrayList<>();
    /** ADR-0039: every call the driver made after the start, in order, with consecutive runs merged. */
    private final List<Control> controls = new ArrayList<>();
    /** ADR-0039: the scheduler events the completed runs processed, stale timer firings included. */
    private long events;
    /**
     * ADR-0039: why {@link #controls} no longer reproduce the run, or null: a run threw (a callback failed or the budget
     * ran out), which stops the network inside a tick, or a control was given before the start, which a network built
     * again (and started at once, as a cluster is) cannot repeat.
     */
    private String unreplayable;
    private long nextMessageId = 1;
    private long nextTimerGeneration = 1;
    private boolean started;
    private NodeId activeNode;

    /** A network with fixed latency and no loss. */
    public SimulatedNetwork(Topology topology, Function<NodeId, NodeBehavior> behaviors) {
        this(topology, behaviors, NetworkConditions.FIXED);
    }

    /** Creates one behavior per topology node, in ascending order; instances must be distinct. */
    public SimulatedNetwork(Topology topology, Function<NodeId, NodeBehavior> behaviors,
            NetworkConditions conditions) {
        this.topology = Objects.requireNonNull(topology, "topology");
        this.conditions = Objects.requireNonNull(conditions, "conditions");
        Objects.requireNonNull(behaviors, "behaviors");
        for (NodeId id : topology.nodes()) {
            NodeBehavior behavior = Objects.requireNonNull(behaviors.apply(id), "behavior for " + id);
            for (Node existing : nodes.values()) {
                if (existing.behavior() == behavior) {
                    throw new IllegalArgumentException("Nodes must not share a behavior instance: " + id);
                }
            }
            nodes.put(id, new Node(behavior, new Context(id)));
            clocks.put(id, new NodeClock());
        }
    }

    /**
     * Scenario control before the start (ADR-0029): each of {@code nodes}, in ascending order, gets a clock rate
     * drawn once and uniformly from {@code 1000 - d} to {@code 1000 + d} parts per thousand, {@code d} being the
     * conditions' {@link NetworkConditions#maxDriftPerMille()}, from its own stream keyed by the seed,
     * {@link #CLOCK_DOMAIN}, and the node's number. A rate other than 1000 is traced as a clock change at t=0.
     * Without drift it draws nothing and changes nothing. Call it at most once, before {@link #start()}; a call
     * refused for an unknown node draws nothing and does not count.
     */
    public void driftClocks(Collection<NodeId> nodes) {
        requireScenarioControl();
        if (started || drifted) {
            throw new IllegalStateException("Clocks drift from the start: draw their rates once, before the start");
        }
        var ordered = new TreeSet<NodeId>(nodes);
        ordered.forEach(this::requireKnown);
        drifted = true;
        int drift = conditions.maxDriftPerMille();
        if (drift == 0) {
            return;
        }
        for (NodeId node : ordered) {
            SplitMix64 stream = SplitMix64.stream(conditions.seed(), CLOCK_DOMAIN, node.number());
            clockStreams.put(node, stream);
            int rate = Math.toIntExact(NodeClock.EXACT - drift + stream.nextLong(2L * drift + 1));
            if (rate != NodeClock.EXACT) {
                // Applied directly rather than scheduled: the scheduler's events and their order at t=0 stay as
                // they are, and the clock lines lead the trace.
                clocks.get(node).setRate(0, rate);
                trace.add(new TraceEvent.ClockChanged(SimTime.ZERO, node, rate));
            }
        }
    }

    /** Schedules every node's {@code onStart} at tick 0 in ascending node order; call once. */
    public void start() {
        if (started) {
            throw new IllegalStateException("Network already started");
        }
        started = true;
        nodes.forEach((id, node) -> scheduler.scheduleAt(SimTime.ZERO, clock -> {
            if (!crashed.contains(id)) {
                runAs(id, () -> node.behavior().onStart(node.context()));
            }
        }));
    }

    /**
     * Runs until no events remain, under the scheduler's event-budget contract. Recorded as a run to the tick it ends
     * at (ADR-0039): with nothing left, running to that tick does the same.
     */
    public long runUntilIdle(long maxEvents) {
        requireStarted();
        requireBudget(maxEvents);
        boolean completed = false;
        try {
            long processed = scheduler.runUntilIdle(maxEvents);
            completed = true;
            return ran(processed);
        } finally {
            stoppedUnless(completed);
        }
    }

    /** Runs events up to {@code horizon}, then advances the clock to it (ADR-0008). */
    public long runUntil(SimTime horizon, long maxEvents) {
        requireStarted();
        Objects.requireNonNull(horizon, "horizon");
        if (horizon.compareTo(now()) < 0) {
            throw new IllegalArgumentException("Horizon is in the past");
        }
        requireBudget(maxEvents);
        boolean completed = false;
        try {
            long processed = scheduler.runUntil(horizon, maxEvents);
            completed = true;
            return ran(processed);
        } finally {
            stoppedUnless(completed);
        }
    }

    /**
     * The scheduler's own argument check, made before a run starts, so that a run refused for its arguments does not
     * count as one that stopped early (ADR-0039).
     */
    private static void requireBudget(long maxEvents) {
        if (maxEvents <= 0) {
            throw new IllegalArgumentException("Event budget must be positive");
        }
    }

    /** A run that threw stopped the network inside a tick, where no list of calls can put it again (ADR-0039). */
    private void stoppedUnless(boolean completed) {
        if (!completed && unreplayable == null) {
            unreplayable = "A run stopped early at t=" + now().ticks()
                    + " (a callback failed or the event budget ran out); its calls do not reproduce it";
        }
    }

    /**
     * Counts a completed run's events and records it (ADR-0039). A run right after another merges with it: two runs
     * with nothing given between them process the same events, in the same order, as one run to the later tick.
     */
    private long ran(long processed) {
        events = Math.addExact(events, processed);
        if (!controls.isEmpty() && controls.getLast() instanceof Control.Run) {
            controls.removeLast();
        }
        controls.add(new Control.Run(scheduler.now()));
        return processed;
    }

    /**
     * Scenario control, not a node action: at {@code at} the node stops for good
     * (crash-stop). Its timers go stale and later deliveries to it are dropped as
     * {@link DropReason#NODE_DOWN}. Crashing an already crashed node does nothing.
     */
    public void scheduleCrash(SimTime at, NodeId node) {
        requireScenarioControl();
        requireKnown(node);
        scheduler.scheduleAt(at, clock -> crash(node));
        given(new Control.Crash(at, node));
    }

    /**
     * Scenario control: at {@code at} the crashed node restarts, keeping whatever its
     * behavior holds as durable state, and {@link NodeBehavior#onRecover} runs.
     * Recovering a node that is up does nothing.
     */
    public void scheduleRecover(SimTime at, NodeId node) {
        requireScenarioControl();
        requireKnown(node);
        scheduler.scheduleAt(at, clock -> recover(node));
        given(new Control.Recover(at, node));
    }

    /**
     * Scenario control: from {@code at}, {@code side} and the other nodes cannot reach
     * each other in either direction, until a heal or a new partition replaces it.
     */
    public void schedulePartition(SimTime at, Collection<NodeId> side) {
        requireScenarioControl();
        var copy = new TreeSet<NodeId>(side);
        copy.forEach(this::requireKnown);
        if (copy.isEmpty() || copy.size() == topology.nodes().size()) {
            throw new IllegalArgumentException("A partition side must be a non-empty proper subset of the nodes");
        }
        scheduler.scheduleAt(at, clock -> partition(copy));
        given(new Control.Partition(at, List.copyOf(copy)));
    }

    /** Scenario control: from {@code at} the network is whole again. */
    public void scheduleHeal(SimTime at) {
        requireScenarioControl();
        scheduler.scheduleAt(at, clock -> heal());
        given(new Control.Heal(at));
    }

    /**
     * Scenario control (ADR-0024): from {@code at} the node's clock runs at {@code rate} parts per
     * thousand of true time, 1 to 4000; its reading carries on from where it is, and its pending
     * timers keep the readings they are due at. A clock belongs to the machine: a crash and a
     * recovery keep its rate. Setting the rate it already runs at does nothing.
     */
    public void scheduleClockRate(SimTime at, NodeId node, int rate) {
        requireScenarioControl();
        requireKnown(node);
        NodeClock.requireRate(rate);
        scheduler.scheduleAt(at, clock -> changeClock(node, rate));
        given(new Control.Clock(at, node, rate));
    }

    /** Scenario control: at {@code at} a client hands {@code input} to the node, if it is up. */
    public void scheduleInput(SimTime at, NodeId node, MessageBody input) {
        requireScenarioControl();
        requireKnown(node);
        Objects.requireNonNull(input, "input");
        scheduler.scheduleAt(at, clock -> input(node, input));
        given(new Control.Input(at, node, input));
    }

    /**
     * ADR-0039: every call the driver made since the start, in order: runs (consecutive ones merged) and the controls
     * given between them. Replayed in order on a network built the same way, they give the same trace. Fails once a
     * run has thrown, because the network then stopped inside a tick, where no call can put it again, or once a control
     * was given before the start.
     */
    public List<Control> controls() {
        if (unreplayable != null) {
            throw new IllegalStateException(unreplayable);
        }
        return List.copyOf(controls);
    }

    /** ADR-0039: the scheduler events every completed run processed so far, stale timer firings included. */
    public long events() {
        return events;
    }

    /** ADR-0039: the generator draws so far, by stream domain; their total is {@link #draws()}. */
    public StreamDraws streamDraws() {
        long links = 0;
        for (TreeMap<NodeId, SplitMix64> outgoing : linkStreams.values()) {
            links += sum(outgoing);
        }
        return new StreamDraws(links, sum(nodeStreams), sum(clockStreams), sum(diskStreams));
    }

    private static long sum(TreeMap<NodeId, SplitMix64> streams) {
        long total = 0;
        for (SplitMix64 stream : streams.values()) {
            total += stream.draws();
        }
        return total;
    }

    /** Records a control the scheduler accepted (ADR-0039); one it refused never gets here. */
    private void given(Control control) {
        if (!started && unreplayable == null) {
            unreplayable = "A control was given before the start; a network built again starts first";
        }
        controls.add(control);
    }

    public SimTime now() {
        return scheduler.now();
    }

    /** True after a node callback failed; the run cannot continue. */
    public boolean failed() {
        return scheduler.failed();
    }

    /** The node's own clock reading now (ADR-0024). */
    public SimTime clockReading(NodeId node) {
        requireKnown(node);
        return new SimTime(clocks.get(node).reading(scheduler.now().ticks()));
    }

    /** The node's clock rate in parts per thousand of true time; 1000 unless a clock fault changed it. */
    public int clockRate(NodeId node) {
        requireKnown(node);
        return clocks.get(node).rate();
    }

    public boolean isCrashed(NodeId node) {
        return crashed.contains(Objects.requireNonNull(node, "node"));
    }

    public Topology topology() {
        return topology;
    }

    public NetworkConditions conditions() {
        return conditions;
    }

    /** Total generator draws so far across link, node, clock, and disk streams; recorded in trace footers. */
    public long draws() {
        return streamDraws().total();
    }

    /** Immutable snapshot of every observation so far, in recording order. */
    public List<TraceEvent> trace() {
        return List.copyOf(trace);
    }

    private void requireScenarioControl() {
        if (activeNode != null) {
            throw new IllegalStateException("Faults and inputs are scenario control, not node actions");
        }
    }

    private void requireKnown(NodeId node) {
        if (!topology.contains(node)) {
            throw new IllegalArgumentException("Unknown node " + node);
        }
    }

    private boolean separated(NodeId first, NodeId second) {
        return !partitionSide.isEmpty() && partitionSide.contains(first) != partitionSide.contains(second);
    }

    private void requireStarted() {
        if (!started) {
            throw new IllegalStateException("Start the network before running it");
        }
    }

    private void runAs(NodeId id, Runnable callback) {
        activeNode = id;
        try {
            callback.run();
        } finally {
            activeNode = null;
        }
    }

    private void requireActive(NodeId node) {
        if (!node.equals(activeNode)) {
            throw new IllegalStateException(node + " may act only during its own callback");
        }
    }

    private void send(NodeId source, NodeId destination, MessageBody body) {
        requireActive(source);
        Objects.requireNonNull(destination, "destination");
        if (!topology.contains(destination)) {
            throw new IllegalArgumentException("Unknown destination " + destination);
        }
        SimTime now = scheduler.now();
        var message = new Message(nextMessageId, source, destination, now, body);
        nextMessageId = Math.incrementExact(nextMessageId);
        trace.add(new TraceEvent.Sent(now, message));
        OptionalLong latency = topology.latency(source, destination);
        if (latency.isEmpty()) {
            trace.add(new TraceEvent.Dropped(now, message, DropReason.NO_LINK));
            return;
        }
        OptionalLong delay = seededDelay(source, destination, latency.getAsLong());
        if (delay.isEmpty()) {
            trace.add(new TraceEvent.Dropped(now, message, DropReason.LOST));
            return;
        }
        // ADR-0034: the records a message carries cross the link at the bandwidth's pace; no draws, no queue.
        long transmission = conditions.transmissionTicks(body.payload());
        scheduler.scheduleAt(now.plus(Math.addExact(delay.getAsLong(), transmission)), clock -> deliver(message));
    }

    /**
     * Link latency plus seeded jitter, or empty when the seeded loss draw drops the message.
     * Draw order on the link's own stream (ADR-0007): loss first (if any), then jitter.
     */
    private OptionalLong seededDelay(NodeId source, NodeId destination, long latency) {
        if (conditions.isFixed()) {
            return OptionalLong.of(latency);
        }
        SplitMix64 stream = linkStreams.computeIfAbsent(source, id -> new TreeMap<>())
                .computeIfAbsent(destination, id -> SplitMix64.stream(
                        conditions.seed(), LINK_DOMAIN, source.number(), destination.number()));
        if (conditions.lossPerMille() > 0 && stream.nextLong(1000) < conditions.lossPerMille()) {
            return OptionalLong.empty();
        }
        long jitter = conditions.maxJitterTicks() == 0 ? 0 : stream.nextLong(conditions.maxJitterTicks() + 1);
        return OptionalLong.of(Math.addExact(latency, jitter));
    }

    private void deliver(Message message) {
        NodeId destination = message.destination();
        if (crashed.contains(destination)) {
            trace.add(new TraceEvent.Dropped(scheduler.now(), message, DropReason.NODE_DOWN));
            return;
        }
        if (separated(message.source(), destination)) {
            trace.add(new TraceEvent.Dropped(scheduler.now(), message, DropReason.PARTITIONED));
            return;
        }
        trace.add(new TraceEvent.Delivered(scheduler.now(), message));
        Node node = nodes.get(destination);
        runAs(destination, () -> node.behavior().onMessage(node.context(), message));
    }

    private void startTimer(NodeId node, String name, long delayTicks) {
        requireActive(node);
        requireTimerName(name);
        if (delayTicks < 1) {
            throw new IllegalArgumentException("Timer delay must be at least one tick");
        }
        long due = Math.addExact(clocks.get(node).reading(scheduler.now().ticks()), delayTicks);
        schedule(node, name, due);
    }

    /** A new generation of the named timer, firing when the node's clock reaches {@code due}. */
    private void schedule(NodeId node, String name, long due) {
        long generation = nextTimerGeneration;
        nextTimerGeneration = Math.incrementExact(nextTimerGeneration);
        timers.computeIfAbsent(node, id -> new TreeMap<>()).put(name, new PendingTimer(generation, due));
        long tick = clocks.get(node).tickAt(due, scheduler.now().ticks());
        scheduler.scheduleAt(new SimTime(tick), clock -> fireTimer(node, name, generation));
    }

    private void cancelTimer(NodeId node, String name) {
        requireActive(node);
        requireTimerName(name);
        TreeMap<String, PendingTimer> pending = timers.get(node);
        if (pending != null) {
            pending.remove(name);
        }
    }

    /** Ignores stale firings (superseded, cancelled, or after a crash); otherwise calls the node. */
    private void fireTimer(NodeId node, String name, long generation) {
        TreeMap<String, PendingTimer> pending = timers.get(node);
        PendingTimer current = pending == null ? null : pending.get(name);
        if (current == null || current.generation() != generation) {
            return;
        }
        pending.remove(name);
        trace.add(new TraceEvent.TimerFired(scheduler.now(), node, name));
        Node target = nodes.get(node);
        runAs(node, () -> target.behavior().onTimer(target.context(), name));
    }

    private static void requireTimerName(String name) {
        Objects.requireNonNull(name, "timer name");
        if (name.isBlank()) {
            throw new IllegalArgumentException("Timer name must not be blank");
        }
    }

    private long draw(NodeId node, long bound) {
        requireActive(node);
        return nodeStreams.computeIfAbsent(node,
                id -> SplitMix64.stream(conditions.seed(), NODE_DOMAIN, id.number())).nextLong(bound);
    }

    private long drawDisk(NodeId node, long bound) {
        requireActive(node);
        return diskStreams.computeIfAbsent(node,
                id -> SplitMix64.stream(conditions.seed(), DISK_DOMAIN, id.number())).nextLong(bound);
    }

    private void observe(NodeId node, Observation observation) {
        requireActive(node);
        trace.add(new TraceEvent.Observed(scheduler.now(), node, Objects.requireNonNull(observation, "observation")));
    }

    private void crash(NodeId node) {
        if (crashed.add(node)) {
            timers.remove(node);
            trace.add(new TraceEvent.Crashed(scheduler.now(), node));
        }
    }

    private void recover(NodeId node) {
        if (crashed.remove(node)) {
            trace.add(new TraceEvent.Recovered(scheduler.now(), node));
            Node target = nodes.get(node);
            runAs(node, () -> target.behavior().onRecover(target.context()));
        }
    }

    private void partition(TreeSet<NodeId> side) {
        partitionSide = side;
        var rest = new ArrayList<NodeId>();
        for (NodeId node : topology.nodes()) {
            if (!side.contains(node)) {
                rest.add(node);
            }
        }
        trace.add(new TraceEvent.Partitioned(scheduler.now(), List.copyOf(side), rest));
    }

    private void heal() {
        if (!partitionSide.isEmpty()) {
            partitionSide = new TreeSet<>();
            trace.add(new TraceEvent.Healed(scheduler.now()));
        }
    }

    /** Re-times the node's pending timers, in name order, for the new rate. */
    private void changeClock(NodeId node, int rate) {
        NodeClock clock = clocks.get(node);
        if (clock.rate() == rate) {
            return;
        }
        clock.setRate(scheduler.now().ticks(), rate);
        trace.add(new TraceEvent.ClockChanged(scheduler.now(), node, rate));
        TreeMap<String, PendingTimer> pending = timers.get(node);
        if (pending != null) {
            new TreeMap<>(pending).forEach((name, timer) -> schedule(node, name, timer.due()));
        }
    }

    private void input(NodeId node, MessageBody body) {
        boolean up = !crashed.contains(node);
        trace.add(new TraceEvent.Input(scheduler.now(), node, body, up));
        if (up) {
            Node target = nodes.get(node);
            runAs(node, () -> target.behavior().onInput(target.context(), body));
        }
    }

    private record Node(NodeBehavior behavior, NodeContext context) {}

    private record PendingTimer(long generation, long due) {}

    /** One per node; it can act only for its own node and only during that node's callback. */
    private final class Context implements NodeContext {
        private final NodeId self;
        private final List<NodeId> neighbors;

        private Context(NodeId self) {
            this.self = self;
            this.neighbors = topology.neighbors(self);
        }

        @Override
        public NodeId self() {
            return self;
        }

        @Override
        public SimTime now() {
            return new SimTime(clocks.get(self).reading(scheduler.now().ticks()));
        }

        @Override
        public List<NodeId> neighbors() {
            return neighbors;
        }

        @Override
        public void send(NodeId destination, MessageBody body) {
            SimulatedNetwork.this.send(self, destination, body);
        }

        @Override
        public void startTimer(String name, long delayTicks) {
            SimulatedNetwork.this.startTimer(self, name, delayTicks);
        }

        @Override
        public void cancelTimer(String name) {
            SimulatedNetwork.this.cancelTimer(self, name);
        }

        @Override
        public long draw(long bound) {
            return SimulatedNetwork.this.draw(self, bound);
        }

        @Override
        public long drawDisk(long bound) {
            return SimulatedNetwork.this.drawDisk(self, bound);
        }

        @Override
        public void observe(Observation observation) {
            SimulatedNetwork.this.observe(self, observation);
        }
    }
}
