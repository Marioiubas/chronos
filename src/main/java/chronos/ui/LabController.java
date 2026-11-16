package chronos.ui;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.visualization.ClusterView;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.NodeView;
import chronos.visualization.TimeAxis;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.OptionalLong;
import java.util.Set;
import java.util.TreeSet;
import java.util.function.Function;

/**
 * The laboratory's UI state and the only place buttons reach the session (ADR-0010).
 * It holds the current {@link LabSession}, the node selection, the latest
 * {@link ClusterView}, and a one-line message. It uses no Swing, so it can be tested
 * without a display. Must be used on one thread (the Event Dispatch Thread in the window).
 *
 * <p>A rejected control does not throw to the caller: its reason becomes the message,
 * the session is unchanged, and listeners are told to refresh.
 *
 * <p>With clients (ADR-0022), "send to selected" on a client hands it an operation; only a
 * server can be crashed, recovered, or handed leadership, and a partition may cut clients off
 * with servers.
 *
 * <p>The time axis (ADR-0037) moves the run to a clicked tick ({@link #goTo}). Going back re-executes the run up to
 * that tick, as Rewind does, but keeps the run it left as a recording ahead: stepping, playing, or a click ahead
 * re-executes the recording's actions at their ticks, until the session reaches the recording's end. A control, Rewind,
 * or Reset starts a new branch and drops the recording, and says so. Without a click on the axis there is never a
 * recording, and every control behaves as before.
 *
 * <p>Run files (ADR-0039): a controller can start at tick 0 of a recorded run with the rest as the recording ahead
 * ({@link #following}), and Save run hands the run the window holds to a saver the laboratory was given
 * ({@link #saveWith}); the file I/O stays in the saver, outside {@code ui}.
 */
public final class LabController {
    /** The end of a message whose control dropped the recording ahead (ADR-0037). */
    static final String DROPPED = "; the run ahead was dropped";

    private LabSession session;
    /**
     * The run left by the latest click back on the axis, or null for none (ADR-0037). While it is not null,
     * {@link #session} is its beginning: the same setup, its actions the recording's first ones, the recording's other
     * actions later than now, and the recording's last tick later than now.
     */
    private LabSession ahead;
    private final TreeSet<NodeId> selection = new TreeSet<>();
    private final List<Runnable> listeners = new ArrayList<>();
    private ClusterView view;
    private String message = "";
    /** ADR-0039: writes a run where the laboratory was told to save it and says where, or null without one. */
    private Function<LabSession, String> saver;

    public LabController(LabSession session) {
        this.session = Objects.requireNonNull(session, "session");
        this.view = session.view();
    }

    /**
     * A controller at tick 0 of a recorded {@code run}, with the rest of the run as the recording ahead (ADR-0037,
     * ADR-0039): Step, Play, and clicks on the time axis follow it, a control branches off it. The actions at tick 0
     * are applied, as a click back to tick 0 applies them. A run that ends at tick 0 has nothing ahead.
     */
    public static LabController following(LabScript run) {
        LabSession recorded = LabSession.replay(run);
        if (run.end().ticks() == 0) {
            var controller = new LabController(recorded);
            controller.changed("Opened a run that ends at t=0");
            return controller;
        }
        var controller = new LabController(recorded.rewoundTo(SimTime.ZERO));
        controller.ahead = recorded;
        controller.changed("Opened a run to t=" + run.end().ticks() + ": step, play, or click the time axis to follow"
                + " it");
        return controller;
    }

    /**
     * Lets Save run write the run the window holds through {@code saver} (ADR-0039), which returns the message to show:
     * the recording ahead if there is one, which the session begins, else the session's own run.
     */
    public void saveWith(Function<LabSession, String> saver) {
        this.saver = Objects.requireNonNull(saver, "saver");
        changed(message);
    }

    /** True when the laboratory was told where to save runs. */
    public boolean canSave() {
        return saver != null;
    }

    /**
     * Saves the run the window holds (ADR-0039): the recording ahead if any, else the session's run so far. A saver
     * that cannot write says why, and the reason becomes the message.
     */
    public void save() {
        if (saver == null) {
            changed("Start the laboratory with out=FILE to save its runs");
            return;
        }
        LabSession run = ahead != null ? ahead : session;
        String outcome;
        try {
            outcome = saver.apply(run);
        } catch (IllegalArgumentException | IllegalStateException refused) {
            outcome = refused.getMessage();
        }
        changed(outcome);
    }

    /** Runs after every change, so the window can redraw from {@link #view()}. */
    public void addListener(Runnable listener) {
        listeners.add(Objects.requireNonNull(listener, "listener"));
    }

    public ClusterView view() {
        return view;
    }

    public Set<NodeId> selection() {
        return Set.copyOf(selection);
    }

    /** The last outcome worth telling the user, for example why a control was refused. */
    public String message() {
        return message;
    }

    /** The current session's script, ready to copy into a file for {@code script} or {@code render}. */
    public String script() {
        return session.script().format();
    }

