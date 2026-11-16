package chronos.app;

import chronos.consensus.AddServer;
import chronos.consensus.AutoTransfer;
import chronos.consensus.CatchUp;
import chronos.consensus.ClientCommand;
import chronos.consensus.ClientPolicy;
import chronos.consensus.ClusterSetup;
import chronos.consensus.JointChange;
import chronos.consensus.Membership;
import chronos.consensus.RaftClient;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.consensus.RemoveServer;
import chronos.consensus.SessionPolicy;
import chronos.consensus.TransferLeadership;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Control;
import chronos.network.Link;
import chronos.network.NetworkConditions;
import chronos.network.SimulatedNetwork;
import chronos.network.StreamDraws;
import chronos.network.TraceFormat;
import chronos.simulation.SplitMix64;
import chronos.visualization.LabAction;
import chronos.visualization.LabScript;
import chronos.visualization.LabSession;
import chronos.visualization.LabSetup;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HexFormat;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.TreeMap;
import java.util.stream.Collectors;

/**
 * A run file (ADR-0039), schema {@value #SCHEMA}: one finished run of a Raft cluster, as data. It holds the run's name,
 * the build that wrote it, how the cluster was built (a lab header, or nodes, links, clients, configuration, and
 * conditions with the seed), every call the run's driver made on the network in order ({@link Control}: the runs to a
 * tick and the controls given between them), the end, the events and generator draws, the trace's SHA-256 and, unless
 * left out, the trace itself, and last the SHA-256 of everything before it. {@link #replay()} builds the cluster again
 * from the data alone and makes the same calls: no scenario's code runs, so a demo's decisions (crash whichever node
 * leads at t=80) are replayed as the controls they became.
 *
 * <pre>
 * # chronos-run/1
 * name raft
 * provenance revision=3c1f0aa source=5a91c87e... java=25.0.4.1+1
 * setup cluster
 * links n1 -,2,2
 * links n2 2,-,2
 * links n3 2,2,-
 * config timeout=20-40 heartbeat=8
 * conditions rng=splitmix64 seed=1 jitter=0 loss=0
 * run t=80
 * t=80 crash n2
 * run t=160
 * end t=160 events=812
 * draws link=0 node=9 clock=0 disk=0
 * trace lines=402 sha256=...
 * (the trace: its header, one line per event, and its footer)
 * sha256 ...
 * </pre>
 *
 * <p>Parsing is strict: every line has one place and one form, numbers are written as Java writes them, and anything
 * unknown, out of place, or changed after writing (the last line's SHA-256) is refused with its line number; so is a
 * file that reads but could not run (a control on a node the setup does not have, a setup that builds no cluster). The
 * SHA-256 is not a signature: a deliberate edit can be resealed, and is then refused where it breaks the written form
 * or shown by the replay. A later optional field or control is written only where it is used, so files that do not use
 * it keep their meaning and text.
 */
