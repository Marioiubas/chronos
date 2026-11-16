import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import chronos.ui.LabController;
import chronos.ui.LabWindow;
import chronos.visualization.ClusterView;
import chronos.visualization.EntryView;
import chronos.visualization.LabAction;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import chronos.visualization.TimeAxis;
import java.awt.AWTException;
import java.awt.Component;
import java.awt.Container;
import java.awt.GraphicsEnvironment;
import java.awt.Point;
import java.awt.Rectangle;
import java.awt.Robot;
import java.awt.event.InputEvent;
import java.awt.event.KeyEvent;
import java.io.IOException;
import java.lang.reflect.InvocationTargetException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.atomic.AtomicReference;
import javax.imageio.ImageIO;
import javax.swing.AbstractButton;
import javax.swing.JComponent;
import javax.swing.JFrame;
import javax.swing.JTextField;
import javax.swing.SwingUtilities;

/**
 * Manual laboratory walkthrough on a real (possibly virtual) display, outside {@code verify}:
 *
 * <pre>
 * java tools/Chronos.java build
 * xvfb-run -a -s "-screen 0 1440x960x24" java -cp build/classes/main tools/LabWalkthrough.java OUT_DIR [snapshot=N] [leasevote=on]
 *     [expiry=T] [lease=B] [batchreads=on] [spares=N] [regions=LETTERS far=TICKS] [drift=D] [bandwidth=B]
 *     [chunk=C] [anchor=on] [disk=D [persist=later] [torn=on]]
 *     [clients=N [reads=MODE] [window=W] [fifo=on] [seen=on]]
 * </pre>
 *
 * It opens the window, then acts like a user: the mouse pointer clicks nodes and buttons,
 * the keyboard types a command, Play runs on wall-clock time, and the leader is asked to
 * transfer its leadership to the next node, and then (ADR-0033) to a target it chooses itself,
 * with the inspector's Transfer (auto). It saves a screenshot
 * after each step, the recorded script, and a parity verdict: the script replayed
 * headlessly must give the same view (nodes, partition, messages in flight, and the last
 * trace lines) as the window shows. With {@code snapshot=N} the lab compacts every N applied
 * entries (ADR-0020), so the inspector and canvas show a snapshot and the script's header
 * carries the threshold. With {@code leasevote=on} servers refuse votes while they hear from a
 * leader (ADR-0021), so the transfer must get through on its election's flag, and the header
 * carries {@code leasevote=on}. With {@code clients=N} (ADR-0022) the lab has clients after the
 * servers: the first writes {@code x=2} and the last reads {@code x}, clicked and typed like the rest.
 * With {@code expiry=T} too (ADR-0023) the clients register; the first is then cut off for longer
 * than the timeout and healed, and the window should show its session expired. With {@code lease=B}
 * (ADR-0024; it needs {@code leasevote=on}) the leader's lease shows in the inspector, and the
 * clock control halves the leader's clock; the script records it as a {@code clock} line. With
 * {@code spares=N} (ADR-0026) the first spare is added with Add to cluster, and then a member that
 * does not lead is removed with Remove from cluster; the script records {@code add} and
 * {@code remove} lines. With {@code batchreads=on} (ADR-0027) the leader batches reads; the
 * script's header carries it. With {@code fifo=on} (ADR-0028; it needs clients and a window of at least 2)
 * the first client writes {@code y=1} and is cut off at once, so the request is lost; healed, it
 * writes {@code y=2}, which names {@code y=1}: the event log must show the leader's
 * {@code RequestHeld}, and once {@code y=1} is retried both complete, in that order in the leader's log.
 * With {@code drift=D} (ADR-0029) every server's clock draws its rate from 1000 ± D at seed 0: the
 * inspector's clock row shows each drawn rate, and the script's header carries {@code drift=D}.
 * With {@code bandwidth=B}, {@code chunk=C}, and {@code anchor=on} (ADR-0034) every link carries B records per
 * tick, snapshots go in chunks of C records, and a follower one reply behind gets AppendEntries anchored at the
 * snapshot; the script's header carries them. With {@code regions=LETTERS far=TICKS} (ADR-0035; one letter per
 * member and then per spare) the servers sit in regions, 2 ticks apart within one and {@code far} between two,
 * each client with the member it reads at: messages between regions travel visibly slower on the canvas, a
 * serializable client shows its home, and the script's header carries {@code regions=} and {@code far=}. With
 * {@code seen=on} (ADR-0036; it needs clients) the clients send the highest index they have seen: the first client
 * writes {@code z=1} and then reads {@code z}; the read must give 1, the event log must show its query carrying
 * {@code seen=}, and the script's header carries {@code seen=on}; then the second client, which sits with server 2,
 * writes {@code w=1} and reads {@code w} at its home: the read must give 1, and any hold (a {@code QueryHeld} note in
 * the event log) is printed. With {@code disk=D} (ADR-0038), and with it {@code persist=later} and {@code torn=on},
 * every server has a disk that syncs D ticks after its first unsynced write: after {@code x=1} the leader is sent
 * {@code d=1} and crashed at once, while the entry is not yet on its disk, then recovered 10 ticks later; the time axis
 * must show a {@code DISK} mark for its restore, and the script's header carries the disk. Every walkthrough also
 * checks that the saved script parses back to the same text, its header included. At the end (ADR-0037) it clicks the time axis: back to the tick
 * before the recorded partition, where the window must equal a headless replay of the script up to that tick; forward
 * at the run's end, which must give the same view and script back; zoom in and out; and back again, where a command
 * starts a new branch and drops the run kept ahead. Last (ADR-0039) it clicks the axis back again and presses Save run,
 * which writes the whole run, the part kept ahead included, to {@code walkthrough.run}; the file must open again as
 * {@code lab walkthrough.run out=again.run} opens it, in a new window at tick 0 with the run ahead and Save run
 * enabled, where +10 twice and a click at the run's end must give the same script and the view a headless replay gives,
 * and Save run there must write {@code again.run}, which opens to the same run.
 *
 * <p>A walkthrough that fails disposes its window and exits with status 1, so a lost click
 * cannot leave the window, and the JVM, running.
 */
