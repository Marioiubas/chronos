package chronos.app;

import chronos.consensus.RaftClient;
import chronos.consensus.ReadMode;
import chronos.consensus.RaftConfig;
import chronos.consensus.SessionPolicy;
import chronos.core.SimTime;
import chronos.network.Mesh;
import chronos.network.NetworkConditions;
import chronos.simulation.DeterministicScheduler;
import chronos.ui.LabController;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import java.awt.GraphicsEnvironment;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;
import java.util.Optional;
import java.util.OptionalLong;
import java.util.function.Function;

/**
 * Entry point. Headless demos: {@code flood} prints the five-node flood trace, {@code raft}
 * the five-node Raft election with a leader crash, {@code replicate} Raft replication with
 * a follower crash and recovery, {@code partition minority-leader|majority-leader} a 2/3
 * partition with commands on both sides (EXP-0002), {@code stale-leader} a leader cut
 * off alone while a client keeps sending it commands (ADR-0013), and
 * {@code client at-most-once|at-least-once|exactly-once} a client on the network whose
 * leader crashes before answering (ADR-0016), {@code stale-read local|read-index} a
 * reader cut off with the old leader while a writer writes elsewhere (ADR-0018), and
 * {@code handover transfer|crash|lost-target|auto|down-target|down-auto} a leader going down for maintenance, after a
 * leadership transfer or without one (ADR-0019), {@code catch-up} a server that recovers
 * far behind, caught up with entries or, with snapshots, a snapshot (ADR-0020), and
 * {@code membership add|remove|remove-leader} a server added or removed, the leader included
 * (ADR-0021), since ADR-0032 also {@code add-ahead}, a spare caught up ahead of its addition, and
 * {@code replace|replace-joint}, every member but the leader replaced, step by step or in one joint
 * change, {@code pipeline WINDOW} a client with several writes in flight, since ADR-0028 with
 * {@code [fifo=on|off]} for FIFO client order, off by default, and
 * {@code readers read-index|follower|serializable} readers at the leader or at followers (ADR-0022), or, since
 * ADR-0035, serializable readers answered at once by their home servers, and
 * {@code read-back read-index|follower|serializable} clients that write a key and read it back (ADR-0036), with
 * {@code [seen=on|off]}, off by default, for clients that track the highest index they have seen, and
 * {@code sessions stop|reregister} registered clients whose sessions expire, one of them cut off
 * for longer than the timeout (ADR-0023), since ADR-0030 with {@code [retried=on|off]}, off by default,
 * for clients that retry their registrations and keep-alives with their numbers, and
 * {@code [maxsessions=N]}, a bound on open sessions that evicts the least recently used, with or
 * without a timeout; {@code maxsessions=N} is refused by every other demo, whose clients do not
 * register; and {@code drift lease|read-index RATE} a reader cut off
 * with a leader whose clock runs at RATE parts per thousand from then on (ADR-0024), since ADR-0029 with
 * {@code [clock=leader|followers]}: the clocks the fault changes, the cut-off leader's (the default) or every
 * other server's, each to RATE/1000 of its rate. These take {@code [seed=N] [jitter=TICKS] [loss=PER_MILLE]} (all 0 by default);
 * every one but {@code flood} also takes {@code [drift=PER_MILLE]} (ADR-0029), 0 by default, which draws every
 * server's clock rate from 1000 ± drift before the start. An option given twice takes its last value;
 * the Raft demos and {@code lab} also take {@code [prevote=on|off]} (ADR-0012),
 * {@code [checkquorum=on|off]} (ADR-0013), and {@code [leasevote=on|off]} (ADR-0021), all off by
 * default, {@code [snapshot=ENTRIES]}, a snapshot threshold (ADR-0020), 0 (never) by
 * default, and {@code [expiry=TICKS]}, a session timeout (ADR-0023), 0 (never) by default except
 * in the {@code sessions} demo, whose default is {@link SessionsScenario#EXPIRY}, and
 * {@code [lease=BOUND]}, the lease bound in parts per thousand (ADR-0024), which needs
 * {@code prevote=on} or {@code leasevote=on}, 0 (no lease) by default except in the {@code drift}
 * demo, which turns the vote lease on and defaults to {@link DriftScenario#BOUND}, and
 * {@code [batchreads=on|off]}, one probe round for many reads (ADR-0027), off by default. Since ADR-0034 they also
 * take {@code [bandwidth=RECORDS]}, the records every link carries per tick, 0 (no limit) by default,
 * {@code [chunk=RECORDS]}, snapshots sent in chunks of that many records, 0 (whole) by default, and
 * {@code [anchor=on|off]}, AppendEntries anchored at the snapshot for a follower one reply behind, off by default;
 * {@code catch-up} also takes {@code [wide=on|off]}, a key per write. Since ADR-0038 they take {@code [disk=TICKS]}, a
 * disk on every server whose writes sync that many ticks after the first unsynced one (none by default), and with it
 * {@code [persist=first|later]}, whether a server answers only once its writes are synced (first, the default) or at
 * once, and {@code [torn=on|off]}, a crash that keeps a drawn prefix of the unsynced writes; {@code power-loss
 * writes|election} cuts every server's power at once, with a disk of 4 unless {@code disk=} names another. Since ADR-0035 they also take
 * {@code [regions=LETTERS far=TICKS]}, together: the servers in regions, one letter per server (five for the demos;
 * the members and then the spares in the lab), 2 ticks apart within a region and {@code far} between two, client
 * {@code i} sitting with server ((i - 1) mod members) + 1. {@code ordering} prints the v0.1 demo.
 *
 * <p>Laboratory (ADR-0010): {@code lab} opens the Swing window (with the same options, and since
 * ADR-0022 {@code [clients=N] [reads=MODE] [window=W]} for clients, since ADR-0028 {@code [fifo=on|off]}
 * for their FIFO order, since ADR-0036 {@code [seen=on|off]} for clients that track the highest index they have
 * seen, which needs clients too, since ADR-0026 {@code [spares=N]} for servers outside the initial membership,
 * since ADR-0030 {@code [maxsessions=N]}, which needs clients and {@code expiry=T}, and since ADR-0039
 * {@code [out=FILE]}, where Save run writes the run the window holds as a run file; {@code lab FILE.run [out=FILE]}
 * opens a run the laboratory wrote at tick 0 with the rest ahead), {@code script FILE} replays a
 * {@code chronos-lab/1} script as a trace, and {@code render FILE PNG} writes a picture of the laboratory at the
 * script's end, and since ADR-0037 {@code axis FILE} prints the time axis of a script's run as text, and
 * {@code axis-check PLAN [DIR]} checks the time axis and the way back of every run of a plan of lab scripts (EXP-0041).
 *
 * <p>Run files (ADR-0039): {@code record SCRIPT FILE.run} writes a script's run as a {@code chronos-run/1} file with
 * its trace, {@code record PLAN DIR [scenario=NAME] [seed=N]} each run of a plan (or those chosen) with its trace's
 * SHA-256 alone ({@code trace=full} or {@code trace=digest} chooses the other form), {@code replay FILE.run|DIR} builds
 * each run again from its file's data and compares it with the record (exit 0 for matches, 1 for a mismatch, 2 for a
 * file refused before anything ran), and {@code replay-check PLAN [DIR]} does both for every run of a plan and
 * measures EXP-0043.
 *
 * <p>Experiments (ADR-0011): {@code experiment PLAN} prints one CSV row per run of a
 * {@code chronos-experiment/1} plan, {@code timeline PLAN} one row per run of its time
 * metrics (ADR-0014), and {@code report PLAN DIR} writes the run table, the summary (both
 * with provenance), and the plan's charts; with {@code series} lines, also the timeline
 * and series tables and line charts.
 */
