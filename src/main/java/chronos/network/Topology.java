package chronos.network;

import chronos.core.NodeId;
import java.util.ArrayList;
import java.util.Collection;
import java.util.List;
import java.util.Objects;
import java.util.OptionalLong;
import java.util.TreeMap;

/**
 * Immutable fixed membership plus directed links with fixed latencies. Every list
 * it returns is in ascending {@link NodeId} order, so iteration never depends on
 * hashing. A class rather than a record because it keeps a private lookup index.
 */
public final class Topology {
    private final TreeMap<NodeId, TreeMap<NodeId, Long>> latencies;
    private final List<NodeId> nodes;
    private final List<Link> links;

    private Topology(TreeMap<NodeId, TreeMap<NodeId, Long>> latencies) {
        this.latencies = latencies;
        this.nodes = List.copyOf(latencies.keySet());
        var sortedLinks = new ArrayList<Link>();
        latencies.forEach((from, outgoing) ->
                outgoing.forEach((to, latency) -> sortedLinks.add(new Link(from, to, latency))));
        this.links = List.copyOf(sortedLinks);
    }

    /** Copies the inputs; rejects no nodes, duplicate nodes/links, and unknown link endpoints. */
    public static Topology of(Collection<NodeId> nodes, Collection<Link> links) {
        Objects.requireNonNull(nodes, "nodes");
        Objects.requireNonNull(links, "links");
        var latencies = new TreeMap<NodeId, TreeMap<NodeId, Long>>();
        for (NodeId node : nodes) {
            Objects.requireNonNull(node, "node");
            if (latencies.putIfAbsent(node, new TreeMap<>()) != null) {
                throw new IllegalArgumentException("Duplicate node " + node);
            }
        }
        if (latencies.isEmpty()) {
            throw new IllegalArgumentException("A topology needs at least one node");
        }
        for (Link link : links) {
            Objects.requireNonNull(link, "link");
            TreeMap<NodeId, Long> outgoing = latencies.get(link.from());
            if (outgoing == null || !latencies.containsKey(link.to())) {
                throw new IllegalArgumentException("Link endpoint is not a topology node: " + link);
            }
            if (outgoing.putIfAbsent(link.to(), link.latencyTicks()) != null) {
                throw new IllegalArgumentException("Duplicate link " + link.from() + "->" + link.to());
            }
        }
        return new Topology(latencies);
    }

    /** Nodes n1..nN with a link of the same latency for every ordered pair of distinct nodes. */
    public static Topology fullMesh(int nodeCount, long latencyTicks) {
        if (nodeCount < 1) {
            throw new IllegalArgumentException("A topology needs at least one node");
        }
        var nodes = new ArrayList<NodeId>();
        for (int number = 1; number <= nodeCount; number++) {
            nodes.add(new NodeId(number));
        }
        var links = new ArrayList<Link>();
        for (NodeId from : nodes) {
            for (NodeId to : nodes) {
                if (!from.equals(to)) {
                    links.add(new Link(from, to, latencyTicks));
                }
            }
        }
        return of(nodes, links);
    }

    public List<NodeId> nodes() {
        return nodes;
    }

    /** All links ordered by source, then destination. */
    public List<Link> links() {
        return links;
    }

    public boolean contains(NodeId node) {
        return latencies.containsKey(Objects.requireNonNull(node, "node"));
    }

    /** Destinations of the node's outgoing links, ascending. */
    public List<NodeId> neighbors(NodeId node) {
        return List.copyOf(outgoing(node).keySet());
    }

    /** Latency of the directed link, or empty when the two known nodes are not linked. */
    public OptionalLong latency(NodeId from, NodeId to) {
        TreeMap<NodeId, Long> outgoing = outgoing(from);
        if (!contains(to)) {
            throw new IllegalArgumentException("Unknown node " + to);
        }
        Long latency = outgoing.get(to);
        return latency == null ? OptionalLong.empty() : OptionalLong.of(latency);
    }

    private TreeMap<NodeId, Long> outgoing(NodeId node) {
        TreeMap<NodeId, Long> outgoing = latencies.get(Objects.requireNonNull(node, "node"));
        if (outgoing == null) {
            throw new IllegalArgumentException("Unknown node " + node);
        }
        return outgoing;
    }
}
