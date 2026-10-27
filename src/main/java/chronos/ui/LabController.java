package chronos.ui;

import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.visualization.ClusterView;
import chronos.visualization.LabSession;
import chronos.visualization.NodeView;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.Set;
import java.util.TreeSet;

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
 */
public final class LabController {
    private LabSession session;
    private final TreeSet<NodeId> selection = new TreeSet<>();
    private final List<Runnable> listeners = new ArrayList<>();
    private ClusterView view;
    private String message = "";

    public LabController(LabSession session) {
        this.session = Objects.requireNonNull(session, "session");
        this.view = session.view();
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

    public void step(long ticks) {
        attempt(() -> session.advance(ticks), "");
    }

    /** Re-executes the run up to {@code ticks} earlier; actions after that point are dropped. */
    public void rewind(long ticks) {
        long target = Math.max(0, session.now().ticks() - ticks);
        attempt(() -> session = session.rewoundTo(new SimTime(target)), "Rewound to t=" + target);
    }

    /** A new run with the same setup and no actions. */
    public void reset() {
        session = new LabSession(session.setup());
        changed("New run");
    }

    public boolean canCrash() {
        return single().filter(node -> view.isServer(node) && view.node(node).status() != NodeView.Status.DOWN)
                .isPresent() && !view.failed();
    }

    public void crashSelected() {
        attempt(() -> session.crash(only()), "Crashed " + selectionText());
    }

    public boolean canRecover() {
        return single().filter(node -> view.isServer(node) && view.node(node).status() == NodeView.Status.DOWN)
                .isPresent() && !view.failed();
    }

    public void recoverSelected() {
        attempt(() -> session.recover(only()), "Recovered " + selectionText());
    }

    /** True when the selection is a non-empty proper subset of the nodes, clients included. */
    public boolean canPartition() {
        return !selection.isEmpty() && selection.size() < view.nodes().size() + view.clients().size() && !view.failed();
    }

    public void partitionSelected() {
        attempt(() -> session.partition(selection), "Partitioned " + selectionText() + " from the rest");
    }

    public boolean canHeal() {
        return !view.partitionSide().isEmpty() && !view.failed();
    }

    public void heal() {
        attempt(session::heal, "Healed");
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
        attempt(() -> session.clock(node, rate), node + "'s clock runs at " + rate + "/1000");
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
            attempt(() -> session.addServer(leader.get(), server), "Asked " + leader.get() + " to add " + server);
        } else {
            attempt(() -> session.removeServer(leader.get(), server), "Asked " + leader.get() + " to remove " + server);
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
        attempt(() -> session.transfer(leader.get(), target), "Asked " + leader.get() + " to transfer to " + target);
    }

    /** Asks whichever node leads now to hand its leadership to a target it chooses (ADR-0033). */
    public void transferAuto() {
        Optional<NodeId> leader = view.leader();
        if (leader.isEmpty()) {
            changed("No leader now to transfer from");
            return;
        }
        attempt(() -> session.autoTransfer(leader.get()), "Asked " + leader.get() + " to transfer to a target it chooses");
    }

    private void send(NodeId node, String command) {
        String text = command.strip();
        if (text.isEmpty()) {
            changed("Type a command first, for example x=1");
            return;
        }
        attempt(() -> session.command(node, text),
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

    private void changed(String newMessage) {
        message = newMessage;
        view = session.view();
        listeners.forEach(Runnable::run);
    }
}