public final class ChronosApplication {
    private static final String USAGE = String.join(System.lineSeparator(),
            "Usage: java -jar chronos.jar [flood] [seed=N] [jitter=TICKS] [loss=PER_MILLE]",
            "       java -jar chronos.jar raft|replicate|stale-leader [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar catch-up [wide=on|off] [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar partition minority-leader|majority-leader [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar client at-most-once|at-least-once|exactly-once [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar stale-read local|read-index [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar handover transfer|crash|lost-target|auto|down-target|down-auto [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar membership add|remove|remove-leader|add-ahead|replace|replace-joint [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar pipeline WINDOW [fifo=on|off] [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar readers read-index|follower|serializable [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar read-back read-index|follower|serializable [seen=on|off] [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar sessions stop|reregister [retried=on|off] [maxsessions=N] [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar drift lease|read-index RATE [clock=leader|followers] [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar power-loss writes|election [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off]",
            "       java -jar chronos.jar lab [seed=N] [jitter=TICKS] [loss=PER_MILLE] [drift=PER_MILLE] [bandwidth=RECORDS] [regions=LETTERS far=TICKS] [prevote=on|off] [checkquorum=on|off] [leasevote=on|off] [snapshot=ENTRIES] [chunk=RECORDS] [expiry=TICKS] [lease=BOUND] [batchreads=on|off] [anchor=on|off] [disk=TICKS] [persist=first|later] [torn=on|off] [clients=N] [reads=local|read-index|follower|serializable] [window=W] [fifo=on|off] [seen=on|off] [spares=N] [maxsessions=N, with clients and expiry] [out=FILE]",
            "       java -jar chronos.jar lab FILE.run [out=FILE]",
            "       java -jar chronos.jar script FILE",
            "       java -jar chronos.jar render FILE PNG",
            "       java -jar chronos.jar axis FILE",
            "       java -jar chronos.jar axis-check PLAN [DIR]",
            "       java -jar chronos.jar record SCRIPT FILE.run [trace=full|digest]",
            "       java -jar chronos.jar record PLAN DIR [scenario=NAME] [seed=N] [trace=digest|full]",
            "       java -jar chronos.jar replay FILE.run|DIR",
            "       java -jar chronos.jar replay-check PLAN [DIR]",
            "       java -jar chronos.jar experiment PLAN",
            "       java -jar chronos.jar timeline PLAN",
            "       java -jar chronos.jar report PLAN DIR",
            "       java -jar chronos.jar ordering");

