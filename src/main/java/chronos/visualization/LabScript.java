package chronos.visualization;

import chronos.consensus.RaftConfig;
import chronos.consensus.ReadMode;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.NetworkConditions;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.TreeMap;

/**
 * The complete input of a lab run (ADR-0010): the setup, the actions in tick order,
 * and the tick the run ends at. {@link #format()} and {@link #parse(String)} use the
 * line-based {@value #SCHEMA} format, for example:
 *
 * <pre>
 * # chronos-lab/1 nodes=5 latency=2 timeout=20-40 heartbeat=8 seed=0 jitter=0 loss=0
 * t=50 partition n1,n2
 * t=120 heal
 * t=150 transfer n3 n4
 * t=200 end
 * </pre>
 *
 * <p>Actions: {@code crash NODE}, {@code recover NODE}, {@code partition NODES},
 * {@code heal}, {@code command NODE TEXT}, since ADR-0019 {@code transfer NODE TARGET} (since ADR-0033
 * also {@code transfer NODE auto}, a target the leader chooses), since
 * ADR-0024 {@code clock NODE RATE}, a server's clock rate in parts per thousand, and since ADR-0026
 * {@code add NODE SERVER} and {@code remove NODE SERVER}, a membership change handed to NODE.
 *
 * <p>The header may end with {@code prevote=on} (ADR-0012), {@code checkquorum=on}
 * (ADR-0013), {@code leasevote=on} (ADR-0021), {@code snapshot=N}, a snapshot threshold
 * (ADR-0020), {@code expiry=T}, a session timeout (ADR-0023), {@code lease=B}, a lease bound
 * (ADR-0024), and {@code batchreads=on} (ADR-0027); without them the options are off
 * and the threshold and timeout are 0, so scripts written
 * before any of them keep their meaning and their exact text. Since ADR-0022 it may also end
 * with {@code clients=N}, and then {@code reads=MODE} and {@code window=W}: client nodes after
 * the servers, which a {@code command} action hands operations, {@code ?key} to read. A script's
 * smallest cluster counts its servers only. Since ADR-0026 the header may end with {@code spares=N}:
 * servers after the members and before the clients, outside the initial membership. Since ADR-0028
 * {@code fifo=on}, after the window, gives the clients FIFO order; it needs clients. Since ADR-0029
 * {@code drift=D}, after {@code loss=}, gives every server a clock drawn from 1000 ± D per thousand;
 * without it the clocks are exact. Since ADR-0030 {@code maxsessions=N}, after {@code expiry=T}, bounds
 * the open registered sessions; it needs clients and a session timeout. Since ADR-0034 {@code bandwidth=B},
 * after the drift, limits every link to B records per tick; {@code chunk=C}, after the threshold, sends
 * snapshots in chunks of C records; and {@code anchor=on}, after {@code batchreads}, anchors AppendEntries at the
 * snapshot for a follower one reply behind. Since ADR-0035 {@code regions=LETTERS far=TICKS}, together, after the
 * bandwidth (after the drift without one), places the servers (the members, then the spares) in regions,
 * {@code latency} ticks apart within one and {@code far} between two; each client sits with the member it reads at
 * in follower and serializable modes. Since ADR-0036 {@code seen=on}, after {@code fifo}, has the clients track the
 * highest index they have seen and send it with every request; it needs clients. Since ADR-0038 {@code disk=D}, after
 * {@code anchor}, gives every server a disk that takes D ticks to sync, and then {@code persist=later} has the servers
 * answer before they persist and {@code torn=on} has a crash keep a prefix of the unsynced writes; either named
 * without a disk is refused.
 */