public final class LabWalkthrough {
    private final Robot robot;
    private final Path out;
    private final LabSetup setup;
    private final List<String> log = new ArrayList<>();
    private LabController controller;
    private JFrame frame;
    private int shot;

    private LabWalkthrough(Path out, LabSetup setup) throws AWTException {
        this.robot = new Robot();
        this.robot.setAutoDelay(40);
        this.out = out;
        this.setup = setup;
    }

    public static void main(String[] args) throws Exception {
        LabSetup setup = LabSetup.DEFAULT;
        int clients = 0;
        ReadMode reads = ReadMode.READ_INDEX;
        int window = 1;
        int lease = 0;
        int spares = 0;
        boolean fifo = false;
        boolean seen = false;
        int maxSessions = 0;
        String regions = null;
        Long far = null;
        int disk = 0; // ADR-0038: a disk, then answering early and torn writes
        boolean later = false;
        boolean torn = false;
        boolean valid = args.length >= 1;
        for (int i = 1; valid && i < args.length; i++) {
            if (args[i].startsWith("snapshot=")) {
                setup = setup.withSnapshotThreshold(Integer.parseInt(args[i].substring("snapshot=".length())));
            } else if (args[i].startsWith("expiry=")) {
                setup = setup.withSessionTimeout(Long.parseLong(args[i].substring("expiry=".length())));
            } else if (args[i].startsWith("maxsessions=")) {
                maxSessions = Integer.parseInt(args[i].substring("maxsessions=".length()));
            } else if (args[i].equals("leasevote=on")) {
                setup = setup.withVoteLease(true);
            } else if (args[i].equals("batchreads=on")) {
                setup = setup.withBatchReads(true);
            } else if (args[i].startsWith("lease=")) {
                lease = Integer.parseInt(args[i].substring("lease=".length()));
            } else if (args[i].startsWith("spares=")) {
                spares = Integer.parseInt(args[i].substring("spares=".length()));
            } else if (args[i].startsWith("regions=")) {
                regions = args[i].substring("regions=".length());
            } else if (args[i].startsWith("far=")) {
                far = Long.parseLong(args[i].substring("far=".length()));
            } else if (args[i].startsWith("clients=")) {
                clients = Integer.parseInt(args[i].substring("clients=".length()));
            } else if (args[i].startsWith("reads=")) {
                reads = ReadMode.parse(args[i].substring("reads=".length()));
            } else if (args[i].startsWith("window=")) {
                window = Integer.parseInt(args[i].substring("window=".length()));
            } else if (args[i].equals("fifo=on")) {
                fifo = true;
            } else if (args[i].equals("seen=on")) {
                seen = true;
            } else if (args[i].startsWith("drift=")) {
                // The walkthrough runs at seed 0 without jitter or loss; only the drift (and a bandwidth) is chosen.
                int drift = Integer.parseInt(args[i].substring("drift=".length()));
                setup = setup.with(new NetworkConditions(0, 0, 0, drift, setup.conditions().bandwidth()));
            } else if (args[i].startsWith("bandwidth=")) {
                int bandwidth = Integer.parseInt(args[i].substring("bandwidth=".length()));
                setup = setup.with(setup.conditions().withBandwidth(bandwidth));
            } else if (args[i].startsWith("chunk=")) {
                setup = setup.withSnapshotChunk(Integer.parseInt(args[i].substring("chunk=".length())));
            } else if (args[i].equals("anchor=on")) {
                setup = setup.withSnapshotAnchor(true);
            } else if (args[i].startsWith("disk=")) {
                disk = Integer.parseInt(args[i].substring("disk=".length()));
            } else if (args[i].equals("persist=later")) {
                later = true;
            } else if (args[i].equals("torn=on")) {
                torn = true;
            } else {
                valid = false;
            }
        }
        if (!valid || ((later || torn) && disk == 0) || (fifo && (clients == 0 || window < 2)) || (seen && clients == 0) || ((regions == null) != (far == null))
                || (maxSessions > 0 && (clients == 0 || setup.config().sessionTimeout() == 0))
                || GraphicsEnvironment.isHeadless()) {
            System.err.println("Usage (needs a display, e.g. xvfb-run): java -cp build/classes/main tools/LabWalkthrough.java"
                    + " OUT_DIR [snapshot=N] [leasevote=on] [expiry=T] [lease=B] [batchreads=on] [spares=N]"
                    + " [regions=LETTERS far=TICKS] [drift=D] [bandwidth=B] [chunk=C] [anchor=on] [maxsessions=N]"
                    + " [disk=D [persist=later] [torn=on]]"
                    + " [clients=N [reads=MODE] [window=W] [fifo=on] [seen=on]]; fifo=on needs clients and a window of at"
                    + " least 2, seen=on needs clients (ADR-0036),"
                    + " maxsessions=N needs clients and expiry=T (ADR-0030), and regions= and far= come together"
                    + " (ADR-0035)");
            System.exit(2);
        }
        setup = setup.withLeaseBound(lease).withSpares(spares).withDisk(disk, later, torn);
        if (regions != null) {
            // ADR-0035: the letters name the members and then the spares, so they come after spares=N.
            setup = setup.withRegions(regions, far);
        }
        if (clients > 0) {
            setup = setup.withClients(clients, reads, window).withFifo(fifo).withSeen(seen).withMaxSessions(maxSessions);
        }
        Path out = Path.of(args[0]);
        Files.createDirectories(out);
        var walkthrough = new LabWalkthrough(out, setup);
        try {
            walkthrough.run();
        } catch (Exception | AssertionError failed) {
            failed.printStackTrace();
            walkthrough.abandon();
            System.exit(1);
        }
    }