    /** ADR-0039: the laboratory's option naming the file Save run writes. */
    private static final String OUT = "out=";
    /** ADR-0030: the option that bounds open sessions, taken only where clients register. */
    private static final String MAX_SESSIONS = "maxsessions=";
    /** ADR-0035: the options that place the servers in regions, always together. */
    private static final String REGIONS = "regions=";
    private static final String FAR = "far=";

    private ChronosApplication() {}

    /**
     * ADR-0039: the laboratory's Save run for {@code lab out=FILE}: writes the run the window holds to {@code out} as a
     * run file and returns the message to show. Public for the walkthrough, which drives the real window.
     */
    public static Function<LabSession, String> runSaver(Path out) {
        return session -> RunCommands.save(session, out, Provenance.current());
    }

    /**
     * ADR-0039: the lab script of a run file the laboratory can open ({@code lab FILE.run}), refused otherwise: a file
     * that is changed, not written by the laboratory, or whose script replays to another trace. Public for the
     * walkthrough.
     */
    public static LabScript openRun(Path file) {
        return RunCommands.openable(file);
    }

    /**
     * ADR-0039: the controller {@code lab OPTIONS} opens its window on, built without a window: a new run of the
     * options' setup, or tick 0 of a recorded run ({@code FILE.run}) with the rest ahead, with Save run writing to
     * {@code out=FILE} if given. Public for the walkthrough, which reopens a saved run as {@code lab FILE.run out=FILE}
     * does.
     */
    public static LabController labController(List<String> options) {
        return LabCommands.controller(labStart(options));
    }

    /**
     * Reads {@code lab}'s options (ADR-0039): {@code out=FILE} anywhere, and either a first option {@code FILE.run}
     * alone, opened and checked now, or the setup's options.
     */
    static LabCommands.Start labStart(List<String> options) {
        Optional<Path> out = Optional.empty();
        var rest = new ArrayList<String>();
        for (String option : options) {
            if (option.startsWith(OUT)) {
                out = Optional.of(Path.of(option.substring(OUT.length())));
            } else {
                rest.add(option);
            }
        }
        if (!rest.isEmpty() && rest.getFirst().endsWith(RunCommands.SUFFIX)) {
            if (rest.size() != 1) {
                throw new IllegalArgumentException("A recorded run brings its own setup: lab FILE.run takes only"
                        + " out=FILE");
            }
            return new LabCommands.Start(Optional.empty(), Optional.of(openRun(Path.of(rest.getFirst()))), out);
        }
        return new LabCommands.Start(Optional.of(labOptions(rest)), Optional.empty(), out);
    }

    public static void main(String[] args) {
        String demo = args.length == 0 ? "flood" : args[0];
        List<String> options = args.length == 0 ? List.of() : List.of(args).subList(1, args.length);
        Runnable selected;
        try {
            selected = select(demo, options);
        } catch (IllegalArgumentException invalid) {
            System.err.println(invalid.getMessage());
            System.err.println(USAGE);
            System.exit(2);
            return;
        }
        selected.run();
    }