public record LabScript(LabSetup setup, List<LabAction> actions, SimTime end) {
    public static final String SCHEMA = "chronos-lab/1";
    private static final List<String> HEADER_KEYS =
            List.of("nodes", "latency", "timeout", "heartbeat", "seed", "jitter", "loss");
    /** The optional header fields, each {@code on} or {@code off} (the default). */
    private static final String PREVOTE = "prevote";
    private static final String CHECKQUORUM = "checkquorum";
    private static final String LEASEVOTE = "leasevote";
    /** The optional snapshot threshold, a number of entries; 0 (the default) never compacts. */
    private static final String SNAPSHOT = "snapshot";
    /** The optional session timeout in ticks (ADR-0023); 0 (the default) never expires a session. */
    private static final String EXPIRY = "expiry";
    /** The optional bound on open registered sessions (ADR-0030); 0 (the default) sets none. Needs clients and a timeout. */
    private static final String MAX_SESSIONS = "maxsessions";
    /** The optional lease bound in parts per thousand (ADR-0024); 0 (the default) means no lease. */
    private static final String LEASE = "lease";
    /** The optional read batching (ADR-0027), {@code on} or {@code off} (the default). */
    private static final String BATCHREADS = "batchreads";
    /** The optional clients (ADR-0022): how many, their read mode, and their window. */
    private static final String CLIENTS = "clients";
    private static final String READS = "reads";
    private static final String WINDOW = "window";
    /** Whether the clients keep FIFO order (ADR-0028), {@code on} or {@code off} (the default). */
    private static final String FIFO = "fifo";
    /** Whether the clients track what they have seen (ADR-0036), {@code on} or {@code off} (the default). */
    private static final String SEEN = "seen";
    /** The optional spare servers (ADR-0026); 0 (the default) has none. */
    private static final String SPARES = "spares";
    /** The optional clock drift of every server in parts per thousand (ADR-0029); 0 (the default) has none. */
    private static final String DRIFT = "drift";
    /** The target word of {@code transfer NODE auto} (ADR-0033): the leader chooses. */
    private static final String AUTO = "auto";
    /** ADR-0034: the optional bandwidth of every link in records per tick; 0 (the default) sets no limit. */
    private static final String BANDWIDTH = "bandwidth";
    /** ADR-0034: the optional snapshot chunk in records; 0 (the default) sends snapshots whole. */
    private static final String CHUNK = "chunk";
    /** ADR-0034: AppendEntries anchored at the snapshot for a follower one reply behind, {@code on} or {@code off}. */
    private static final String ANCHOR = "anchor";
    /** ADR-0035: the optional regions of the servers and the latency between two; none by default. */
    private static final String REGIONS = "regions";
    private static final String FAR = "far";
    /** ADR-0038: the optional disk delay in ticks, 0 (the default) for none; the rule, and torn writes. */
    private static final String DISK = "disk";
    private static final String PERSIST = "persist";
    private static final String TORN = "torn";
    private static final List<String> OPTIONAL_KEYS = List.of(DRIFT, BANDWIDTH, REGIONS, FAR, PREVOTE, CHECKQUORUM,
            LEASEVOTE, SNAPSHOT, CHUNK, EXPIRY, MAX_SESSIONS, LEASE, BATCHREADS, ANCHOR, DISK, PERSIST, TORN, CLIENTS,
            READS, WINDOW, FIFO, SEEN, SPARES);

    public LabScript {
        Objects.requireNonNull(setup, "setup");
        Objects.requireNonNull(end, "end");
        actions = List.copyOf(actions);
        SimTime previous = SimTime.ZERO;
        for (LabAction action : actions) {
            if (action.at().compareTo(previous) < 0) {
                throw new IllegalArgumentException("Actions must be in tick order: " + action.line());
            }
            previous = action.at();
            for (NodeId node : nodesOf(action)) {
                if (node.number() > setup.nodes() + setup.spares() + setup.clients()) {
                    throw new IllegalArgumentException("Unknown node " + node + " in: " + action.line());
                }
            }
        }
        if (end.compareTo(previous) < 0) {
            throw new IllegalArgumentException("The end tick " + end.ticks() + " precedes the last action");
        }
    }

    /** The fewest servers these actions can run on: the highest server they name, and at least one. */
    public int minimumNodes() {
        int highest = 1;
        for (LabAction action : actions) {
            for (NodeId node : nodesOf(action)) {
                if (node.number() <= setup.nodes()) {
                    highest = Math.max(highest, node.number());
                }
            }
        }
        return highest;
    }

    /** The script as text: header, one line per action, and the end line, each ending in a newline. */
    public String format() {
        var text = new StringBuilder(header(setup)).append('\n');
        for (LabAction action : actions) {
            text.append(action.line()).append('\n');
        }
        return text.append("t=").append(end.ticks()).append(" end\n").toString();
    }