    /** Closes the window after a failure, so that nothing keeps the JVM running. */
    private void abandon() {
        try {
            Files.write(out.resolve("walkthrough.log"), log, StandardCharsets.UTF_8);
            if (frame != null) {
                onEdt(frame::dispose);
            }
        } catch (Exception ignored) {
            // Exiting anyway: the failure already printed is what matters.
        }
    }

    private void run() throws Exception {
        onEdt(() -> {
            controller = new LabController(new LabSession(setup));
            // Left where it opens: under Xvfb, without a window manager, a moved window can stay where Java
            // last heard it was, so every click computed from its old place missed (found at the v1.13 lab step).
            frame = LabWindow.open(controller);
        });
        awaitReady();
        var size = new AtomicReference<String>();
        onEdt(() -> {
            Rectangle usable = GraphicsEnvironment.getLocalGraphicsEnvironment().getMaximumWindowBounds();
            size.set(frame.getWidth() + "x" + frame.getHeight() + " on a usable screen of " + usable.width + "x"
                    + usable.height);
        });
        log.add("window " + size.get() + " (ADR-0037: clamped to the screen if larger)");
        System.out.println(log.getLast());
        screenshot("open");

        startPlay();
        robot.delay(4000);
        click(button("Pause"));
        settle();
        note("after Play for about 4 s");
        screenshot("elected");

        clickNode(1, false);
        clickInto(textField());
        selectAllAndType("x=1");
        click(button("Send to leader"));
        click(button("+10"));
        settle();
        note("sent x=1 to the leader, then +10");
        screenshot("committed");

        if (setup.config().diskDelay() > 0) {
            // ADR-0038 (plan audit m2): the leader appends d=1, a write its disk does not hold yet, and crashes at the same
            // tick; recovered 10 ticks later, it restores what its disk kept, and the axis marks the restore.
            var crashing = new AtomicReference<Integer>();
            onEdt(() -> crashing.set(controller.view().leader().map(NodeId::number).orElse(1)));
            clickNode(crashing.get(), false);
            clickInto(textField());
            selectAllAndType("d=1");
            click(button("Send to selected"));
            click(button("Crash"));
            click(button("+10"));
            click(button("Recover"));
            click(button("Step"));
            settle();
            var marks = new AtomicReference<List<String>>();
            onEdt(() -> marks.set(controller.axis().marks().stream().filter(mark -> mark.kind() == TimeAxis.Kind.DISK)
                    .map(mark -> "t=" + mark.tick() + " " + mark.node() + " " + mark.text()).toList()));
            note("sent d=1 to the leader n" + crashing.get() + " and crashed it at once, then +10, Recover, and a step:"
                    + " DISK marks " + marks.get());
            if (marks.get().isEmpty()) {
                throw new AssertionError("The time axis shows no DISK mark after n" + crashing.get() + "'s restore");
            }
            screenshot("disk");
            // A leader again before the next steps: they send to it, and with none the toolbar's label is wider, which
            // can push its last button past the window's edge.
            var leading = new AtomicReference<Boolean>(false);
            for (int i = 0; i < 12 && !leading.get(); i++) {
                click(button("+10"));
                settle();
                onEdt(() -> leading.set(controller.view().leader().isPresent()));
            }
            note("then +10 until a leader is elected again: " + leading.get());
            if (!leading.get()) {
                throw new AssertionError("No leader within 120 ticks of n" + crashing.get() + "'s recovery");
            }
        }

        if (setup.config().leaseBound() > 0) {
            var leader = new AtomicReference<Integer>();
            onEdt(() -> leader.set(controller.view().leader().map(NodeId::number).orElse(1)));
            clickNode(leader.get(), false);
            settle();
            noteClock("selected the leader n" + leader.get() + ": its lease (ADR-0024)", leader.get());
            clickInto(rateField());
            selectAllAndType("500");
            click(button("Set clock"));
            click(button("+10"));
            settle();
            noteClock("set n" + leader.get() + "'s clock to 500/1000 with the clock control, then +10", leader.get());
            screenshot("clock");
        }

        if (setup.clients() > 0) {
            clickClient(1);
            clickInto(textField());
            selectAllAndType("x=2");
            click(button("Send to selected"));
            clickClient(setup.clients());
            clickInto(textField());
            selectAllAndType("?x");
            click(button("Send to selected"));
            click(button("+10"));
            click(button("+10"));
            settle();
            note("client " + setup.clientNodes().getFirst() + " wrote x=2, then client " + setup.clientNodes().getLast()
                    + " read x (" + setup.reads().label() + "), then +20");
            screenshot("clients");
        }

        if (setup.fifo()) {
            // ADR-0028: client 1 knows the leader now. Its y=1 is lost on a partition; y=2, sent after the heal,
            // names y=1, so the leader holds it until y=1's retry arrives.
            clickClient(1);
            clickInto(textField());
            selectAllAndType("y=1");
            click(button("Send to selected"));
            click(button("Partition"));
            for (int step = 0; step < 3; step++) {
                click(button("Step"));
            }
            click(button("Heal"));
            clickInto(textField());
            selectAllAndType("y=2");
            click(button("Send to selected"));
            click(button("Step"));
            click(button("Step"));
            settle();
            var held = new AtomicReference<List<String>>();
            onEdt(() -> held.set(controller.view().recentEvents().stream()
                    .filter(line -> line.contains("RequestHeld[request=" + setup.clientNodes().getFirst() + "#")).toList()));
            note("client " + setup.clientNodes().getFirst() + " wrote y=1, cut off at once (lost), healed, wrote y=2,"
                    + " then two steps; held: " + held.get());
            if (held.get().isEmpty()) {
                throw new AssertionError("The event log shows no RequestHeld for client " + setup.clientNodes().getFirst());
            }
            screenshot("held");
            for (int i = 0; i < 6; i++) {
                click(button("+10"));
            }
            settle();
            var order = new AtomicReference<String>();
            onEdt(() -> {
                var view = controller.view();
                var statuses = view.client(setup.clientNodes().getFirst()).operations().stream()
                        .filter(operation -> operation.text().startsWith("y=")).map(operation -> operation.status().name())
                        .toList();
                var log = view.leader().map(id -> view.node(id).log().stream().map(EntryView::command)
                        .filter(command -> command.startsWith("y=")).distinct().toList()).orElse(List.of());
                order.set("y statuses=" + statuses + " leader's log=" + log);
            });
            note("then +60: " + order.get());
            if (!order.get().equals("y statuses=[DONE, DONE] leader's log=[y=1, y=2]")) {
                throw new AssertionError("Expected y=1 and y=2 completed, in that order: " + order.get());
            }
            screenshot("released");
        }

        if (setup.seen()) {
            // ADR-0036: client 1 knows the leader now; it writes z=1, and its read of z, sent once the write succeeded,
            // carries the index of that write, so whichever server answers it has applied z=1.
            clickClient(1);
            clickInto(textField());
            selectAllAndType("z=1");
            click(button("Send to selected"));
            clickInto(textField());
            selectAllAndType("?z");
            click(button("Send to selected"));
            var answer = new AtomicReference<String>();
            var tracked = new java.util.TreeSet<String>();
            for (int i = 0; i < 4; i++) {
                click(button("+10"));
                settle();
                onEdt(() -> controller.view().recentEvents().stream().filter(line -> line.contains("ClientQuery[")
                        && line.contains("key=z") && line.contains(", seen=")).forEach(tracked::add));
            }
            onEdt(() -> answer.set(controller.view().client(setup.clientNodes().getFirst()).operations().stream()
                    .filter(operation -> operation.text().equals("?z"))
                    .map(operation -> operation.status() + ":" + operation.answer()).findFirst().orElse("none")));
            note("client " + setup.clientNodes().getFirst() + " wrote z=1 and read z, then +40: " + answer.get()
                    + "; queries with seen: " + tracked);
            if (!answer.get().startsWith("DONE:1 @") || tracked.isEmpty()) { // an answer shows its value @ its index
                throw new AssertionError("Expected the read of z to give 1, its query carrying seen=: " + answer.get());
            }
            screenshot("seen");
            if (setup.clients() >= 2) {
                // Client 2 sits with server 2 (in region b under regions=abbaa, away from a leader in a): it writes w=1
                // and reads w at its home in follower or serializable mode. If the home has not heard of the commit when
                // the read arrives, it holds the read, which shows as a QueryHeld note in the event log. The holds are
                // printed, not required: whether one happens depends on when the leader's next message reaches the home.
                NodeId second = setup.clientNodes().get(1);
                clickClient(2);
                clickInto(textField());
                selectAllAndType("w=1");
                click(button("Send to selected"));
                clickInto(textField());
                selectAllAndType("?w");
                click(button("Send to selected"));
                var holds = new java.util.TreeSet<String>();
                for (int i = 0; i < 4; i++) {
                    click(button("+10"));
                    settle();
                    onEdt(() -> controller.view().recentEvents().stream()
                            .filter(line -> line.contains("QueryHeld[client=" + second + ",")).forEach(holds::add));
                }
                var read = new AtomicReference<String>();
                onEdt(() -> read.set(controller.view().client(second).operations().stream()
                        .filter(operation -> operation.text().equals("?w"))
                        .map(operation -> operation.status() + ":" + operation.answer()).findFirst().orElse("none")));
                note("client " + second + " wrote w=1 and read w (home " + setup.policy(2).home() + "), then +40: "
                        + read.get() + "; holds: " + (holds.isEmpty() ? "none" : holds));
                if (!read.get().startsWith("DONE:1 @")) {
                    throw new AssertionError("Expected the read of w to give 1: " + read.get());
                }
                screenshot("seen-home");
            }
        }

        long expiry = setup.config().sessionTimeout();
        if (setup.clients() > 0 && expiry > 0) {
            // Cut the first client off for longer than the timeout, then heal and wait for its next keep-alive.
            clickClient(1);
            click(button("Partition"));
            for (long ticks = 0; ticks <= expiry; ticks += 10) {
                click(button("+10"));
            }
            click(button("Heal"));
            for (long ticks = 0; ticks <= expiry / 2 + 10; ticks += 10) {
                click(button("+10"));
            }
            settle();
            note("cut client " + setup.clientNodes().getFirst() + " off for longer than the session timeout (" + expiry
                    + "), healed, and waited for its next keep-alive");
            screenshot("expired");
        }

        clickNode(1, false);
        clickNode(2, true);
        click(button("Partition"));
        startPlay();
        robot.delay(7000);
        click(button("Pause"));
        settle();
        note("partitioned n1,n2 from the rest, then Play for about 7 s");
        screenshot("partitioned");

        click(button("Heal"));
        click(button("+10"));
        click(button("+10"));
        click(button("+10"));
        settle();
        note("healed, then +30");
        screenshot("healed");

        var leader = new AtomicReference<Integer>();
        onEdt(() -> leader.set(controller.view().leader().map(NodeId::number).orElse(1)));
        int target = leader.get() % 5 + 1;
        clickNode(target, false);
        click(button("Transfer here"));
        click(button("+10"));
        settle();
        note("asked the leader to transfer to n" + target + " (ADR-0019), then +10");
        screenshot("transferred");

        // ADR-0033: the leader of the moment chooses its own target, from the inspector's control.
        onEdt(() -> leader.set(controller.view().leader().map(NodeId::number).orElse(0)));
        int from = leader.get();
        click(button("Transfer (auto)"));
        click(button("+10"));
        settle();
        var chosen = new AtomicReference<String>();
        onEdt(() -> chosen.set(controller.view().leader().map(NodeId::toString).orElse("none")));
        note("asked n" + from + " to transfer to a target it chooses (ADR-0033), then +10: leader " + chosen.get());
        screenshot("auto-transferred");

        if (setup.spares() > 0) {
            // ADR-0026: add the first spare from the inspector, then remove a member that does not lead.
            int spare = setup.nodes() + 1;
            clickNode(spare, false);
            click(button("Add to cluster"));
            click(button("+10"));
            click(button("+10"));
            settle();
            noteMembers("added the spare n" + spare + " with Add to cluster, then +20", spare);
            screenshot("added");
            onEdt(() -> leader.set(controller.view().leader().map(NodeId::number).orElse(1)));
            int removed = leader.get() % setup.nodes() + 1;
            clickNode(removed, false);
            click(button("Remove from cluster"));
            click(button("+10"));
            settle();
            noteMembers("removed n" + removed + " with Remove from cluster, then +10", removed);
            screenshot("removed");
        }

        walkTheAxis();

        var script = new AtomicReference<String>();
        var shown = new AtomicReference<ClusterView>();
        onEdt(() -> {
            script.set(controller.script());
            shown.set(controller.view());
        });
        Files.writeString(out.resolve("walkthrough.script"), script.get(), StandardCharsets.UTF_8);
        ClusterView replayed = LabSession.replay(LabScript.parse(script.get())).view();
        boolean parity = replayed.equals(shown.get());
        note("parity: headless replay of the recorded script gives the same view: " + parity);
        boolean roundTrip = LabScript.parse(script.get()).format().equals(script.get());
        note("header: " + script.get().lines().findFirst().orElse("") + "; the script parses back to the same text: "
                + roundTrip);
        boolean runFile = walkTheRunFile();
        Files.write(out.resolve("walkthrough.log"), log, StandardCharsets.UTF_8);
        onEdt(frame::dispose);
        System.exit(parity && roundTrip && runFile ? 0 : 1);
    }