    /** Selects one node, or with {@code extend} toggles it in a multi-node selection. */
    public void select(NodeId node, boolean extend) {
        if (!extend) {
            selection.clear();
            selection.add(node);
        } else if (!selection.remove(node)) {
            selection.add(node);
        }
        changed("");
    }

    public void clearSelection() {
        selection.clear();
        changed("");
    }

    /** Advances {@code ticks}; along the recording ahead, if there is one, re-executing its actions (ADR-0037). */
    public void step(long ticks) {
        attempt(() -> {
            if (ticks < 0) {
                session.advance(ticks); // refused with the session's message, as before ADR-0037
            }
            forwardTo(session.now().ticks() + ticks);
        }, "");
    }

    /**
     * Re-executes the run up to {@code ticks} earlier; actions after that point are dropped (ADR-0010), and so is any
     * recording ahead (ADR-0037).
     */
    public void rewind(long ticks) {
        long target = Math.max(0, session.now().ticks() - ticks);
        String dropped = ahead != null ? DROPPED : "";
        attempt(() -> {
            session = session.rewoundTo(new SimTime(target));
            ahead = null;
        }, "Rewound to t=" + target + dropped);
    }

    /**
     * Moves the run to {@code tick}, as a click on the time axis does (ADR-0037). Back: re-executes the recorded run up
     * to that tick (ADR-0010's rewind) and keeps it as the recording ahead. Forward: re-executes the recording ahead up
     * to that tick, and then, or without a recording, advances without actions. Nothing is recorded in the script but
     * the actions re-executed.
     */
    public void goTo(long tick) {
        if (tick < 0) {
            throw new IllegalArgumentException("Ticks are not negative: " + tick);
        }
        long now = session.now().ticks();
        if (tick < now) {
            LabSession recorded = ahead != null ? ahead : session;
            attempt(() -> {
                session = recorded.rewoundTo(new SimTime(tick));
                ahead = recorded;
            }, "Back at t=" + tick + "; the run to t=" + recorded.now().ticks() + " is kept ahead");
        } else if (tick > now) {
            attempt(() -> forwardTo(tick), "At t=" + tick + (ahead != null && tick < ahead.now().ticks()
                    ? "; the run to t=" + ahead.now().ticks() + " is kept ahead" : ""));
        }
    }

    /** The run the time axis shows: the recording ahead if there is one, else the session's own run (ADR-0037). */
    public TimeAxis axis() {
        return TimeAxis.of(ahead != null ? ahead : session);
    }

    /** The last tick of the recording ahead, if a click back left one (ADR-0037). */
    public OptionalLong aheadTo() {
        return ahead == null ? OptionalLong.empty() : OptionalLong.of(ahead.now().ticks());
    }

    /** A new run with the same setup and no actions; any recording ahead is dropped (ADR-0037). */
    public void reset() {
        String dropped = ahead != null ? DROPPED : "";
        session = new LabSession(session.setup());
        ahead = null;
        changed("New run" + dropped);
    }

    /** Along the recording ahead up to its end, then without actions; drops the recording once it is reached. */
    private void forwardTo(long tick) {
        if (ahead != null) {
            long along = Math.min(tick, ahead.now().ticks());
            session.follow(ahead.script(), new SimTime(along));
            if (along == ahead.now().ticks()) {
                ahead = null;
            }
        }
        session.advanceTo(new SimTime(tick));
    }

    public boolean canCrash() {
        return single().filter(node -> view.isServer(node) && view.node(node).status() != NodeView.Status.DOWN)
                .isPresent() && !view.failed();
    }

    public void crashSelected() {
        act(() -> session.crash(only()), "Crashed " + selectionText());
    }

    public boolean canRecover() {
        return single().filter(node -> view.isServer(node) && view.node(node).status() == NodeView.Status.DOWN)
                .isPresent() && !view.failed();
    }

    public void recoverSelected() {
        act(() -> session.recover(only()), "Recovered " + selectionText());
    }

    /** True when the selection is a non-empty proper subset of the nodes, clients included. */
    public boolean canPartition() {
        return !selection.isEmpty() && selection.size() < view.nodes().size() + view.clients().size() && !view.failed();
    }

    public void partitionSelected() {
        act(() -> session.partition(selection), "Partitioned " + selectionText() + " from the rest");
    }

    public boolean canHeal() {
        return !view.partitionSide().isEmpty() && !view.failed();
    }

    public void heal() {
        act(session::heal, "Healed");
    }

    /** Sends to whichever node leads now and records that node; refuses if nobody leads. */
    public void sendToLeader(String command) {
        Optional<NodeId> leader = view.leader();
        if (leader.isEmpty()) {
            changed("No leader now: select a node to send the command anyway");
            return;
        }
        send(leader.get(), command);
    }

    public boolean canSendToSelected() {
        return single().isPresent() && !view.failed();
    }

