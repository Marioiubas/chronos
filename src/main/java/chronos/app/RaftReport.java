package chronos.app;

import chronos.consensus.LogEntry;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftConfig;
import chronos.consensus.RaftInvariants;
import chronos.consensus.RaftNode;
import chronos.consensus.RaftState;
import chronos.core.NodeId;
import chronos.network.Mesh;
import chronos.network.SimulatedNetwork;
import chronos.network.TraceFormat;
import java.util.ArrayList;
import java.util.List;
import java.util.TreeMap;
import java.util.stream.Collectors;

/** Text shared by the Raft demos: the trace, one state line per node, and monitor results. */
final class RaftReport {
    private RaftReport() {}

    /**
     * The scenario name in a trace header: {@code -prevote} is appended when PreVote is on
     * (ADR-0012), then {@code -checkquorum} when CheckQuorum is on (ADR-0013), then
     * {@code -leasevote} when the vote lease is on (ADR-0021), then {@code -snapshotN} with a
     * snapshot threshold of N (ADR-0020), then {@code -chunkC} with snapshots in chunks of C records (ADR-0034),
     * then {@code -expiryT} with a session timeout of T (ADR-0023),
     * then {@code -maxsessionsN} with a bound of N open sessions (ADR-0030), then {@code -leaseB} with a
     * lease bound of B (ADR-0024), then {@code -batchreads} with read batching (ADR-0027), then {@code -anchor}
     * with AppendEntries anchored at the snapshot for a follower one reply behind (ADR-0034). These
     * suffixes name configuration flags and come after the scenario's own name, whose parameters (a
     * mode, a window) are part of the base.
     */
    static String name(String base, RaftConfig config) {
        return base + (config.preVote() ? "-prevote" : "") + (config.checkQuorum() ? "-checkquorum" : "")
                + (config.voteLease() ? "-leasevote" : "")
                + (config.snapshotThreshold() > 0 ? "-snapshot" + config.snapshotThreshold() : "")
                + (config.snapshotChunk() > 0 ? "-chunk" + config.snapshotChunk() : "")
                + (config.sessionTimeout() > 0 ? "-expiry" + config.sessionTimeout() : "")
                + (config.maxSessions() > 0 ? "-maxsessions" + config.maxSessions() : "")
                + (config.leaseBound() > 0 ? "-lease" + config.leaseBound() : "")
                + (config.batchReads() ? "-batchreads" : "") + (config.snapshotAnchor() ? "-anchor" : "")
                + (config.diskDelay() > 0 ? "-disk" + config.diskDelay() : "") + (config.persistLater() ? "-later" : "")
                + (config.tornWrites() ? "-torn" : "");
    }

    /**
     * {@link #name(String, RaftConfig)}, then {@code -regions-R-farF} when the mesh places its servers in regions R
     * with F ticks between two (ADR-0035), after every configuration suffix.
     */
    static String name(String base, RaftConfig config, Mesh mesh) {
        return name(base, config) + (mesh.isPlaced() ? "-regions-" + mesh.regions() + "-far" + mesh.far() : "");
    }

    /**
     * Header, every trace line, the footer, one line per node, and one line per violation. A
     * node line counts every command executed, its snapshot's included, and shows the snapshot
     * only when there is one; the log is the entries after it. It shows the node's membership
     * only when that differs from the initial one (ADR-0021).
     */
    static List<String> body(String scenario, RaftCluster cluster, long events) {
        SimulatedNetwork network = cluster.network();
        var lines = new ArrayList<String>();
        lines.add(TraceFormat.header(scenario, network.topology(), network.conditions()));
        network.trace().forEach(event -> lines.add(TraceFormat.line(event)));
        lines.add(TraceFormat.footer(network, "horizon", events));
        for (NodeId id : cluster.members()) {
            RaftNode node = cluster.node(id);
            RaftState state = node.state();
            lines.add("# node " + id + (network.isCrashed(id) ? " down" : " up") + " term=" + state.term()
                    + " role=" + state.role() + " commit=" + node.commitIndex()
                    + " applied=" + node.executedCount()
                    + node.snapshot().map(snapshot -> " snapshot=" + snapshot).orElse("")
                    + (node.membership().equals(cluster.bootstrap()) ? "" : " membership=" + node.membership())
                    + " log=" + entries(node.log()));
        }
        cluster.violations().forEach(violation -> lines.add("# violation " + violation));
        return lines;
    }

    /**
     * Each entry as {@code term:command}, e.g. {@code 1:noop,2:noop,2:b=2}, and a configuration
     * entry with its membership, e.g. {@code 2:config[n1,n2,n3,n4]}; {@code -} when empty.
     */
    static String entries(List<LogEntry> log) {
        if (log.isEmpty()) {
            return "-";
        }
        return log.stream().map(entry -> entry.term() + ":" + entry.command()
                + (entry.membership() == null ? "" : "[" + entry.membership() + "]")).collect(Collectors.joining(","));
    }

    /** {@code term1:n1,term2:n3}, or {@code none}. */
    static String leaders(RaftCluster cluster) {
        TreeMap<Long, NodeId> leaders = RaftInvariants.leaders(cluster.network().trace());
        if (leaders.isEmpty()) {
            return "none";
        }
        return leaders.entrySet().stream()
                .map(entry -> "term" + entry.getKey() + ":" + entry.getValue())
                .collect(Collectors.joining(","));
    }

    /** {@code invariants=ok}, or the number of violations. */
    static String invariants(RaftCluster cluster) {
        int count = cluster.violations().size();
        return "invariants=" + (count == 0 ? "ok" : count + "-violations");
    }
}