    /**
     * ADR-0039: back to 15 ticks before the end on the time axis, Save run writes the whole run, the recording ahead
     * included, to {@code walkthrough.run}; the file opens again (its lab script replays to its recorded trace) in a new
     * window, as {@code lab walkthrough.run out=again.run} opens it: at tick 0 with the run ahead and Save run enabled
     * (the plan audit's m5). +10 twice and a click at the run's end follow it to the same script and the view a headless
     * replay gives; Save run there writes {@code again.run}, which opens to the same run.
     */
    private boolean walkTheRunFile() throws Exception {
        Path file = out.resolve("walkthrough.run");
        Path again = out.resolve("again.run");
        var saved = new AtomicReference<String>();
        var shown = new AtomicReference<String>();
        onEdt(() -> {
            controller.saveWith(chronos.app.ChronosApplication.runSaver(file));
            shown.set(controller.script());
        });
        long end = LabScript.parse(shown.get()).end().ticks();
        clickAxis(end - 15, end);
        click(button("Save run"));
        settle();
        onEdt(() -> saved.set(controller.message()));
        note("clicked the axis at t=" + (end - 15) + " and Save run: " + saved.get());
        LabScript reopened = chronos.app.ChronosApplication.openRun(file);
        boolean whole = reopened.format().equals(shown.get());
        note("walkthrough.run opens again: its lab script is the whole run, to t=" + reopened.end().ticks() + ": " + whole);
        onEdt(() -> {
            frame.dispose();
            controller = chronos.app.ChronosApplication.labController(List.of(file.toString(), "out=" + again));
            frame = LabWindow.open(controller);
        });
        awaitReady();
        screenshot("run-opened");
        var opened = new AtomicReference<String>();
        onEdt(() -> opened.set("t=" + controller.view().now().ticks() + ", ahead to t="
                + controller.aheadTo().orElse(-1) + ", Save run enabled: " + controller.canSave()));
        note("opened walkthrough.run in a new window as lab walkthrough.run out=again.run: " + opened.get());
        click(button("+10"));
        click(button("+10"));
        clickAxis(end, end);
        var followed = new AtomicReference<String>();
        var view = new AtomicReference<ClusterView>();
        onEdt(() -> {
            followed.set(controller.script());
            view.set(controller.view());
        });
        boolean same = followed.get().equals(shown.get())
                && LabSession.replay(reopened).view().equals(view.get());
        note("+10 twice and a click at t=" + end + " follow the opened run to the same script and view: " + same);
        screenshot("run-followed");
        click(button("Save run"));
        settle();
        var savedAgain = new AtomicReference<String>();
        onEdt(() -> savedAgain.set(controller.message()));
        boolean twice = savedAgain.get().equals("Saved the run to t=" + end + " in " + again)
                && chronos.app.ChronosApplication.openRun(again).format().equals(shown.get());
        note("Save run in the opened window: " + savedAgain.get() + "; again.run opens to the same run: " + twice);
        return saved.get().equals("Saved the run to t=" + end + " in " + file) && whole
                && opened.get().equals("t=0, ahead to t=" + end + ", Save run enabled: true") && same && twice;
    }

