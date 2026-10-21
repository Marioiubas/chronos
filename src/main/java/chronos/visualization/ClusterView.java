package chronos.visualization;

import chronos.consensus.LogEntry;
import chronos.consensus.RaftCluster;
import chronos.consensus.RaftMessage;
import chronos.consensus.RaftNode;
import chronos.consensus.RaftState;
import chronos.core.NodeId;
import chronos.core.SimTime;
import chronos.network.Message;
import chronos.network.SimulatedNetwork;
import chronos.network.Topology;
import chronos.network.TraceEvent;
import chronos.network.TraceFormat;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;
import java.util.Optional;
import java.util.TreeMap;

/**
 * An immutable snapshot of a Raft cluster for the laboratory (ADR-0010): nodes, the
 * partition, messages in flight, and the latest trace lines. It is rebuilt after every
 * change; the UI holds views, never simulation objects.
 */
public record ClusterView(SimTime now, List<NodeView> nodes, List<NodeId> partitionSide,
        List<MessageView> inFlight, List<String> recentEvents, Optional<NodeId> leader, boolean failed) {
    /** How many trace lines a view keeps. */
    public static final int RECENT_EVENTS = 200;

    public ClusterView {
        Objects.requireNonNull(now, "now");
        nodes = List.copyOf(nodes);
        partitionSide = List.copyOf(partitionSide);
        inFlight = List.copyOf(inFlight);
        recentEvents = List.copyOf(recentEvents);
        Objects.requireNonNull(leader, "leader");
    }

    /** The view of a cluster at its network's current tick. */
    public static ClusterView of(RaftCluster cluster) {
        SimulatedNetwork network = cluster.network();
        List<TraceEvent> trace = network.trace();
        var nodes = new ArrayList<NodeView>();
        for (NodeId id : cluster.members()) {
            nodes.add(nodeView(id, cluster.node(id), network.isCrashed(id)));
        }
        var recent = new ArrayList<String>();
        for (TraceEvent event : trace.subList(Math.max(0, trace.size() - RECENT_EVENTS), trace.size())) {
            recent.add(TraceFormat.line(event));
        }
        return new ClusterView(network.now(), nodes, partitionSide(trace),
                inFlight(trace, network.topology(), network.now()), recent, cluster.currentLeader(), network.failed());
    }

    /** The view of one member. */
    public NodeView node(NodeId id) {
        for (NodeView node : nodes) {
            if (node.id().equals(id)) {
                return node;
            }
        }
        throw new IllegalArgumentException("Unknown node " + id);
    }

    /** The side of the current partition, or empty when the network is whole. */
    static List<NodeId> partitionSide(List<TraceEvent> trace) {
        List<NodeId> side = List.of();
        for (TraceEvent event : trace) {
            switch (event) {
                case TraceEvent.Partitioned partitioned -> side = partitioned.side();
                case TraceEvent.Healed _ -> side = List.of();
                default -> { }
            }
        }
        return side;
    }

    private static NodeView nodeView(NodeId id, RaftNode node, boolean down) {
        RaftState state = node.state();
        NodeView.Status status = down ? NodeView.Status.DOWN : switch (state.role()) {
            case LEADER -> NodeView.Status.LEADER;
            case CANDIDATE -> NodeView.Status.CANDIDATE;
            case PRE_CANDIDATE -> NodeView.Status.PRE_CANDIDATE;
            case FOLLOWER -> NodeView.Status.FOLLOWER;
        };
        List<LogEntry> log = node.log();
        long commit = node.commitIndex();
        long first = node.snapshotIndex() + 1;
        var entries = new ArrayList<EntryView>();
        for (int i = 0; i < log.size(); i++) {
            entries.add(new EntryView(first + i, log.get(i).term(), log.get(i).command(), first + i <= commit));
        }
        return new NodeView(id, status, state.term(), state.votedFor(), state.leader(), entries, commit,
                Math.toIntExact(node.executedCount()), node.snapshotIndex());
    }

    /** Sent messages not yet delivered or dropped, in message-id order. */
    private static List<MessageView> inFlight(List<TraceEvent> trace, Topology topology, SimTime now) {
        var pending = new TreeMap<Long, Message>();
        for (TraceEvent event : trace) {
            switch (event) {
                case TraceEvent.Sent sent -> pending.put(sent.message().id(), sent.message());
                case TraceEvent.Delivered delivered -> pending.remove(delivered.message().id());
                case TraceEvent.Dropped dropped -> pending.remove(dropped.message().id());
                default -> { }
            }
        }
        var views = new ArrayList<MessageView>();
        for (Message message : pending.values()) {
            long latency = topology.latency(message.source(), message.destination()).orElse(1);
            double progress = Math.min(1.0, (double) (now.ticks() - message.sentAt().ticks()) / latency);
            views.add(new MessageView(message.id(), message.source(), message.destination(), kind(message),
                    message.sentAt(), progress));
        }
        return views;
    }

    /** The body's type, with the entry count for AppendEntries that carry entries. */
    private static String kind(Message message) {
        if (message.body() instanceof RaftMessage.AppendEntries append && !append.entries().isEmpty()) {
            return "AppendEntries+" + append.entries().size();
        }
        return message.body().getClass().getSimpleName();
    }
}
