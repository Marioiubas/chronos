package chronos.network;

import chronos.core.NodeId;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

/**
 * The latency of every link of a full mesh (ADR-0035). Without regions every link takes {@code latency} ticks, as
 * {@link Topology#fullMesh} builds it (ADR-0006, ADR-0017). With regions, nodes sit in regions named by lowercase
 * letters: the first {@code regions.length()} nodes in the regions their letters name, in node order, and each
 * later node in the region of one of the first {@code cycle} nodes, in turn (the k-th node after the named ones, k
 * from 1, with node ((k - 1) mod cycle) + 1). Two nodes in one region are {@code latency} ticks apart, two in
 * different regions {@code far} ticks, in both directions. A region has no shape: every two regions are equally far
 * apart, and {@code far} is at least {@code latency}, so no detour through a third node is ever shorter than a link.
 * Without regions {@code far} equals {@code latency}.
 */
public record Mesh(long latency, String regions, long far) {
    public Mesh {
        Objects.requireNonNull(regions, "regions");
        if (latency < 1) {
            throw new IllegalArgumentException("Link latency must be at least one tick");
        }
        if (!regions.matches("[a-z]*")) {
            throw new IllegalArgumentException("Regions are lowercase letters, one per node, not " + regions);
        }
        if (regions.isEmpty() && far != latency) {
            throw new IllegalArgumentException("Without regions every link takes the latency");
        }
        if (far < latency) {
            throw new IllegalArgumentException("A link between regions takes at least the latency within one, "
                    + latency + " ticks, not " + far);
        }
    }

    /** Every link takes {@code latency} ticks, as before ADR-0035. */
    public static Mesh uniform(long latency) {
        return new Mesh(latency, "", latency);
    }

    /** Nodes in {@code regions}, {@code latency} ticks apart within a region and {@code far} between two. */
    public static Mesh placed(long latency, String regions, long far) {
        if (regions.isEmpty()) {
            throw new IllegalArgumentException("Name the region of each node, for example abbaa");
        }
        return new Mesh(latency, regions, far);
    }

    /** True when the mesh places its nodes in regions. */
    public boolean isPlaced() {
        return !regions.isEmpty();
    }

    /** The region of node {@code number} (from 1) among nodes whose later ones follow the first {@code cycle}. */
    public char regionOf(int number, int cycle) {
        if (!isPlaced()) {
            throw new IllegalStateException("A mesh without regions places nobody");
        }
        if (number < 1 || cycle < 1 || cycle > regions.length()) {
            throw new IllegalArgumentException("No node " + number + " following the first " + cycle + " of "
                    + regions);
        }
        int named = regions.length();
        return number <= named ? regions.charAt(number - 1) : regions.charAt((number - named - 1) % cycle);
    }

    /** The latency from node {@code from} to node {@code to}, distinct, both numbered from 1. */
    public long latency(int from, int to, int cycle) {
        if (from == to) {
            throw new IllegalArgumentException("A link joins two different nodes");
        }
        return !isPlaced() || regionOf(from, cycle) == regionOf(to, cycle) ? latency : far;
    }

    /**
     * Nodes n1 to n{@code nodes}, every two linked both ways, with this mesh's latencies; nodes after the named ones
     * follow the first {@code cycle}. Without regions it is exactly {@link Topology#fullMesh}.
     */
    public Topology topology(int nodes, int cycle) {
        if (!isPlaced()) {
            return Topology.fullMesh(nodes, latency);
        }
        if (nodes < regions.length()) {
            throw new IllegalArgumentException("The mesh places " + regions.length() + " nodes, more than " + nodes);
        }
        var ids = new ArrayList<NodeId>();
        for (int number = 1; number <= nodes; number++) {
            ids.add(new NodeId(number));
        }
        var links = new ArrayList<Link>();
        for (int from = 1; from <= nodes; from++) {
            for (int to = 1; to <= nodes; to++) {
                if (from != to) {
                    links.add(new Link(new NodeId(from), new NodeId(to), latency(from, to, cycle)));
                }
            }
        }
        return Topology.of(List.copyOf(ids), links);
    }
}