    /** Validates the command line before anything runs, so usage errors never mask run failures. */
    static Runnable select(String demo, List<String> options) {
        return switch (demo) {
            case "flood" -> {
                NetworkConditions conditions = conditions(options);
                if (conditions.maxDriftPerMille() > 0) {
                    throw new IllegalArgumentException(
                            "The flood demo has no clocks to drift; drift=PER_MILLE is for the Raft demos and lab");
                }
                if (conditions.bandwidth() > 0) {
                    throw new IllegalArgumentException("The flood demo's notes carry no records; bandwidth=RECORDS is for"
                            + " the Raft demos and lab");
                }
                yield () -> FloodScenario.render(conditions).forEach(System.out::println);
            }
            case "raft" -> {
                RaftOptions raft = raftOptions(options);
                yield () -> RaftScenario.render(raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "replicate" -> {
                RaftOptions raft = raftOptions(options);
                yield () -> ReplicationScenario.render(raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "partition" -> {
                if (options.isEmpty()) {
                    throw new IllegalArgumentException("The partition demo needs minority-leader or majority-leader");
                }
                PartitionScenario.Placement placement = PartitionScenario.Placement.parse(options.get(0));
                RaftOptions raft = raftOptions(options.subList(1, options.size()));
                yield () -> PartitionScenario.render(placement, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "client" -> {
                if (options.isEmpty()) {
                    throw new IllegalArgumentException("The client demo needs at-most-once, at-least-once, or exactly-once");
                }
                RaftClient.Mode mode = RaftClient.Mode.parse(options.get(0));
                RaftOptions raft = raftOptions(options.subList(1, options.size()));
                yield () -> ClientScenario.render(mode, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "stale-read" -> {
                if (options.isEmpty()) {
                    throw new IllegalArgumentException("The stale-read demo needs local or read-index");
                }
                ReadMode mode = StaleReadScenario.mode(options.get(0));
                RaftOptions raft = raftOptions(options.subList(1, options.size()));
                yield () -> StaleReadScenario.render(mode, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "handover" -> {
                if (options.isEmpty()) {
                    throw new IllegalArgumentException("The handover demo needs transfer, crash, lost-target, auto,"
                            + " down-target, or down-auto");
                }
                HandoverScenario.Variant variant = HandoverScenario.Variant.parse(options.get(0));
                RaftOptions raft = raftOptions(options.subList(1, options.size()));
                yield () -> HandoverScenario.render(variant, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "catch-up" -> {
                boolean wide = false;
                var others = new ArrayList<String>();
                for (String option : options) {
                    if (option.startsWith("wide=")) {
                        wide = isOn(option); // ADR-0034: a key per write, so the state grows with the log
                    } else {
                        others.add(option);
                    }
                }
                RaftOptions raft = raftOptions(others);
                boolean keyPerWrite = wide;
                yield () -> CatchUpScenario.render(keyPerWrite, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "membership" -> {
                if (options.isEmpty()) {
                    throw new IllegalArgumentException("The membership demo needs add, remove, remove-leader, add-ahead,"
                            + " replace, or replace-joint");
                }
                MembershipScenario.Variant variant = MembershipScenario.Variant.parse(options.get(0));
                RaftOptions raft = raftOptions(options.subList(1, options.size()));
                yield () -> MembershipScenario.render(variant, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "pipeline" -> {
                if (options.isEmpty()) {
                    throw new IllegalArgumentException("The pipeline demo needs a window, for example 4");
                }
                int window = PipelineScenario.window(options.get(0));
                boolean fifo = false;
                var others = new ArrayList<String>();
                for (String option : options.subList(1, options.size())) {
                    if (option.startsWith("fifo=")) {
                        fifo = isOn(option); // ADR-0028: the client's FIFO order
                    } else {
                        others.add(option);
                    }
                }
                RaftOptions raft = raftOptions(others);
                boolean ordered = fifo;
                yield () -> PipelineScenario.render(window, ordered, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "readers" -> {
                if (options.isEmpty()) {
                    throw new IllegalArgumentException("The readers demo needs read-index, follower, or serializable");
                }
                ReadMode mode = ReadersScenario.mode(options.get(0));
                RaftOptions raft = raftOptions(options.subList(1, options.size()));
                yield () -> ReadersScenario.render(mode, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "read-back" -> {
                if (options.isEmpty()) {
                    throw new IllegalArgumentException("The read-back demo needs read-index, follower, or serializable");
                }
                ReadMode mode = ReadBackScenario.mode(options.get(0));
                boolean seen = false;
                var others = new ArrayList<String>();
                for (String option : options.subList(1, options.size())) {
                    if (option.startsWith("seen=")) {
                        seen = isOn(option); // ADR-0036: the clients track the highest index they have seen
                    } else {
                        others.add(option);
                    }
                }
                RaftOptions raft = raftOptions(others);
                boolean tracking = seen;
                yield () -> ReadBackScenario.render(mode, tracking, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "sessions" -> {
                if (options.isEmpty()) {
                    throw new IllegalArgumentException("The sessions demo needs stop or reregister");
                }
                SessionPolicy.AfterExpiry afterExpiry = SessionPolicy.AfterExpiry.parse(options.get(0));
                // ADR-0030: retried=on|off, every client's registrations and keep-alives retried with their numbers.
                boolean retried = false;
                var others = new ArrayList<String>();
                for (String option : options.subList(1, options.size())) {
                    if (option.startsWith("retried=")) {
                        retried = isOn(option);
                    } else {
                        others.add(option);
                    }
                }
                RaftOptions raft = sessionsOptions(others);
                boolean retrying = retried;
                yield () -> SessionsScenario.render(afterExpiry, retrying, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "drift" -> {
                if (options.size() < 2) {
                    throw new IllegalArgumentException("The drift demo needs lease or read-index and a clock rate, for example lease 100");
                }
                ReadMode mode = ReadMode.parse(options.get(0));
                int rate = Integer.parseInt(options.get(1));
                // ADR-0029: clock=leader|followers names the clocks the fault changes; given twice, the last wins.
                DriftScenario.Clock clock = DriftScenario.Clock.LEADER;
                var rest = new ArrayList<String>();
                for (String option : options.subList(2, options.size())) {
                    if (option.startsWith("clock=")) {
                        clock = DriftScenario.Clock.parse(option.substring("clock=".length()));
                    } else {
                        rest.add(option);
                    }
                }
                DriftScenario.Clock target = clock;
                RaftOptions raft = driftOptions(rest);
                // Fail on a bad mode or rate before anything runs.
                if (mode != ReadMode.LEASE && mode != ReadMode.READ_INDEX) {
                    throw new IllegalArgumentException("The drift demo reads by lease or read-index, not " + mode.label());
                }
                if (rate < 1 || rate > 4000) {
                    throw new IllegalArgumentException("A clock rate is 1 to 4000 per thousand, not " + rate);
                }
                // ADR-0029: the fault scales a drawn rate, so the drift can push a rate beyond 4000.
                DriftScenario.requireRate(rate, raft.conditions().maxDriftPerMille());
                yield () -> DriftScenario.render(mode, target, rate, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "power-loss" -> {
                if (options.isEmpty()) {
                    throw new IllegalArgumentException("The power-loss demo needs writes or election");
                }
                PowerLossScenario.Variant variant = PowerLossScenario.Variant.parse(options.get(0));
                RaftOptions raft = powerOptions(options.subList(1, options.size()));
                yield () -> PowerLossScenario.render(variant, raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "stale-leader" -> {
                RaftOptions raft = raftOptions(options);
                yield () -> StaleLeaderScenario.render(raft.mesh(), raft.config(), raft.conditions())
                        .forEach(System.out::println);
            }
            case "lab" -> {
                // ADR-0039: out=FILE saves runs there; a first option FILE.run opens that recorded run.
                LabCommands.Start start = labStart(options);
                if (GraphicsEnvironment.isHeadless()) {
                    throw new IllegalArgumentException("No display is available for the lab window;"
                            + " use 'script FILE' or 'render FILE PNG' instead");
                }
                yield () -> LabCommands.open(start);
            }
            case "script" -> {
                if (options.size() != 1) {
                    throw new IllegalArgumentException("The script command needs one script file");
                }
                LabScript script = LabCommands.read(options.get(0));
                yield () -> LabCommands.render(script).forEach(System.out::println);
            }
            case "render" -> {
                if (options.size() != 2 || !options.get(1).endsWith(".png")) {
                    throw new IllegalArgumentException("The render command needs a script file and a .png file");
                }
                LabScript script = LabCommands.read(options.get(0));
                Path png = Path.of(options.get(1));
                yield () -> System.out.println(LabCommands.renderPng(script, png));
            }
            case "axis" -> {
                if (options.size() != 1) {
                    throw new IllegalArgumentException("The axis command needs one script file");
                }
                LabScript script = LabCommands.read(options.get(0));
                yield () -> System.out.print(LabCommands.axis(script));
            }
            case "axis-check" -> {
                if (options.isEmpty() || options.size() > 2) {
                    throw new IllegalArgumentException("The axis-check command needs a plan file and, to write a table"
                            + " with provenance, an output directory");
                }
                ExperimentCommands.Loaded loaded = ExperimentCommands.load(options.get(0));
                AxisCheck.requireScripts(loaded.plan());
                Path planDirectory = Path.of(options.get(0)).toAbsolutePath().getParent();
                if (options.size() == 1) {
                    yield () -> System.out.print(AxisCheck.table(loaded.plan(), planDirectory).toCsv());
                }
                Path directory = Path.of(options.get(1));
                yield () -> System.out.println(AxisCheck.report(loaded.plan(), planDirectory, directory,
                        Provenance.current()));
            }
            case "record" -> {
                // ADR-0039: record SCRIPT FILE.run, or record PLAN DIR [scenario=NAME] [seed=N]; nothing runs until
                // selected. trace=full|digest chooses the form; a script keeps its trace and a plan's runs their SHA-256
                // alone unless told otherwise.
                Optional<RunCommands.Trace> trace = Optional.empty();
                Optional<String> scenario = Optional.empty();
                OptionalLong seed = OptionalLong.empty();
                var paths = new ArrayList<String>();
                for (String option : options) {
                    if (option.equals("trace=full")) {
                        trace = Optional.of(RunCommands.Trace.FULL);
                    } else if (option.equals("trace=digest")) {
                        trace = Optional.of(RunCommands.Trace.DIGEST);
                    } else if (option.startsWith("scenario=")) {
                        scenario = Optional.of(option.substring("scenario=".length()));
                    } else if (option.startsWith("seed=")) {
                        seed = OptionalLong.of(Long.parseLong(option.substring("seed=".length())));
                    } else {
                        paths.add(option);
                    }
                }
                if (paths.size() != 2) {
                    throw new IllegalArgumentException("The record command needs a script and a run file, or a plan"
                            + " and a directory");
                }
                Optional<RunCommands.Trace> form = trace;
                Optional<String> named = scenario;
                OptionalLong seeded = seed;
                RunCommands.checkRecord(Path.of(paths.get(0)), named, seeded);
                yield () -> RunCommands.record(Path.of(paths.get(0)), Path.of(paths.get(1)), form, named, seeded,
                        Provenance.current()).forEach(System.out::println);
            }
            case "replay" -> {
                if (options.size() != 1) {
                    throw new IllegalArgumentException("The replay command needs a run file or a directory of them");
                }
                Path path = Path.of(options.get(0));
                // ADR-0039: a file that cannot be read or is refused, alone or in a directory, is refused here, before
                // anything runs (exit 2).
                if (Files.isDirectory(path)) {
                    RunCommands.parseAll(path);
                } else {
                    RunCommands.parse(path);
                }
                yield () -> {
                    RunCommands.Outcome outcome = RunCommands.replay(path, Provenance.current());
                    outcome.lines().forEach(System.out::println);
                    if (outcome.status() != 0) {
                        System.exit(outcome.status());
                    }
                };
            }
            case "replay-check" -> {
                if (options.isEmpty() || options.size() > 2) {
                    throw new IllegalArgumentException("The replay-check command needs a plan file and, to write"
                            + " tables with provenance, an output directory");
                }
                ExperimentCommands.Loaded loaded = ExperimentCommands.load(options.get(0));
                Path planDirectory = Path.of(options.get(0)).toAbsolutePath().getParent();
                if (options.size() == 1) {
                    yield () -> System.out.print(RunCommands.check(loaded.plan(), planDirectory).toCsv());
                }
                Path directory = Path.of(options.get(1));
                yield () -> RunCommands.checkReport(loaded.plan(), planDirectory, directory, Provenance.current())
                        .forEach(System.out::println);
            }
            case "experiment" -> {
                if (options.size() != 1) {
                    throw new IllegalArgumentException("The experiment command needs one plan file");
                }
                ExperimentCommands.Loaded loaded = ExperimentCommands.load(options.get(0));
                yield () -> System.out.print(ExperimentCommands.csv(loaded));
            }
            case "timeline" -> {
                if (options.size() != 1) {
                    throw new IllegalArgumentException("The timeline command needs one plan file");
                }
                ExperimentCommands.Loaded loaded = ExperimentCommands.load(options.get(0));
                yield () -> System.out.print(ExperimentCommands.timelineCsv(loaded));
            }
            case "report" -> {
                if (options.size() != 2) {
                    throw new IllegalArgumentException("The report command needs a plan file and an output directory");
                }
                ExperimentCommands.Loaded loaded = ExperimentCommands.load(options.get(0));
                Path directory = Path.of(options.get(1));
                yield () -> ExperimentCommands.report(loaded, directory, Provenance.current())
                        .forEach(System.out::println);
            }
            case "ordering" -> {
                if (!options.isEmpty()) {
                    throw new IllegalArgumentException("The ordering demo takes no options");
                }
                yield ChronosApplication::orderingDemo;
            }
            default -> throw new IllegalArgumentException("Unknown demo " + demo);
        };
    }

    /**
     * A Raft demo's options: the demos' timing with PreVote, CheckQuorum, and the vote lease on
     * or off and a snapshot threshold, the network conditions, and the links (ADR-0035).
     */
    record RaftOptions(RaftConfig config, NetworkConditions conditions, Mesh mesh) {
        /** On the demos' own mesh: every link {@link RaftScenario#LATENCY} ticks. */
        RaftOptions(RaftConfig config, NetworkConditions conditions) {
            this(config, conditions, Mesh.uniform(RaftScenario.LATENCY));
        }
    }

    /**
     * The lab's setup: the default cluster with these network conditions, options, threshold, timeout, bound, and disk
     * (ADR-0038).
     */
    static LabSetup labSetup(RaftOptions raft) {
        return LabSetup.DEFAULT.with(raft.conditions()).withPreVote(raft.config().preVote())
                .withCheckQuorum(raft.config().checkQuorum()).withVoteLease(raft.config().voteLease())
                .withSnapshotThreshold(raft.config().snapshotThreshold())
                .withSessionTimeout(raft.config().sessionTimeout()).withLeaseBound(raft.config().leaseBound())
                .withBatchReads(raft.config().batchReads()).withSnapshotChunk(raft.config().snapshotChunk())
                .withSnapshotAnchor(raft.config().snapshotAnchor())
                .withDisk(raft.config().diskDelay(), raft.config().persistLater(), raft.config().tornWrites());
    }

    /**
     * The lab's options: those of the Raft demos, plus {@code clients=N}, {@code reads=MODE}, and
     * {@code window=W} for clients after the servers (ADR-0022), {@code fifo=on|off} for their FIFO
     * order (ADR-0028), which needs clients, {@code seen=on|off} for clients that track what they have seen (ADR-0036),
     * which needs clients too, {@code spares=N} for servers outside the initial
     * membership (ADR-0026), and {@code maxsessions=N} for a bound on open sessions (ADR-0030), which
     * needs clients and {@code expiry=T}, since lab clients register only with a session timeout;
     * without them there are none. Its {@code regions=LETTERS far=TICKS} (ADR-0035) name the members and then the
     * spares, so they are applied after {@code spares=N}.
     */
    static LabSetup labOptions(List<String> options) {
        int clients = 0;
        ReadMode reads = ReadMode.READ_INDEX;
        int window = 1;
        int spares = 0;
        boolean fifo = false;
        boolean seen = false;
        Integer maxSessions = null;
        var placement = new ArrayList<String>();
        var rest = new ArrayList<String>();
        for (String option : options) {
            if (option.startsWith(MAX_SESSIONS)) {
                maxSessions = Integer.parseInt(option.substring(MAX_SESSIONS.length()));
            } else if (option.startsWith(REGIONS) || option.startsWith(FAR)) {
                placement.add(option);
            } else if (option.startsWith("fifo=")) {
                fifo = isOn(option);
            } else if (option.startsWith("seen=")) {
                seen = isOn(option);
            } else if (option.startsWith("spares=")) {
                spares = Integer.parseInt(option.substring("spares=".length()));
            } else if (option.startsWith("clients=")) {
                clients = Integer.parseInt(option.substring("clients=".length()));
            } else if (option.startsWith("reads=")) {
                reads = ReadMode.parse(option.substring("reads=".length()));
            } else if (option.startsWith("window=")) {
                window = Integer.parseInt(option.substring("window=".length()));
            } else {
                rest.add(option);
            }
        }
        LabSetup setup = labSetup(raftOptions(rest)).withSpares(spares);
        if (clients != 0 || reads != ReadMode.READ_INDEX || window != 1) {
            setup = setup.withClients(clients, reads, window);
        }
        setup = setup.withFifo(fifo); // a FIFO lab without clients fails here (ADR-0028)
        setup = setup.withSeen(seen); // so does one whose clients track what they have seen (ADR-0036)
        Mesh mesh = mesh(placement, setup.nodes() + setup.spares());
        if (mesh.isPlaced()) {
            // ADR-0035: the letters name the members and then the spares, so they come after spares=N.
            setup = setup.withRegions(mesh.regions(), mesh.far());
        }
        // A bound without clients or a timeout fails here: nothing in the lab would register (ADR-0030).
        return maxSessions == null ? setup : setup.withMaxSessions(maxSessions);
    }

    /**
     * Like {@link #conditions}, plus {@code prevote=on|off} (ADR-0012), {@code checkquorum=on|off}
     * (ADR-0013), {@code leasevote=on|off} (ADR-0021), {@code snapshot=ENTRIES} (ADR-0020),
     * {@code expiry=TICKS} (ADR-0023), {@code batchreads=on|off} (ADR-0027), and {@code lease=BOUND}
     * (ADR-0024), applied last so that the vote rule it needs may come after it,
     * {@code regions=LETTERS far=TICKS} (ADR-0035), and {@code disk=TICKS}, {@code persist=first|later}, and
     * {@code torn=on|off} (ADR-0038), the last two refused without a disk. {@code maxsessions=N}
     * (ADR-0030) is refused: these demos' clients do not register, so a bound would do nothing; the
     * sessions demo and the lab take it themselves.
     */
    static RaftOptions raftOptions(List<String> options) {
        RaftConfig config = RaftScenario.CONFIG;
        Integer lease = null;
        Integer disk = null;
        Boolean persistLater = null;
        Boolean torn = null;
        var placement = new ArrayList<String>();
        var network = new ArrayList<String>();
        for (String option : options) {
            if (option.startsWith(REGIONS) || option.startsWith(FAR)) {
                placement.add(option);
            } else if (option.startsWith("prevote=")) {
                config = config.withPreVote(isOn(option));
            } else if (option.startsWith("checkquorum=")) {
                config = config.withCheckQuorum(isOn(option));
            } else if (option.startsWith("leasevote=")) {
                config = config.withVoteLease(isOn(option));
            } else if (option.startsWith("snapshot=")) {
                config = config.withSnapshotThreshold(Integer.parseInt(option.substring("snapshot=".length())));
            } else if (option.startsWith("expiry=")) {
                config = config.withSessionTimeout(Long.parseLong(option.substring("expiry=".length())));
            } else if (option.startsWith(MAX_SESSIONS)) {
                throw new IllegalArgumentException(option + " bounds registered sessions (ADR-0030), and this demo's"
                        + " clients do not register: only the sessions demo's do, and lab clients with expiry=T");
            } else if (option.startsWith("batchreads=")) {
                config = config.withBatchReads(isOn(option));
            } else if (option.startsWith("chunk=")) {
                config = config.withSnapshotChunk(Integer.parseInt(option.substring("chunk=".length())));
            } else if (option.startsWith("anchor=")) {
                config = config.withSnapshotAnchor(isOn(option));
            } else if (option.startsWith("lease=")) {
                lease = Integer.parseInt(option.substring("lease=".length()));
            } else if (option.startsWith("disk=")) {
                disk = Integer.parseInt(option.substring("disk=".length()));
            } else if (option.startsWith("persist=")) {
                persistLater = switch (option.substring("persist=".length())) {
                    case "first" -> false;
                    case "later" -> true;
                    default -> throw new IllegalArgumentException("Expected persist=first or persist=later but got "
                            + option);
                };
            } else if (option.startsWith("torn=")) {
                torn = isOn(option);
            } else {
                network.add(option);
            }
        }
        // ADR-0038: the disk first, since answering early and torn writes need one; named without one, they are refused,
        // as in cluster lines and lab scripts.
        if (disk != null) {
            config = config.withDiskDelay(disk);
        }
        if ((persistLater != null || torn != null) && config.diskDelay() == 0) {
            throw new IllegalArgumentException("persist= and torn= need a disk: disk=TICKS of at least 1 (ADR-0038)");
        }
        if (persistLater != null) {
            config = config.withPersistLater(persistLater);
        }
        if (torn != null) {
            config = config.withTornWrites(torn);
        }
        return new RaftOptions(lease == null ? config : config.withLeaseBound(lease), conditions(network),
                mesh(placement, RaftScenario.NODES));
    }

    /** The power-loss demo's options: those of the Raft demos, with {@link PowerLossScenario#DISK} unless {@code disk=D} names a disk. */
    static RaftOptions powerOptions(List<String> options) {
        if (options.stream().anyMatch(option -> option.startsWith("disk="))) {
            RaftOptions raft = raftOptions(options);
            if (raft.config().diskDelay() == 0) {
                throw new IllegalArgumentException("The power-loss demo needs a disk: disk=TICKS of at least 1");
            }
            return raft;
        }
        var withDisk = new ArrayList<String>();
        withDisk.add("disk=" + PowerLossScenario.DISK);
        withDisk.addAll(options);
        return raftOptions(withDisk);
    }

    /**
     * ADR-0035: {@code regions=LETTERS far=TICKS}, both or neither, for {@code servers} servers, with the demos'
     * latency within a region; neither gives the demos' own mesh. Given twice, an option takes its last value.
     */
    static Mesh mesh(List<String> options, int servers) {
        String regions = null;
        Long far = null;
        for (String option : options) {
            if (option.startsWith(REGIONS)) {
                regions = option.substring(REGIONS.length());
            } else {
                far = Long.parseLong(option.substring(FAR.length()));
            }
        }
        if ((regions == null) != (far == null)) {
            throw new IllegalArgumentException("Name the servers' regions and the latency between two together, for"
                    + " example regions=abbaa far=8 (ADR-0035)");
        }
        if (regions == null) {
            return Mesh.uniform(RaftScenario.LATENCY);
        }
        if (regions.length() != servers) {
            throw new IllegalArgumentException("regions=" + regions + " places " + regions.length() + " servers, not "
                    + servers + ": one letter per server");
        }
        return Mesh.placed(RaftScenario.LATENCY, regions, far);
    }

    /** The drift demo's options: those of the Raft demos, with the vote lease unless a vote rule is on, and {@link DriftScenario#BOUND} unless {@code lease=B} names a bound. */
    static RaftOptions driftOptions(List<String> options) {
        var others = options.stream().filter(option -> !option.startsWith("lease=")).toList();
        RaftOptions raft = raftOptions(others);
        RaftConfig config = DriftScenario.leasing(raft.config());
        for (String option : options) {
            if (option.startsWith("lease=")) {
                config = config.withLeaseBound(Integer.parseInt(option.substring("lease=".length())));
            }
        }
        return new RaftOptions(config, raft.conditions(), raft.mesh());
    }

    /**
     * The sessions demo's options: those of the Raft demos, with {@link SessionsScenario#EXPIRY} unless {@code expiry=T}
     * names one, and {@code maxsessions=N} (ADR-0030), with or without a timeout, since these clients always register.
     */
    static RaftOptions sessionsOptions(List<String> options) {
        RaftOptions raft = raftOptions(options.stream().filter(option -> !option.startsWith(MAX_SESSIONS)).toList());
        RaftConfig config = raft.config();
        for (String option : options) {
            if (option.startsWith(MAX_SESSIONS)) {
                config = config.withMaxSessions(Integer.parseInt(option.substring(MAX_SESSIONS.length())));
            }
        }
        boolean named = options.stream().anyMatch(option -> option.startsWith("expiry="));
        return new RaftOptions(named ? config : config.withSessionTimeout(SessionsScenario.EXPIRY), raft.conditions(),
                raft.mesh());
    }

    /** {@code KEY=on} is true and {@code KEY=off} is false; any other value is invalid. */
    private static boolean isOn(String option) {
        String key = option.substring(0, option.indexOf('='));
        return switch (option.substring(key.length() + 1)) {
            case "on" -> true;
            case "off" -> false;
            default -> throw new IllegalArgumentException("Expected " + key + "=on or " + key + "=off but got " + option);
        };
    }

    /**
     * Parses {@code key=value} options, since ADR-0029 {@code drift=PER_MILLE} and since ADR-0034
     * {@code bandwidth=RECORDS} among them; unknown keys and malformed numbers are rejected, and an option given twice
     * takes its last value.
     */
    static NetworkConditions conditions(List<String> options) {
        long seed = 0;
        long jitter = 0;
        int loss = 0;
        int drift = 0;
        int bandwidth = 0;
        for (String option : options) {
            String[] parts = option.split("=", 2);
            if (parts.length != 2) {
                throw new IllegalArgumentException("Expected key=value but got " + option);
            }
            switch (parts[0]) {
                case "seed" -> seed = Long.parseLong(parts[1]);
                case "jitter" -> jitter = Long.parseLong(parts[1]);
                case "loss" -> loss = Integer.parseInt(parts[1]);
                case "drift" -> drift = Integer.parseInt(parts[1]);
                case "bandwidth" -> bandwidth = Integer.parseInt(parts[1]);
                default -> throw new IllegalArgumentException("Unknown option " + parts[0]);
            }
        }
        return new NetworkConditions(seed, jitter, loss, drift, bandwidth);
    }

    private static void orderingDemo() {
        var scheduler = new DeterministicScheduler();
        scheduler.scheduleAt(new SimTime(10), clock ->
                System.out.println("tick=" + clock.now().ticks() + " event=first-at-ten"));
        scheduler.scheduleAt(new SimTime(2), clock ->
                System.out.println("tick=" + clock.now().ticks() + " event=earlier"));
        scheduler.scheduleAt(new SimTime(10), clock ->
                System.out.println("tick=" + clock.now().ticks() + " event=second-at-ten"));
        scheduler.runUntilIdle(100);
    }
}