    public void sendToSelected(String command) {
        if (single().isEmpty()) {
            changed("Select exactly one node first");
            return;
        }
        send(only(), command);
    }

    /** True when one server is selected (ADR-0024): its clock can be set, down or up. */
    public boolean canSetClock() {
        return single().filter(view::isServer).isPresent() && !view.failed();
    }

    /** Sets the selected server's clock rate from the text typed, in parts per thousand (ADR-0024). */
    public void setClockOfSelected(String rateText) {
        if (single().filter(view::isServer).isEmpty()) {
            changed("Select exactly one server first");
            return;
        }
        int rate;
        try {
            rate = Integer.parseInt(rateText.strip());
        } catch (NumberFormatException notANumber) {
            changed("Type a rate from 1 to 4000 per thousand, for example 500");
            return;
        }
        NodeId node = only();
        act(() -> session.clock(node, rate), node + "'s clock runs at " + rate + "/1000");
    }

    public boolean canTransferToSelected() {
        return single().filter(view::isServer).isPresent() && view.leader().isPresent() && !view.failed();
    }

    /** ADR-0033: an automatic transfer needs no selection, only a leader. */
    public boolean canTransferAuto() {
        return view.leader().isPresent() && !view.failed();
    }

    /** Whether the selected node is a server outside the leader's membership, which it could add (ADR-0026). */
    public boolean canAddSelected() {
        return single().filter(view::isServer).filter(view::outsideMembership).isPresent() && view.leader().isPresent()
                && !view.failed();
    }

    /** Whether the selected node is a member of the leader's membership, which it could remove (ADR-0026). */
    public boolean canRemoveSelected() {
        return single().filter(view::isServer).filter(node -> !view.outsideMembership(node)).isPresent()
                && view.leader().isPresent() && !view.failed();
    }

    /** Asks whichever node leads now to add the selected server (ADR-0026). */
    public void addSelected() {
        changeMembership(true);
    }

    /** Asks whichever node leads now to remove the selected server (ADR-0026). */
    public void removeSelected() {
        changeMembership(false);
    }

    private void changeMembership(boolean add) {
        Optional<NodeId> leader = view.leader();
        if (leader.isEmpty()) {
            changed("No leader now to change the membership");
            return;
        }
        if (single().isEmpty()) {
            changed("Select exactly one node first");
            return;
        }
        NodeId server = only();
        if (add) {
            act(() -> session.addServer(leader.get(), server), "Asked " + leader.get() + " to add " + server);
        } else {
            act(() -> session.removeServer(leader.get(), server), "Asked " + leader.get() + " to remove " + server);
        }
    }

    /** Asks whichever node leads now to hand its leadership to the selected node (ADR-0019). */
    public void transferToSelected() {
        Optional<NodeId> leader = view.leader();
        if (leader.isEmpty()) {
            changed("No leader now to transfer from");
            return;
        }
        if (single().isEmpty()) {
            changed("Select exactly one node first");
            return;
        }
        NodeId target = only();
        act(() -> session.transfer(leader.get(), target), "Asked " + leader.get() + " to transfer to " + target);
    }

    /** Asks whichever node leads now to hand its leadership to a target it chooses (ADR-0033). */
    public void transferAuto() {
        Optional<NodeId> leader = view.leader();
        if (leader.isEmpty()) {
            changed("No leader now to transfer from");
            return;
        }
        act(() -> session.autoTransfer(leader.get()), "Asked " + leader.get() + " to transfer to a target it chooses");
    }

    private void send(NodeId node, String command) {
        String text = command.strip();
        if (text.isEmpty()) {
            changed("Type a command first, for example x=1");
            return;
        }
        act(() -> session.command(node, text),
                (view.isServer(node) ? "Sent " + text + " to " : "Handed " + text + " to client ") + node);
    }

    private Optional<NodeId> single() {
        return selection.size() == 1 ? Optional.of(selection.first()) : Optional.empty();
    }

    private NodeId only() {
        if (selection.size() != 1) {
            throw new IllegalStateException("Select exactly one node first");
        }
        return selection.first();
    }

    private String selectionText() {
        return selection.toString().replace("[", "").replace("]", "");
    }

    private void attempt(Runnable change, String success) {
        try {
            change.run();
            changed(success);
        } catch (IllegalArgumentException | IllegalStateException refused) {
            changed(refused.getMessage());
        }
    }

    /**
     * A control: like {@link #attempt}; a control the session recorded starts a new branch and drops any recording
     * ahead, even if the run then failed in it (ADR-0037). A control refused before it was recorded keeps the
     * recording.
     */
    private void act(Runnable control, String success) {
        String dropped = ahead != null ? DROPPED : "";
        attempt(() -> {
            int applied = session.actions().size();
            try {
                control.run();
            } finally {
                if (session.actions().size() != applied) {
                    ahead = null;
                }
            }
        }, success + dropped);
    }

    private void changed(String newMessage) {
        message = newMessage;
        view = session.view();
        listeners.forEach(Runnable::run);
    }
}