    /**
     * Reads a script. Blank lines and {@code #} comment lines after the header are
     * ignored; every other problem is reported with its line number.
     */
    public static LabScript parse(String text) {
        List<String> lines = text.replace("\r\n", "\n").lines().toList();
        LabSetup setup = null;
        var actions = new ArrayList<LabAction>();
        SimTime end = null;
        for (int i = 0; i < lines.size(); i++) {
            String line = lines.get(i);
            int number = i + 1;
            try {
                if (setup == null) {
                    if (!line.isBlank()) {
                        setup = parseHeader(line);
                    }
                } else if (!line.isBlank() && !line.startsWith("#")) {
                    if (end != null) {
                        throw new IllegalArgumentException("Nothing may follow the end line");
                    }
                    String[] parts = line.split(" ", 2);
                    SimTime at = parseTick(parts[0]);
                    String rest = parts.length == 2 ? parts[1] : "";
                    if (rest.equals("end")) {
                        end = at;
                    } else {
                        actions.add(parseAction(at, rest));
                    }
                }
            } catch (IllegalArgumentException invalid) {
                throw new IllegalArgumentException("Line " + number + ": " + invalid.getMessage(), invalid);
            }
        }
        if (setup == null) {
            throw new IllegalArgumentException("Missing the " + SCHEMA + " header");
        }
        if (end == null) {
            throw new IllegalArgumentException("Missing the end line, for example t=200 end");
        }
        return new LabScript(setup, actions, end);
    }

    /** The header line of a script with {@code setup}, as {@link #format()} writes it; a run file reuses it (ADR-0039). */
    public static String header(LabSetup setup) {
        RaftConfig config = setup.config();
        NetworkConditions conditions = setup.conditions();
        return "# " + SCHEMA + " nodes=" + setup.nodes() + " latency=" + setup.latency()
                + " timeout=" + config.electionTimeoutMin() + "-" + config.electionTimeoutMax()
                + " heartbeat=" + config.heartbeatInterval() + " seed=" + conditions.seed()
                + " jitter=" + conditions.maxJitterTicks() + " loss=" + conditions.lossPerMille()
                + (conditions.maxDriftPerMille() > 0 ? " " + DRIFT + "=" + conditions.maxDriftPerMille() : "")
                + (conditions.bandwidth() > 0 ? " " + BANDWIDTH + "=" + conditions.bandwidth() : "")
                + (setup.mesh().isPlaced() ? " " + REGIONS + "=" + setup.regions() + " " + FAR + "=" + setup.far() : "")
                + (config.preVote() ? " " + PREVOTE + "=on" : "")
                + (config.checkQuorum() ? " " + CHECKQUORUM + "=on" : "")
                + (config.voteLease() ? " " + LEASEVOTE + "=on" : "")
                + (config.snapshotThreshold() > 0 ? " " + SNAPSHOT + "=" + config.snapshotThreshold() : "")
                + (config.snapshotChunk() > 0 ? " " + CHUNK + "=" + config.snapshotChunk() : "")
                + (config.sessionTimeout() > 0 ? " " + EXPIRY + "=" + config.sessionTimeout() : "")
                + (config.maxSessions() > 0 ? " " + MAX_SESSIONS + "=" + config.maxSessions() : "")
                + (config.leaseBound() > 0 ? " " + LEASE + "=" + config.leaseBound() : "")
                + (config.batchReads() ? " " + BATCHREADS + "=on" : "")
                + (config.snapshotAnchor() ? " " + ANCHOR + "=on" : "")
                + (config.diskDelay() > 0 ? " " + DISK + "=" + config.diskDelay() : "")
                + (config.persistLater() ? " " + PERSIST + "=later" : "")
                + (config.tornWrites() ? " " + TORN + "=on" : "")
                + (setup.clients() > 0 ? " " + CLIENTS + "=" + setup.clients() : "")
                + (setup.reads() != ReadMode.READ_INDEX ? " " + READS + "=" + setup.reads().label() : "")
                + (setup.window() > 1 ? " " + WINDOW + "=" + setup.window() : "")
                + (setup.fifo() ? " " + FIFO + "=on" : "")
                + (setup.seen() ? " " + SEEN + "=on" : "")
                + (setup.spares() > 0 ? " " + SPARES + "=" + setup.spares() : "");
    }