    /**
     * ADR-0037: a click on the time axis goes back to the tick before the recorded partition; the window must show what a
     * headless replay of the script up to that tick shows, with the run kept ahead. A click at the run's end comes back:
     * the same view and the same script as before. Zoom in and out. Then back again, and a command there starts a new
     * branch: the run ahead is dropped and the script ends with the command.
     */
    private void walkTheAxis() throws Exception {
        var before = new AtomicReference<ClusterView>();
        var beforeScript = new AtomicReference<String>();
        onEdt(() -> {
            before.set(controller.view());
            beforeScript.set(controller.script());
        });
        long end = before.get().now().ticks();
        LabScript recorded = LabScript.parse(beforeScript.get());
        long target = recorded.actions().stream().filter(action -> action instanceof LabAction.Partition)
                .mapToLong(action -> action.at().ticks()).findFirst().orElse(end / 2) - 1;
        clickAxis(target, end);
        var back = new AtomicReference<ClusterView>();
        var ahead = new AtomicReference<String>();
        onEdt(() -> {
            back.set(controller.view());
            ahead.set(controller.aheadTo().isPresent() ? Long.toString(controller.aheadTo().getAsLong()) : "none");
        });
        long at = back.get().now().ticks();
        var kept = recorded.actions().stream().filter(action -> action.at().ticks() <= at).toList();
        boolean backParity = LabSession.replay(new LabScript(recorded.setup(), kept, new SimTime(at)))
                .view().equals(back.get());
        note("clicked the time axis at t=" + target + " (ADR-0037): now t=" + at + ", the run to t=" + ahead.get()
                + " kept ahead; the view equals a headless replay of the script up to t=" + at + ": " + backParity);
        if (Math.abs(at - target) > 1 || !backParity || !ahead.get().equals(Long.toString(end))) {
            throw new AssertionError("The click back went to t=" + at + " (aimed at " + target + "), ahead " + ahead.get()
                    + ", parity " + backParity);
        }
        screenshot("axis-back");
        clickAxis(end, end);
        var again = new AtomicReference<ClusterView>();
        var againScript = new AtomicReference<String>();
        onEdt(() -> {
            again.set(controller.view());
            againScript.set(controller.script());
        });
        boolean returned = again.get().equals(before.get()) && againScript.get().equals(beforeScript.get());
        note("clicked the axis at the run's end, t=" + end + ": the same view and script as before the click back: "
                + returned);
        if (!returned) {
            throw new AssertionError("Coming forward along the run kept ahead did not give the run back");
        }
        screenshot("axis-forward");
        click(button("Zoom in"));
        click(button("Zoom in"));
        settle();
        screenshot("axis-zoomed");
        click(button("Zoom out"));
        click(button("Zoom out"));
        clickAxis(target, end);
        clickNode(1, false);
        clickInto(textField());
        selectAllAndType("b=1");
        click(button("Send to selected"));
        click(button("+10"));
        settle();
        var branched = new AtomicReference<String>();
        onEdt(() -> branched.set("ahead " + (controller.aheadTo().isPresent() ? "kept" : "dropped") + ", script ends "
                + controller.script().lines().filter(line -> !line.endsWith(" end")).reduce((first, last) -> last)
                        .orElse("")));
        note("back at t=" + target + " again, sent b=1 to n1 (a new branch), then +10: " + branched.get());
        if (!branched.get().startsWith("ahead dropped") || !branched.get().endsWith(" command n1 b=1")) {
            throw new AssertionError("A command after a click back must drop the run ahead: " + branched.get());
        }
        screenshot("axis-branch");
    }