record RunFile(String name, Provenance provenance, Optional<LabSetup> lab, ClusterSetup cluster, List<Control> controls,
        long end, long events, StreamDraws draws, int traceLines, String traceDigest, Optional<List<String>> trace) {
    static final String SCHEMA = "chronos-run/1";
    /** The generator every stream of a run draws from (ADR-0007); the only one this schema knows. */
    static final String RNG = SplitMix64.IDENTITY;
    /** The target word of an automatic transfer, as in a lab script (ADR-0033). */
    private static final String AUTO = "auto";

    RunFile {
        requireText("name", name);
        Objects.requireNonNull(provenance, "provenance");
        Objects.requireNonNull(lab, "lab");
        Objects.requireNonNull(cluster, "cluster");
        controls = List.copyOf(controls);
        Objects.requireNonNull(draws, "draws");
        Objects.requireNonNull(traceDigest, "traceDigest");
        trace = trace.map(List::copyOf);
        lab.ifPresent(setup -> {
            if (!setup.clusterSetup().equals(cluster)) {
                throw new IllegalArgumentException("The lab header does not build this cluster");
            }
        });
        long run = 0;
        Control previous = null;
        for (Control control : controls) {
            if (control.at().ticks() < run) {
                throw new IllegalArgumentException("A control given at t=" + run + " cannot take effect at t="
                        + control.at().ticks());
            }
            if (control instanceof Control.Run(SimTime to)) {
                if (previous instanceof Control.Run) {
                    throw new IllegalArgumentException("Two runs in a row are written as one");
                }
                run = to.ticks();
            }
            previous = control;
        }
        if (end != run) {
            throw new IllegalArgumentException("The run ends at its last run's tick, t=" + run + ", not t=" + end);
        }
        if (events < 0 || traceLines < 2) {
            throw new IllegalArgumentException("A trace has a header and a footer, and events are counted from 0");
        }
        if (trace.isPresent() && (trace.get().size() != traceLines || !sha256(text(trace.get())).equals(traceDigest))) {
            throw new IllegalArgumentException("The trace has " + trace.get().size() + " lines and SHA-256 "
                    + sha256(text(trace.get())) + ", not " + traceLines + " lines and " + traceDigest);
        }
    }

    /** The finished run of {@code cluster}, built by any code, as a file named {@code name}, with or without its trace. */
    static RunFile of(String name, RaftCluster cluster, Provenance provenance, boolean withTrace) {
        return of(name, Optional.empty(), cluster, provenance, withTrace);
    }

    /** A laboratory session's run so far, with the lab's header as its setup so the laboratory can open it again. */
    static RunFile ofLab(String name, LabSession session, Provenance provenance, boolean withTrace) {
        return of(name, Optional.of(session.setup()), session.cluster(), provenance, withTrace);
    }

    private static RunFile of(String name, Optional<LabSetup> lab, RaftCluster cluster, Provenance provenance,
            boolean withTrace) {
        SimulatedNetwork network = cluster.network();
        List<Control> controls = network.controls();
        for (Control control : controls) {
            line(control); // refuses an input with no line before anything is written
        }
        List<String> trace = traceOf(name, network);
        return new RunFile(name, provenance, lab, cluster.setup(), controls, network.now().ticks(), network.events(),
                network.streamDraws(), trace.size(), sha256(text(trace)), withTrace ? Optional.of(trace)
                        : Optional.empty());
    }

    /** The same file without its trace, only the trace's SHA-256 and line count: the form for long or many runs. */
    RunFile withoutTrace() {
        return new RunFile(name, provenance, lab, cluster, controls, end, events, draws, traceLines, traceDigest,
                Optional.empty());
    }

    /**
     * The run's trace as text lines: the header (named {@code name}), one line per event, and the footer with the
     * network's own count of events, as {@code script FILE} prints them for a lab run.
     */
    static List<String> traceOf(String name, SimulatedNetwork network) {
        var lines = new ArrayList<String>();
        lines.add(TraceFormat.header(name, network.topology(), network.conditions()));
        network.trace().forEach(event -> lines.add(TraceFormat.line(event)));
        lines.add(TraceFormat.footer(network, "horizon", network.events()));
        for (String line : lines) {
            if (line.contains("\n") || line.contains("\r")) {
                throw new IllegalArgumentException("A trace line holds a line break: " + line.lines().findFirst()
                        .orElse(""));
            }
        }
        return lines;
    }

    /** Lines joined with a line break after each, as files hold them. */
    static String text(List<String> lines) {
        var text = new StringBuilder();
        lines.forEach(line -> text.append(line).append('\n'));
        return text.toString();
    }

    /** The SHA-256 of {@code text} in UTF-8, as lowercase hexadecimal: what {@code sha256sum} prints for the file. */
    static String sha256(String text) {
        try {
            return HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256")
                    .digest(text.getBytes(StandardCharsets.UTF_8)));
        } catch (NoSuchAlgorithmException impossible) {
            throw new IllegalStateException("Every Java platform has SHA-256", impossible);
        }
    }

    // ---- Writing ----

    /** The file as text; its last line is the SHA-256 of every line before it. */
    String format() {
        var lines = new ArrayList<String>();
        lines.add("# " + SCHEMA);
        lines.add("name " + name);
        lines.add("provenance revision=" + provenance.revision() + " source=" + provenance.sourceDigest() + " java="
                + provenance.java());
        if (lab.isPresent()) {
            lines.add("setup lab " + LabScript.header(lab.get()));
        } else {
            lines.add("setup cluster");
            lines.addAll(setupLines(cluster));
        }
        controls.forEach(control -> lines.add(line(control)));
        lines.add("end t=" + end + " events=" + events);
        lines.add(drawsText(draws));
        if (trace.isPresent()) {
            lines.add("trace lines=" + traceLines + " sha256=" + traceDigest);
            lines.addAll(trace.get());
        } else {
            lines.add("digest lines=" + traceLines + " sha256=" + traceDigest);
        }
        String body = text(lines);
        return body + "sha256 " + sha256(body) + "\n";
    }

    /** A cluster setup's lines: the links of each node, the spares, each client and its operations, config, conditions. */
    static List<String> setupLines(ClusterSetup setup) {
        var lines = new ArrayList<String>();
        var latency = new TreeMap<NodeId, TreeMap<NodeId, Long>>();
        setup.nodes().forEach(node -> latency.put(node, new TreeMap<>()));
        setup.links().forEach(link -> latency.get(link.from()).put(link.to(), link.latencyTicks()));
        for (NodeId from : setup.nodes()) {
            lines.add("links " + from + " " + setup.nodes().stream().map(to -> latency.get(from).containsKey(to)
                    ? Long.toString(latency.get(from).get(to)) : "-").collect(Collectors.joining(",")));
        }
        if (!setup.spares().isEmpty()) {
            lines.add("spares " + names(setup.spares()));
        }
        setup.clients().forEach((node, client) -> {
            lines.add("client " + node + " " + policyText(client.policy()));
            for (String operation : client.operations()) {
                requireText("operation", operation);
                lines.add("operation " + node + " " + operation);
            }
        });
        lines.add("config " + configText(setup.config()));
        lines.add("conditions " + conditionsText(setup.conditions()));
        return lines;
    }

    /** The configuration's fields as the lab header writes them: timing first, then each option only where it is used. */
    static String configText(RaftConfig config) {
        return "timeout=" + config.electionTimeoutMin() + "-" + config.electionTimeoutMax() + " heartbeat="
                + config.heartbeatInterval()
                + (config.preVote() ? " prevote=on" : "") + (config.checkQuorum() ? " checkquorum=on" : "")
                + (config.voteLease() ? " leasevote=on" : "")
                + (config.snapshotThreshold() > 0 ? " snapshot=" + config.snapshotThreshold() : "")
                + (config.snapshotChunk() > 0 ? " chunk=" + config.snapshotChunk() : "")
                + (config.sessionTimeout() > 0 ? " expiry=" + config.sessionTimeout() : "")
                + (config.maxSessions() > 0 ? " maxsessions=" + config.maxSessions() : "")
                + (config.leaseBound() > 0 ? " lease=" + config.leaseBound() : "")
                + (config.batchReads() ? " batchreads=on" : "") + (config.snapshotAnchor() ? " anchor=on" : "")
                + (config.diskDelay() > 0 ? " disk=" + config.diskDelay() : "")
                + (config.persistLater() ? " persist=later" : "") + (config.tornWrites() ? " torn=on" : "");
    }

    /** The generator, the seed, jitter, and loss, and the drift and bandwidth only where they are used. */
    static String conditionsText(NetworkConditions conditions) {
        return "rng=" + RNG + " seed=" + conditions.seed() + " jitter=" + conditions.maxJitterTicks() + " loss="
                + conditions.lossPerMille()
                + (conditions.maxDriftPerMille() > 0 ? " drift=" + conditions.maxDriftPerMille() : "")
                + (conditions.bandwidth() > 0 ? " bandwidth=" + conditions.bandwidth() : "");
    }

    /** A client's policy: mode, reads, the home where it has one, window, start, timeout, its session, FIFO, seen. */
    static String policyText(ClientPolicy policy) {
        SessionPolicy session = policy.session();
        return "mode=" + policy.mode().label() + " reads=" + policy.readMode().label()
                + (policy.home() != null ? " home=" + policy.home() : "") + " window=" + policy.window() + " start="
                + policy.start() + " timeout=" + policy.timeout()
                + (session != null ? " keepalive=" + session.keepAlive() + " after=" + session.afterExpiry().label()
                        + (session.retried() ? " retried=on" : "") : "")
                + (policy.fifo() ? " fifo=on" : "") + (policy.seen() ? " seen=on" : "");
    }

    /**
     * A call's line: {@code run t=T}, or the tick a control takes effect and its words, the laboratory's where it has
     * them ({@code crash}, {@code recover}, {@code partition}, {@code heal}, {@code clock}, {@code command},
     * {@code transfer}, {@code add}, {@code remove}) and {@code joint} and {@code catch-up} for the two inputs it has no
     * control for. Fails for an input of another kind.
     */
    static String line(Control control) {
        String at = "t=" + control.at().ticks() + " ";
        return switch (control) {
            case Control.Run run -> "run t=" + run.at().ticks();
            case Control.Crash crash -> at + "crash " + crash.node();
            case Control.Recover recover -> at + "recover " + recover.node();
            case Control.Partition partition -> at + "partition " + names(partition.side());
            case Control.Heal _ -> at + "heal";
            case Control.Clock clock -> at + "clock " + clock.node() + " " + clock.rate();
            case Control.Input input -> at + switch (input.body()) {
                case ClientCommand(String command) -> {
                    requireText("command", command);
                    yield "command " + input.node() + " " + command;
                }
                case TransferLeadership(NodeId target) -> "transfer " + input.node() + " " + target;
                case AutoTransfer _ -> "transfer " + input.node() + " " + AUTO;
                case AddServer(NodeId server) -> "add " + input.node() + " " + server;
                case RemoveServer(NodeId server) -> "remove " + input.node() + " " + server;
                case JointChange(Membership target) -> "joint " + input.node() + " " + names(target.members());
                case CatchUp(NodeId server) -> "catch-up " + input.node() + " " + server;
                default -> throw new IllegalArgumentException("A run file has no line for the input "
                        + input.body() + " (" + SCHEMA + ")");
            };
        };
    }

    private static String names(java.util.Collection<NodeId> nodes) {
        return nodes.stream().map(NodeId::toString).collect(Collectors.joining(","));
    }

    /** Text that fits on one line of a file: not empty, no surrounding spaces, no line breaks. */
    private static void requireText(String what, String text) {
        Objects.requireNonNull(text, what);
        if (text.isEmpty() || !text.equals(text.strip()) || text.contains("\n") || text.contains("\r")) {
            throw new IllegalArgumentException("A run file's " + what + " is text on one line, not '" + text + "'");
        }
    }

    // ---- Reading ----

    /**
     * Reads a run file. Line endings may be {@code \r\n}; everything else must be exactly as {@link #format()} writes
     * it, or it is refused with its line number. The last line's SHA-256 is checked first, so a file changed after it
     * was written is refused before anything in it is read.
     */
    static RunFile parse(String text) {
        String file = text.replace("\r\n", "\n");
        if (file.isEmpty() || !file.endsWith("\n")) {
            throw new IllegalArgumentException("A run file ends with a line break");
        }
        int last = file.lastIndexOf('\n', file.length() - 2);
        String body = file.substring(0, last + 1);
        String digest = file.substring(last + 1, file.length() - 1);
        List<String> lines = body.lines().toList();
        if (!digest.startsWith("sha256 ")) {
            if (file.startsWith("# chronos-run/") && !file.startsWith("# " + SCHEMA + "\n")) {
                throw new IllegalArgumentException("Line 1: this build reads " + SCHEMA + ", not "
                        + file.lines().findFirst().orElse("").substring(2));
            }
            throw new IllegalArgumentException("Line " + (lines.size() + 1) + ": expected the file's sha256 last");
        }
        String actual = sha256(body);
        if (!digest.substring("sha256 ".length()).equals(actual)) {
            throw new IllegalArgumentException("Line " + (lines.size() + 1) + ": the file changed after it was written"
                    + " (its lines have SHA-256 " + actual + ")");
        }
        RunFile read = new Reader(lines).file();
        // The whole file in the one form this build writes (the build audit's B28-m1): a field order, a lone carriage
        // return, or any other text the reader took but would not write is refused at the first line that differs.
        String again = read.format();
        if (!again.equals(file)) {
            String[] given = file.split("\n", -1);
            String[] written = again.split("\n", -1);
            int line = 0;
            while (line < given.length && line < written.length && given[line].equals(written[line])) {
                line++;
            }
            throw new IllegalArgumentException("Line " + (line + 1) + ": not written as this build writes it: "
                    + (line < written.length ? written[line] : "(nothing)"));
        }
        return read;
    }

    /** Reads the lines of a file whose SHA-256 matched, in order, each in its one place. */
    private static final class Reader {
        private final List<String> lines;
        private int next;

        Reader(List<String> lines) {
            this.lines = lines;
        }

        RunFile file() {
            try {
                return read();
            } catch (IllegalArgumentException invalid) {
                throw new IllegalArgumentException("Line " + Math.max(1, next) + ": " + invalid.getMessage(), invalid);
            } catch (ArithmeticException outOfRange) {
                // A count that does not fit its field (the build audit's B28-m1): refused like any other bad number.
                throw new IllegalArgumentException("Line " + Math.max(1, next) + ": a number out of its field's range ("
                        + outOfRange.getMessage() + ")", outOfRange);
            }
        }

        private RunFile read() {
            String header = take();
            if (!header.equals("# " + SCHEMA)) {
                throw new IllegalArgumentException(header.startsWith("# chronos-run/")
                        ? "this build reads " + SCHEMA + ", not " + header.substring(2)
                        : "expected # " + SCHEMA);
            }
            String name = rest("name");
            requireText("name", name);
            var provenance = fields(rest("provenance"), List.of("revision", "source", "java"), List.of());
            Provenance written = new Provenance(provenance.get("revision"), provenance.get("source"),
                    provenance.get("java"));
            String setup = take();
            Optional<LabSetup> lab;
            ClusterSetup cluster;
            if (setup.startsWith("setup lab ")) {
                String labHeader = setup.substring("setup lab ".length());
                LabSetup labSetup = LabScript.parseHeader(labHeader);
                if (!LabScript.header(labSetup).equals(labHeader)) {
                    throw new IllegalArgumentException("the lab header is not written as this build writes it: "
                            + LabScript.header(labSetup));
                }
                lab = Optional.of(labSetup);
                cluster = labSetup.clusterSetup();
            } else if (setup.equals("setup cluster")) {
                lab = Optional.empty();
                cluster = clusterSetup();
            } else {
                throw new IllegalArgumentException("expected setup lab HEADER or setup cluster");
            }
            var controls = new ArrayList<Control>();
            long run = 0;
            while (!peek().startsWith("end ")) {
                String line = take();
                Control control = control(line);
                requireRunnable(control, cluster.nodes());
                if (control.at().ticks() < run) {
                    throw new IllegalArgumentException("a control given at t=" + run + " cannot take effect at t="
                            + control.at().ticks());
                }
                if (control instanceof Control.Run(SimTime to)) {
                    if (!controls.isEmpty() && controls.getLast() instanceof Control.Run) {
                        throw new IllegalArgumentException("two runs in a row are written as one");
                    }
                    run = to.ticks();
                }
                controls.add(control);
            }
            var end = fields(rest("end"), List.of("t", "events"), List.of());
            long endTick = number(end.get("t"));
            if (endTick != run) {
                throw new IllegalArgumentException("the run ends at its last run's tick, t=" + run);
            }
            var drawn = fields(rest("draws"), List.of("link", "node", "clock", "disk"), List.of());
            var draws = new StreamDraws(number(drawn.get("link")), number(drawn.get("node")),
                    number(drawn.get("clock")), number(drawn.get("disk")));
            String kind = take();
            boolean full = kind.startsWith("trace ");
            if (!full && !kind.startsWith("digest ")) {
                throw new IllegalArgumentException("expected trace lines=N sha256=HEX or digest lines=N sha256=HEX");
            }
            var traced = fields(kind.substring(kind.indexOf(' ') + 1), List.of("lines", "sha256"), List.of());
            int count = Math.toIntExact(number(traced.get("lines")));
            String traceDigest = traced.get("sha256");
            if (!traceDigest.matches("[0-9a-f]{64}")) {
                throw new IllegalArgumentException("a SHA-256 is 64 lowercase hexadecimal digits");
            }
            Optional<List<String>> trace = Optional.empty();
            if (full) {
                if (lines.size() - next != count) {
                    throw new IllegalArgumentException("expected " + count + " trace lines, found " + (lines.size()
                            - next));
                }
                trace = Optional.of(List.copyOf(lines.subList(next, lines.size())));
                String first = trace.get().getFirst();
                if (!first.startsWith("# " + TraceFormat.SCHEMA + " scenario=" + name + " ")) {
                    throw new IllegalArgumentException("the trace starts with # " + TraceFormat.SCHEMA + " scenario="
                            + name);
                }
                next = lines.size();
            } else if (next != lines.size()) {
                throw new IllegalArgumentException("nothing follows the digest but the file's sha256");
            }
            return new RunFile(name, written, lab, cluster, controls, endTick, number(end.get("events")), draws, count,
                    traceDigest, trace);
        }

        private ClusterSetup clusterSetup() {
            var nodes = new ArrayList<NodeId>();
            var rows = new ArrayList<String>();
            while (peek().startsWith("links ")) {
                String[] parts = rest("links").split(" ", -1);
                if (parts.length != 2) {
                    throw new IllegalArgumentException("expected links NODE LATENCIES");
                }
                nodes.add(node(parts[0]));
                rows.add(parts[1]);
            }
            if (nodes.isEmpty()) {
                throw new IllegalArgumentException("a cluster setup starts with a links line per node");
            }
            var links = new ArrayList<Link>();
            for (int from = 0; from < nodes.size(); from++) {
                String[] cells = rows.get(from).split(",", -1);
                if (cells.length != nodes.size()) {
                    throw new IllegalArgumentException("links " + nodes.get(from) + " needs " + nodes.size()
                            + " cells, one per node");
                }
                for (int to = 0; to < nodes.size(); to++) {
                    if (cells[to].equals("-")) {
                        continue;
                    }
                    if (to == from) {
                        throw new IllegalArgumentException("a node has no link to itself: write -");
                    }
                    links.add(new Link(nodes.get(from), nodes.get(to), number(cells[to])));
                }
            }
            List<NodeId> spares = peek().startsWith("spares ") ? nodeList(rest("spares")) : List.of();
            var clients = new TreeMap<NodeId, ClusterSetup.Client>();
            while (peek().startsWith("client ")) {
                String[] parts = rest("client").split(" ", 2);
                NodeId client = node(parts[0]);
                ClientPolicy policy = policy(parts.length == 2 ? parts[1] : "");
                var operations = new ArrayList<String>();
                while (peek().startsWith("operation ")) {
                    String[] operation = rest("operation").split(" ", 2);
                    if (operation.length != 2 || !node(operation[0]).equals(client)) {
                        throw new IllegalArgumentException("expected operation " + client + " TEXT");
                    }
                    requireText("operation", operation[1]);
                    operations.add(operation[1]);
                }
                if (!clients.isEmpty() && clients.lastKey().compareTo(client) >= 0) {
                    throw new IllegalArgumentException("clients are written once each, in node order");
                }
                clients.put(client, new ClusterSetup.Client(operations, policy));
            }
            RaftConfig config = config(rest("config"));
            NetworkConditions conditions = conditions(rest("conditions"));
            var setup = new ClusterSetup(nodes, links, config, conditions, clients, spares);
            if (!setupLines(setup).equals(lines.subList(lines.indexOf("setup cluster") + 1, next))) {
                throw new IllegalArgumentException("the setup is not written as this build writes it");
            }
            try {
                RaftCluster.of(setup);
            } catch (IllegalArgumentException unbuildable) {
                throw new IllegalArgumentException("the setup does not build a cluster: " + unbuildable.getMessage(),
                        unbuildable);
            }
            return setup;
        }

        /**
         * A control the network would refuse fails a replay where a file has nothing wrong in its form: the node it is
         * given to must be one of the setup's, and a partition must leave a node on the other side.
         */
        private static void requireRunnable(Control control, List<NodeId> nodes) {
            List<NodeId> given = switch (control) {
                case Control.Run _, Control.Heal _ -> List.of();
                case Control.Crash crash -> List.of(crash.node());
                case Control.Recover recover -> List.of(recover.node());
                case Control.Partition partition -> partition.side();
                case Control.Clock clock -> List.of(clock.node());
                case Control.Input input -> List.of(input.node());
            };
            for (NodeId node : given) {
                if (!nodes.contains(node)) {
                    throw new IllegalArgumentException("the setup has no node " + node);
                }
            }
            if (control instanceof Control.Partition partition && partition.side().size() == nodes.size()) {
                throw new IllegalArgumentException("a partition must leave a node on the other side");
            }
        }

        private static ClientPolicy policy(String text) {
            var fields = fields(text, List.of("mode", "reads", "window", "start", "timeout"),
                    List.of("home", "keepalive", "after", "retried", "fifo", "seen"));
            SessionPolicy session = null;
            if (fields.containsKey("keepalive") || fields.containsKey("after") || fields.containsKey("retried")) {
                if (!fields.containsKey("keepalive") || !fields.containsKey("after")) {
                    throw new IllegalArgumentException("a session needs keepalive=TICKS and after=stop|reregister");
                }
                session = new SessionPolicy(number(fields.get("keepalive")),
                        SessionPolicy.AfterExpiry.parse(fields.get("after")), on(fields, "retried"));
            }
            String home = fields.get("home");
            return new ClientPolicy(RaftClient.Mode.parse(fields.get("mode")), ReadMode.parse(fields.get("reads")),
                    home == null ? null : node(home), Math.toIntExact(number(fields.get("window"))),
                    number(fields.get("start")), number(fields.get("timeout")), session, on(fields, "fifo"),
                    on(fields, "seen"));
        }

        private static RaftConfig config(String text) {
            var fields = fields(text, List.of("timeout", "heartbeat"), List.of("prevote", "checkquorum", "leasevote",
                    "snapshot", "chunk", "expiry", "maxsessions", "lease", "batchreads", "anchor", "disk", "persist",
                    "torn"));
            String[] timeout = fields.get("timeout").split("-", -1);
            if (timeout.length != 2) {
                throw new IllegalArgumentException("expected timeout=MIN-MAX");
            }
            if (fields.containsKey("persist") && !fields.get("persist").equals("later")) {
                throw new IllegalArgumentException("expected persist=later or nothing (first is written as nothing)");
            }
            return new RaftConfig(number(timeout[0]), number(timeout[1]), number(fields.get("heartbeat")))
                    .withPreVote(on(fields, "prevote")).withCheckQuorum(on(fields, "checkquorum"))
                    .withVoteLease(on(fields, "leasevote"))
                    .withSnapshotThreshold(Math.toIntExact(count(fields, "snapshot")))
                    .withSnapshotChunk(Math.toIntExact(count(fields, "chunk")))
                    .withSessionTimeout(count(fields, "expiry"))
                    .withMaxSessions(Math.toIntExact(count(fields, "maxsessions")))
                    .withLeaseBound(Math.toIntExact(count(fields, "lease"))).withBatchReads(on(fields, "batchreads"))
                    .withSnapshotAnchor(on(fields, "anchor")).withDiskDelay(Math.toIntExact(count(fields, "disk")))
                    .withPersistLater(fields.containsKey("persist")).withTornWrites(on(fields, "torn"));
        }

        private static NetworkConditions conditions(String text) {
            var fields = fields(text, List.of("rng", "seed", "jitter", "loss"), List.of("drift", "bandwidth"));
            if (!fields.get("rng").equals(RNG)) {
                throw new IllegalArgumentException("this build draws from " + RNG + " only, not " + fields.get("rng"));
            }
            return new NetworkConditions(number(fields.get("seed")), number(fields.get("jitter")),
                    Math.toIntExact(number(fields.get("loss"))), Math.toIntExact(count(fields, "drift")),
                    Math.toIntExact(count(fields, "bandwidth")));
        }

        /** An optional count: absent is 0; present, a positive number (0 is written as nothing). */
        private static long count(TreeMap<String, String> fields, String key) {
            if (!fields.containsKey(key)) {
                return 0;
            }
            long value = number(fields.get(key));
            if (value < 1) {
                throw new IllegalArgumentException(key + "=0 is written as nothing");
            }
            return value;
        }

        /** An optional switch: absent is off; present, {@code on} (off is written as nothing). */
        private static boolean on(TreeMap<String, String> fields, String key) {
            if (!fields.containsKey(key)) {
                return false;
            }
            if (!fields.get(key).equals("on")) {
                throw new IllegalArgumentException("expected " + key + "=on or nothing");
            }
            return true;
        }

        private static Control control(String line) {
            if (line.startsWith("run ")) {
                String tick = line.substring("run ".length());
                return new Control.Run(tick(tick));
            }
            String[] words = line.split(" ", 3);
            if (words.length < 2) {
                throw new IllegalArgumentException("expected run t=T or t=T CONTROL");
            }
            SimTime at = tick(words[0]);
            String argument = words.length == 3 ? words[2] : "";
            String[] pair = argument.split(" ", -1);
            Control control = switch (words[1]) {
                case "crash" -> new Control.Crash(at, node(argument));
                case "recover" -> new Control.Recover(at, node(argument));
                case "partition" -> new Control.Partition(at, nodeList(argument));
                case "heal" -> {
                    if (words.length != 2) {
                        throw new IllegalArgumentException("heal takes no argument");
                    }
                    yield new Control.Heal(at);
                }
                case "clock" -> new Control.Clock(at, node(pairOf(pair, 0)), Math.toIntExact(number(pairOf(pair, 1))));
                case "command" -> {
                    String[] target = argument.split(" ", 2);
                    if (target.length != 2) {
                        throw new IllegalArgumentException("expected command NODE TEXT");
                    }
                    requireText("command", target[1]);
                    yield new Control.Input(at, node(target[0]), new ClientCommand(target[1]));
                }
                case "transfer" -> new Control.Input(at, node(pairOf(pair, 0)), pairOf(pair, 1).equals(AUTO)
                        ? new AutoTransfer() : new TransferLeadership(node(pairOf(pair, 1))));
                case "add" -> new Control.Input(at, node(pairOf(pair, 0)), new AddServer(node(pairOf(pair, 1))));
                case "remove" -> new Control.Input(at, node(pairOf(pair, 0)), new RemoveServer(node(pairOf(pair, 1))));
                case "joint" -> new Control.Input(at, node(pairOf(pair, 0)),
                        new JointChange(Membership.of(nodeList(pairOf(pair, 1)))));
                case "catch-up" -> new Control.Input(at, node(pairOf(pair, 0)), new CatchUp(node(pairOf(pair, 1))));
                default -> throw new IllegalArgumentException("unknown control " + words[1]);
            };
            if (!line(control).equals(line)) {
                throw new IllegalArgumentException("the control is not written as this build writes it");
            }
            return control;
        }

        private static String pairOf(String[] pair, int index) {
            if (pair.length != 2) {
                throw new IllegalArgumentException("expected two words after the control");
            }
            return pair[index];
        }

        /** Fields {@code key=value} separated by single spaces: the required ones and any of the optional ones, once. */
        private static TreeMap<String, String> fields(String text, List<String> required, List<String> optional) {
            var fields = new TreeMap<String, String>();
            for (String token : text.split(" ", -1)) {
                String[] pair = token.split("=", 2);
                if (pair.length != 2 || pair[1].isEmpty() || !(required.contains(pair[0])
                        || optional.contains(pair[0])) || fields.put(pair[0], pair[1]) != null) {
                    throw new IllegalArgumentException("unexpected or repeated field '" + token + "'");
                }
            }
            for (String key : required) {
                if (!fields.containsKey(key)) {
                    throw new IllegalArgumentException("missing " + key + "=");
                }
            }
            return fields;
        }

        /** A whole number written as Java writes it: no sign but a minus, no leading zeros. */
        private static long number(String text) {
            long value;
            try {
                value = Long.parseLong(text);
            } catch (NumberFormatException notANumber) {
                throw new IllegalArgumentException("expected a number, not '" + text + "'");
            }
            if (!Long.toString(value).equals(text)) {
                throw new IllegalArgumentException("expected " + value + ", not '" + text + "'");
            }
            return value;
        }

        private static SimTime tick(String token) {
            if (!token.startsWith("t=")) {
                throw new IllegalArgumentException("expected t=TICK, not " + token);
            }
            return new SimTime(number(token.substring(2)));
        }

        private static NodeId node(String token) {
            if (!token.matches("n[1-9][0-9]*")) {
                throw new IllegalArgumentException("expected a node like n3, not '" + token + "'");
            }
            return new NodeId(Integer.parseInt(token.substring(1)));
        }

        private static List<NodeId> nodeList(String text) {
            var nodes = new ArrayList<NodeId>();
            for (String token : text.split(",", -1)) {
                nodes.add(node(token));
            }
            return nodes;
        }

        private String take() {
            if (next == lines.size()) {
                throw new IllegalArgumentException("the file ends too early");
            }
            return lines.get(next++);
        }

        private String peek() {
            if (next == lines.size()) {
                throw new IllegalArgumentException("the file ends too early");
            }
            return lines.get(next);
        }

        private String rest(String keyword) {
            String line = take();
            if (!line.startsWith(keyword + " ")) {
                throw new IllegalArgumentException("expected " + keyword);
            }
            return line.substring(keyword.length() + 1);
        }
    }

    // ---- Replaying ----

    /** A run replayed from a file: the cluster, its trace lines, and why it stopped early, if it did. */
    record Replayed(RaftCluster cluster, List<String> trace, String digest, Optional<String> stopped) {}

    /**
     * Builds the cluster again from the setup and makes the recorded calls in order; no scenario code runs. Each run
     * may process at most the recorded number of events (at least one), which the recorded run never needed more of in
     * one run, so a replay that diverges into more work stops instead of running on.
     */
    Replayed replay() {
        return replay(controls, Math.max(1, events));
    }

    /**
     * The control of EXP-0043: the same controls, each given at the tick it takes effect, after the run reached it, in
     * the order of those ticks, and run there at once, as the laboratory applies an action; that is what the trace's
     * own fault and input lines say, so a control the run never executed is left out ({@link #executed}). It differs
     * from {@link #replay()} wherever a control was given ahead of its tick.
     */
    Replayed replayAtTheirTicks() {
        var calls = new ArrayList<Control>();
        executed(controls).stream().sorted(Comparator.comparing(Control::at)).forEach(control -> {
                    calls.add(new Control.Run(control.at()));
                    calls.add(control);
                    calls.add(new Control.Run(control.at()));
                });
        calls.add(new Control.Run(new SimTime(end)));
        return replay(calls, Math.addExact(Math.multiplyExact(events, 4), 1_000_000));
    }

    /**
     * The controls a run with these calls executed, in order: each given before its last run and taking effect by that
     * run's tick. One given after the last run, or for a tick past the end, never ran: the trace has no line for it, so
     * the replay at the controls' ticks leaves it out (the build audit's B28-m2).
     */
    static List<Control> executed(List<Control> calls) {
        int last = -1;
        for (int i = 0; i < calls.size(); i++) {
            if (calls.get(i) instanceof Control.Run) {
                last = i;
            }
        }
        var executed = new ArrayList<Control>();
        for (int i = 0; i < last; i++) {
            Control control = calls.get(i);
            if (!(control instanceof Control.Run) && control.at().compareTo(calls.get(last).at()) <= 0) {
                executed.add(control);
            }
        }
        return List.copyOf(executed);
    }

    private Replayed replay(List<Control> calls, long budget) {
        RaftCluster replayed = RaftCluster.of(cluster);
        SimulatedNetwork network = replayed.network();
        Optional<String> stopped = Optional.empty();
        try {
            for (Control call : calls) {
                give(network, call, budget);
            }
        } catch (RuntimeException stop) {
            stopped = Optional.of("t=" + network.now().ticks() + ": " + stop.getMessage());
        }
        List<String> lines = traceOf(name, network);
        return new Replayed(replayed, lines, sha256(text(lines)), stopped);
    }

    /** Makes one recorded call on the network. */
    static void give(SimulatedNetwork network, Control call, long budget) {
        switch (call) {
            case Control.Run run -> network.runUntil(run.at(), budget);
            case Control.Crash crash -> network.scheduleCrash(crash.at(), crash.node());
            case Control.Recover recover -> network.scheduleRecover(recover.at(), recover.node());
            case Control.Partition partition -> network.schedulePartition(partition.at(), partition.side());
            case Control.Heal heal -> network.scheduleHeal(heal.at());
            case Control.Clock clock -> network.scheduleClockRate(clock.at(), clock.node(), clock.rate());
            case Control.Input input -> network.scheduleInput(input.at(), input.node(), input.body());
        }
    }

    /**
     * True when {@code replayed} gave exactly the recorded run: it did not stop, its trace's SHA-256 is the recorded one
     * (which the recorded lines, when the file has them, are checked to have when the file is read), and it ended at the
     * recorded tick with the recorded events and draws by domain (the plan audit's M2: the trace's footer has their
     * totals, the file's own lines more).
     */
    boolean matches(Replayed replayed) {
        return replayed.stopped().isEmpty() && replayed.digest().equals(traceDigest) && counts(replayed).isEmpty();
    }

    /** How the replayed network's end, events, or draws differ from the file's lines, or empty when they do not. */
    private Optional<String> counts(Replayed replayed) {
        SimulatedNetwork network = replayed.cluster().network();
        if (network.now().ticks() != end || network.events() != events) {
            return Optional.of("recorded end t=" + end + " events=" + events + ", replayed t=" + network.now().ticks()
                    + " events=" + network.events());
        }
        if (!network.streamDraws().equals(draws)) {
            return Optional.of("recorded " + drawsText(draws) + ", replayed " + drawsText(network.streamDraws()));
        }
        return Optional.empty();
    }

    private static String drawsText(StreamDraws draws) {
        return "draws link=" + draws.link() + " node=" + draws.node() + " clock=" + draws.clock() + " disk="
                + draws.disk();
    }

    /**
     * One line on how the replay compares with the record: {@code match}, or where it first differs (the first line
     * that differs, or with a digest alone the two digests and line counts; with the same trace, the end, events, or
     * draws), or where it stopped.
     */
    String compare(Replayed replayed) {
        if (replayed.stopped().isPresent()) {
            return "stopped at " + replayed.stopped().get();
        }
        if (matches(replayed)) {
            return "match: " + traceLines + " trace lines, sha256 " + traceDigest;
        }
        if (replayed.digest().equals(traceDigest)) {
            return "mismatch: " + counts(replayed).orElseThrow();
        }
        if (trace.isPresent()) {
            List<String> recorded = trace.get();
            List<String> again = replayed.trace();
            int line = 0;
            while (line < recorded.size() && line < again.size() && recorded.get(line).equals(again.get(line))) {
                line++;
            }
            return "mismatch at trace line " + (line + 1) + ": recorded '" + (line < recorded.size()
                    ? recorded.get(line) : "(end)") + "', replayed '" + (line < again.size() ? again.get(line) : "(end)")
                    + "'";
        }
        return "mismatch: recorded " + traceLines + " trace lines with sha256 " + traceDigest + ", replayed "
                + replayed.trace().size() + " with sha256 " + replayed.digest();
    }

    /** Which build wrote the file, against the one replaying it: {@code this build}, {@code another build}, or unknown. */
    String writtenBy(Provenance current) {
        String source = provenance.sourceDigest();
        if (source.equals(Provenance.UNKNOWN) || current.sourceDigest().equals(Provenance.UNKNOWN)) {
            return "written by a build that cannot be compared (sources " + source + ")";
        }
        return source.equals(current.sourceDigest()) ? "written by this build"
                : "written by another build (sources " + source + ", revision " + provenance.revision() + ")";
    }

    // ---- The laboratory ----

    /**
     * The laboratory's script of this run (ADR-0039): its lab header, and each control as the action that gave it, at
     * its tick. Refused for a file not written by the laboratory, or with a control the laboratory never gives: one
     * given ahead of its tick, one not run at once, or an input it has no control for.
     */
    LabScript labScript() {
        LabSetup setup = lab.orElseThrow(() -> new IllegalArgumentException("Run " + name + " was not written by the"
                + " laboratory (setup cluster): replay it with replay FILE"));
        var actions = new ArrayList<LabAction>();
        long run = 0;
        for (int i = 0; i < controls.size(); i++) {
            Control control = controls.get(i);
            if (control instanceof Control.Run(SimTime to)) {
                run = to.ticks();
                continue;
            }
            if (control.at().ticks() != run || i + 1 == controls.size() || !(controls.get(i + 1) instanceof Control.Run)) {
                throw new IllegalArgumentException("Run " + name + " gives '" + line(control) + "' otherwise than the"
                        + " laboratory does (at once, at its own tick)");
            }
            actions.add(action(control));
        }
        return new LabScript(setup, actions, new SimTime(end));
    }

    private static LabAction action(Control control) {
        SimTime at = control.at();
        return switch (control) {
            case Control.Crash crash -> new LabAction.Crash(at, crash.node());
            case Control.Recover recover -> new LabAction.Recover(at, recover.node());
            case Control.Partition partition -> new LabAction.Partition(at, partition.side());
            case Control.Heal _ -> new LabAction.Heal(at);
            case Control.Clock clock -> new LabAction.Clock(at, clock.node(), clock.rate());
            case Control.Input input -> switch (input.body()) {
                case ClientCommand(String command) -> new LabAction.Command(at, input.node(), command);
                case TransferLeadership(NodeId target) -> new LabAction.Transfer(at, input.node(), target);
                case AutoTransfer _ -> new LabAction.AutoTransfer(at, input.node());
                case AddServer(NodeId server) -> new LabAction.AddServer(at, input.node(), server);
                case RemoveServer(NodeId server) -> new LabAction.RemoveServer(at, input.node(), server);
                default -> throw new IllegalArgumentException("The laboratory has no control for " + line(control));
            };
            case Control.Run _ -> throw new IllegalStateException("A run is not an action");
        };
    }

    /** The laboratory's name for a run of {@code setup}: {@code lab-script} with the configuration's suffixes. */
    static String labName(LabSetup setup) {
        return RaftReport.name(LabCommands.SCENARIO, setup.config());
    }

    /** The SHA-256 of the trace a laboratory replay of {@link #labScript()} gives. */
    String labDigest(LabScript script) {
        LabSession session = LabSession.replay(script);
        return sha256(text(traceOf(name, session.cluster().network())));
    }
}