    /** Reads a header line as {@link #parse} does, refusing what it refuses; a run file reuses it (ADR-0039). */
    public static LabSetup parseHeader(String line) {
        String[] tokens = line.split(" ");
        if (tokens.length < 2 || !tokens[0].equals("#") || !tokens[1].equals(SCHEMA)) {
            throw new IllegalArgumentException("Expected a header starting with # " + SCHEMA);
        }
        var values = new TreeMap<String, String>();
        for (int i = 2; i < tokens.length; i++) {
            String[] pair = tokens[i].split("=", 2);
            boolean known = pair.length == 2 && (HEADER_KEYS.contains(pair[0]) || OPTIONAL_KEYS.contains(pair[0]));
            if (!known || values.put(pair[0], pair[1]) != null) {
                throw new IllegalArgumentException("Unexpected or repeated header field " + tokens[i]);
            }
        }
        boolean preVote = isOn(PREVOTE, values.remove(PREVOTE));
        boolean checkQuorum = isOn(CHECKQUORUM, values.remove(CHECKQUORUM));
        boolean voteLease = isOn(LEASEVOTE, values.remove(LEASEVOTE));
        String snapshot = values.remove(SNAPSHOT);
        String expiry = values.remove(EXPIRY);
        String maxSessions = values.remove(MAX_SESSIONS);
        String lease = values.remove(LEASE);
        boolean batchReads = isOn(BATCHREADS, values.remove(BATCHREADS));
        String clients = values.remove(CLIENTS);
        String reads = values.remove(READS);
        String window = values.remove(WINDOW);
        boolean fifo = isOn(FIFO, values.remove(FIFO));
        boolean seen = isOn(SEEN, values.remove(SEEN));
        String spares = values.remove(SPARES);
        String drift = values.remove(DRIFT);
        String bandwidth = values.remove(BANDWIDTH);
        String chunk = values.remove(CHUNK);
        boolean anchor = isOn(ANCHOR, values.remove(ANCHOR));
        String disk = values.remove(DISK);
        String persist = values.remove(PERSIST);
        String tears = values.remove(TORN);
        boolean torn = isOn(TORN, tears);
        boolean later = switch (persist == null ? "first" : persist) {
            case "first" -> false;
            case "later" -> true;
            default -> throw new IllegalArgumentException("Expected persist=first or persist=later but got " + persist);
        };
        if ((persist != null || tears != null) && (disk == null || Integer.parseInt(disk) == 0)) {
            // ADR-0038: as in cluster lines and on the command line, the rule and the tears need a disk.
            throw new IllegalArgumentException("persist= and torn= follow disk=TICKS of at least 1 (ADR-0038)");
        }
        String regions = values.remove(REGIONS);
        String far = values.remove(FAR);
        if ((regions == null) != (far == null) || (regions != null && regions.isEmpty())) {
            throw new IllegalArgumentException("Expected regions=LETTERS and far=TICKS together");
        }
        if (values.size() != HEADER_KEYS.size()) {
            throw new IllegalArgumentException("The header needs " + String.join(", ", HEADER_KEYS));
        }
        String[] timeout = values.get("timeout").split("-", 2);
        if (timeout.length != 2) {
            throw new IllegalArgumentException("Expected timeout=MIN-MAX");
        }
        var config = new RaftConfig(Long.parseLong(timeout[0]), Long.parseLong(timeout[1]),
                Long.parseLong(values.get("heartbeat"))).withPreVote(preVote).withCheckQuorum(checkQuorum)
                .withVoteLease(voteLease).withSnapshotThreshold(snapshot == null ? 0 : Integer.parseInt(snapshot))
                .withSessionTimeout(expiry == null ? 0 : Long.parseLong(expiry))
                .withMaxSessions(maxSessions == null ? 0 : Integer.parseInt(maxSessions))
                .withLeaseBound(lease == null ? 0 : Integer.parseInt(lease)).withBatchReads(batchReads)
                .withSnapshotChunk(chunk == null ? 0 : Integer.parseInt(chunk)).withSnapshotAnchor(anchor)
                .withDiskDelay(disk == null ? 0 : Integer.parseInt(disk)).withPersistLater(later).withTornWrites(torn);
        var conditions = new NetworkConditions(Long.parseLong(values.get("seed")),
                Long.parseLong(values.get("jitter")), Integer.parseInt(values.get("loss")),
                drift == null ? 0 : Integer.parseInt(drift), bandwidth == null ? 0 : Integer.parseInt(bandwidth));
        long latency = Long.parseLong(values.get("latency"));
        return new LabSetup(Integer.parseInt(values.get("nodes")), latency,
                config, conditions, clients == null ? 0 : Integer.parseInt(clients),
                reads == null ? ReadMode.READ_INDEX : ReadMode.parse(reads), window == null ? 1 : Integer.parseInt(window),
                spares == null ? 0 : Integer.parseInt(spares), fifo, regions == null ? "" : regions,
                far == null ? latency : Long.parseLong(far), seen);
    }