    /** Clicks the middle of {@code tick}'s column on the time axis, whose whole window is ticks 0 to max(end, 99). */
    private void clickAxis(long tick, long end) throws Exception {
        var surface = new AtomicReference<JComponent>();
        onEdt(() -> surface.set(find(frame.getContentPane(), component -> component.getClass().getName()
                .startsWith("chronos.ui.TimeAxisCanvas"))));
        Point origin = surface.get().getLocationOnScreen();
        int plot = surface.get().getWidth() - 56 - 10; // TimeAxisCanvas.LABELS and RIGHT
        long ticks = Math.max(end, 99) + 1;
        int x = origin.x + 56 + (int) Math.round((tick + 0.5) * plot / ticks);
        int y = origin.y + 18 + 16 + 8; // the first server's lane: TimeAxisCanvas.RULER, one ROW, half a ROW
        robot.mouseMove(x, y);
        robot.mousePress(InputEvent.BUTTON1_DOWN_MASK);
        robot.mouseRelease(InputEvent.BUTTON1_DOWN_MASK);
        settle();
    }

    /** Like {@link #note}, with the leader's membership and whether the node is outside it (ADR-0026). */
    private void noteMembers(String text, int number) throws Exception {
        var shown = new AtomicReference<String>();
        onEdt(() -> {
            var view = controller.view();
            shown.set(" members=" + view.leader().map(id -> view.node(id).members()).orElse(view.membership())
                    + " outside=" + view.outsideMembership(new NodeId(number)));
        });
        note(text + shown.get());
    }

