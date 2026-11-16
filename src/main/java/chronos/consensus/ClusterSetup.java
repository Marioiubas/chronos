package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.Link;
import chronos.network.NetworkConditions;
import chronos.network.Topology;
import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Objects;
import java.util.SortedMap;
import java.util.TreeMap;
import java.util.TreeSet;

/**
 * How a {@link RaftCluster} was built, as data (ADR-0039): its nodes and links, the configuration every server runs,
 * the network conditions (with the seed), each client's operations at the start and its policy, and the spares outside
 * the initial membership. Every other node is a server. {@link RaftCluster#of} builds the same cluster again;
 * {@link RaftCluster#setup()} gives it back. A cluster started from given logs has no setup: its initial state is not
 * data here.
 */
public record ClusterSetup(List<NodeId> nodes, List<Link> links, RaftConfig config, NetworkConditions conditions,
        SortedMap<NodeId, Client> clients, List<NodeId> spares) {
    /** A client's operations when the cluster was built, in order, and its policy. */
    public record Client(List<String> operations, ClientPolicy policy) {
        public Client {
            operations = List.copyOf(operations);
            Objects.requireNonNull(policy, "policy");
        }
    }

    public ClusterSetup {
        nodes = List.copyOf(nodes);
        links = List.copyOf(links);
        Objects.requireNonNull(config, "config");
        Objects.requireNonNull(conditions, "conditions");
        clients = Collections.unmodifiableSortedMap(new TreeMap<>(clients));
        spares = List.copyOf(new TreeSet<>(spares));
        if (!nodes.equals(List.copyOf(new TreeSet<>(nodes)))) {
            throw new IllegalArgumentException("Nodes are distinct and in order: " + nodes);
        }
        for (NodeId client : clients.keySet()) {
            if (!nodes.contains(client)) {
                throw new IllegalArgumentException("Client on unknown node " + client);
            }
        }
        for (NodeId spare : spares) {
            if (!nodes.contains(spare) || clients.containsKey(spare)) {
                throw new IllegalArgumentException("Spare " + spare + " is not a server");
            }
        }
    }

    /** The nodes linked as {@link #links()} says. */
    public Topology topology() {
        return Topology.of(nodes, links);
    }

    /** Every node that is not a client, spares included, in order. */
    public List<NodeId> servers() {
        var servers = new ArrayList<NodeId>();
        for (NodeId node : nodes) {
            if (!clients.containsKey(node)) {
                servers.add(node);
            }
        }
        return List.copyOf(servers);
    }
}