    /** An optional field's value: missing or {@code off} is false, {@code on} is true. */
    private static boolean isOn(String key, String value) {
        return switch (value == null ? "off" : value) {
            case "on" -> true;
            case "off" -> false;
            default -> throw new IllegalArgumentException("Expected " + key + "=on or " + key + "=off but got " + value);
        };
    }

    private static SimTime parseTick(String token) {
        if (!token.startsWith("t=")) {
            throw new IllegalArgumentException("Expected t=TICK but got " + token);
        }
        return new SimTime(Long.parseLong(token.substring(2)));
    }

    private static LabAction parseAction(SimTime at, String rest) {
        String[] words = rest.split(" ", 2);
        String argument = words.length == 2 ? words[1] : "";
        return switch (words[0]) {
            case "crash" -> new LabAction.Crash(at, parseNode(argument));
            case "recover" -> new LabAction.Recover(at, parseNode(argument));
            case "heal" -> {
                if (!argument.isEmpty()) {
                    throw new IllegalArgumentException("heal takes no argument");
                }
                yield new LabAction.Heal(at);
            }
            case "partition" -> {
                var side = new ArrayList<NodeId>();
                for (String node : argument.split(",", -1)) {
                    side.add(parseNode(node));
                }
                yield new LabAction.Partition(at, side);
            }
            case "command" -> {
                String[] target = argument.split(" ", 2);
                if (target.length != 2) {
                    throw new IllegalArgumentException("Expected command NODE TEXT");
                }
                yield new LabAction.Command(at, parseNode(target[0]), target[1]);
            }
            case "transfer" -> {
                String[] pair = argument.split(" ", -1);
                if (pair.length != 2) {
                    throw new IllegalArgumentException("Expected transfer NODE TARGET");
                }
                yield pair[1].equals(AUTO) ? new LabAction.AutoTransfer(at, parseNode(pair[0]))
                        : new LabAction.Transfer(at, parseNode(pair[0]), parseNode(pair[1]));
            }
            case "add", "remove" -> {
                String[] pair = argument.split(" ", -1);
                if (pair.length != 2) {
                    throw new IllegalArgumentException("Expected " + words[0] + " NODE SERVER");
                }
                yield words[0].equals("add") ? new LabAction.AddServer(at, parseNode(pair[0]), parseNode(pair[1]))
                        : new LabAction.RemoveServer(at, parseNode(pair[0]), parseNode(pair[1]));
            }
            case "clock" -> {
                String[] pair = argument.split(" ", -1);
                if (pair.length != 2) {
                    throw new IllegalArgumentException("Expected clock NODE RATE");
                }
                yield new LabAction.Clock(at, parseNode(pair[0]), Integer.parseInt(pair[1]));
            }
            default -> throw new IllegalArgumentException("Unknown action " + words[0]);
        };
    }

    private static NodeId parseNode(String token) {
        if (!token.matches("n[1-9][0-9]*")) {
            throw new IllegalArgumentException("Expected a node like n3 but got '" + token + "'");
        }
        return new NodeId(Integer.parseInt(token.substring(1)));
    }

    private static List<NodeId> nodesOf(LabAction action) {
        return switch (action) {
            case LabAction.Crash crash -> List.of(crash.node());
            case LabAction.Recover recover -> List.of(recover.node());
            case LabAction.Partition partition -> partition.side();
            case LabAction.Heal _ -> List.of();
            case LabAction.Command command -> List.of(command.node());
            case LabAction.Transfer transfer -> List.of(transfer.node(), transfer.target());
            case LabAction.AutoTransfer transfer -> List.of(transfer.node());
            case LabAction.AddServer add -> List.of(add.node(), add.server());
            case LabAction.RemoveServer remove -> List.of(remove.node(), remove.server());
            case LabAction.Clock clock -> List.of(clock.node());
        };
    }
}