    /** Like {@link #note}, with the node's clock and lease as the inspector shows them. */
    private void noteClock(String text, int number) throws Exception {
        var shown = new AtomicReference<String>();
        onEdt(() -> {
            var node = controller.view().node(new NodeId(number));
            shown.set(" clock=" + node.clock() + " rate=" + node.rate() + " lease=" + node.leaseEnd());
        });
        note(text + shown.get());
    }

    private void note(String text) throws Exception {
        var state = new AtomicReference<String>();
        onEdt(() -> state.set("t=" + controller.view().now().ticks() + " leader="
                + controller.view().leader().map(Object::toString).orElse("none") + " snapshot="
                + controller.view().leader().map(id -> controller.view().node(id).snapshotIndex()).orElse(0L)
                + controller.view().clients().stream().map(client -> " " + client.id() + "=" + client.operations()
                        + (client.registers() ? " session=" + client.sessionText() : ""))
                        .collect(java.util.stream.Collectors.joining())
                + " message='" + controller.message() + "'"));
        log.add(text + " -> " + state.get());
        System.out.println(log.getLast());
    }

    private void screenshot(String name) throws Exception {
        var bounds = new AtomicReference<Rectangle>();
        onEdt(() -> {
            Container content = frame.getContentPane();
            bounds.set(new Rectangle(content.getLocationOnScreen(), content.getSize()));
        });
        String file = String.format("%02d-%s.png", ++shot, name);
        ImageIO.write(robot.createScreenCapture(bounds.get()), "png", out.resolve(file).toFile());
        log.add("screenshot " + file);
    }

    /** The canvas's band for clients under the ring (ClusterCanvas.CLIENT_BAND), when there are any. */
    private int band() {
        return setup.clients() > 0 ? 90 : 0;
    }

    private JComponent canvasSurface() throws Exception {
        var canvas = new AtomicReference<JComponent>();
        onEdt(() -> canvas.set(find(frame.getContentPane(), component -> component.getClass().getName()
                .startsWith("chronos.ui.ClusterCanvas"))));
        return canvas.get();
    }

    /** Client {@code i} (from 1) sits in a row in the band under the ring, evenly spaced. */
    private void clickClient(int i) throws Exception {
        JComponent surface = canvasSurface();
        Point origin = surface.getLocationOnScreen();
        int x = origin.x + (int) Math.round(surface.getWidth() * (double) i / (setup.clients() + 1));
        int y = origin.y + surface.getHeight() - 30 - band() / 2 - 12;
        robot.mouseMove(x, y);
        robot.mousePress(InputEvent.BUTTON1_DOWN_MASK);
        robot.mouseRelease(InputEvent.BUTTON1_DOWN_MASK);
        settle();
    }

    /** Node centers follow the canvas's circle layout: n1 at the top, clockwise, above any band for clients. */
    private void clickNode(int number, boolean extend) throws Exception {
        JComponent surface = canvasSurface();
        Point origin = surface.getLocationOnScreen();
        int width = surface.getWidth();
        int height = surface.getHeight();
        int nodes = setup.nodes() + setup.spares();
        double cx = width / 2.0;
        double cy = (height - 30 - band()) / 2.0 + 10;
        double ring = Math.max(10, Math.min(width, height - 30 - band()) / 2.0 - 34 - 24);
        double angle = -Math.PI / 2 + 2 * Math.PI * (number - 1) / nodes;
        int x = origin.x + (int) Math.round(cx + ring * Math.cos(angle));
        int y = origin.y + (int) Math.round(cy + ring * Math.sin(angle)) - 20;
        if (extend) {
            robot.keyPress(KeyEvent.VK_CONTROL);
        }
        robot.mouseMove(x, y);
        robot.mousePress(InputEvent.BUTTON1_DOWN_MASK);
        robot.mouseRelease(InputEvent.BUTTON1_DOWN_MASK);
        if (extend) {
            robot.keyRelease(KeyEvent.VK_CONTROL);
        }
        settle();
    }

    private void click(Component component) throws Exception {
        clickInto(component);
        settle();
    }

    private void clickInto(Component component) throws Exception {
        var center = new AtomicReference<Point>();
        onEdt(() -> {
            Point origin = component.getLocationOnScreen();
            center.set(new Point(origin.x + component.getWidth() / 2, origin.y + component.getHeight() / 2));
        });
        robot.mouseMove(center.get().x, center.get().y);
        robot.mousePress(InputEvent.BUTTON1_DOWN_MASK);
        robot.mouseRelease(InputEvent.BUTTON1_DOWN_MASK);
        settle();
    }

    private void selectAllAndType(String text) {
        robot.keyPress(KeyEvent.VK_CONTROL);
        robot.keyPress(KeyEvent.VK_A);
        robot.keyRelease(KeyEvent.VK_A);
        robot.keyRelease(KeyEvent.VK_CONTROL);
        for (char c : text.toCharArray()) {
            if (c == '?') { // shift and slash on a US layout, which Xvfb uses
                robot.keyPress(KeyEvent.VK_SHIFT);
                robot.keyPress(KeyEvent.VK_SLASH);
                robot.keyRelease(KeyEvent.VK_SLASH);
                robot.keyRelease(KeyEvent.VK_SHIFT);
                continue;
            }
            int code = switch (c) {
                case '=' -> KeyEvent.VK_EQUALS;
                default -> KeyEvent.getExtendedKeyCodeForChar(c);
            };
            robot.keyPress(code);
            robot.keyRelease(code);
        }
    }

    private AbstractButton button(String text) throws Exception {
        var found = new AtomicReference<AbstractButton>();
        onEdt(() -> found.set((AbstractButton) find(frame.getContentPane(),
                component -> component instanceof AbstractButton button && button.getText().equals(text))));
        return found.get();
    }

    /** The clock control's rate field (ADR-0024), the four-column one. */
    private JTextField rateField() throws Exception {
        var found = new AtomicReference<JTextField>();
        onEdt(() -> found.set((JTextField) find(frame.getContentPane(),
                component -> component instanceof JTextField field && field.getColumns() == 4)));
        return found.get();
    }

    private JTextField textField() throws Exception {
        var found = new AtomicReference<JTextField>();
        onEdt(() -> found.set((JTextField) find(frame.getContentPane(), component -> component instanceof JTextField)));
        return found.get();
    }

    private static JComponent find(Container root, java.util.function.Predicate<Component> wanted) {
        for (Component child : root.getComponents()) {
            if (wanted.test(child)) {
                return (JComponent) child;
            }
            if (child instanceof Container container) {
                JComponent match = find(container, wanted);
                if (match != null) {
                    return match;
                }
            }
        }
        return null;
    }

    /**
     * Clicks Play until it shows Pause, up to three times, and logs a retry. Under Xvfb a click can be
     * lost while the window is still settling; that is the harness, not the laboratory. (Most losses
     * were clicks aimed at a moved window's old place; the window is no longer moved.)
     */
    private void startPlay() throws Exception {
        for (int attempt = 1; attempt <= 3; attempt++) {
            click(button("Play"));
            if (button("Pause") != null) {
                if (attempt > 1) {
                    log.add("Play started on click " + attempt);
                    System.out.println(log.getLast());
                }
                return;
            }
        }
        throw new IllegalStateException("Play did not start after three clicks");
    }

    /**
     * Waits until the new window shows and has the focus, up to five seconds. A click sent before that
     * can be lost: with clients the larger window took long enough that Play was never pressed.
     */
    private void awaitReady() throws Exception {
        var ready = new java.util.concurrent.atomic.AtomicBoolean();
        for (int i = 0; i < 50 && !ready.get(); i++) {
            robot.delay(100);
            onEdt(() -> ready.set(frame.isShowing() && frame.isFocused()));
        }
        robot.waitForIdle();
        settle();
    }

    /**
     * Lets the window handle the input and repaint. Not {@code Robot.waitForIdle}: while
     * Play runs, the Swing timer keeps the event queue busy, so it would never be idle.
     */
    private void settle() throws Exception {
        robot.delay(300);
        onEdt(() -> { });
        robot.delay(150);
    }

    private static void onEdt(Runnable work) throws InterruptedException, InvocationTargetException {
        SwingUtilities.invokeAndWait(work);
    }
}
