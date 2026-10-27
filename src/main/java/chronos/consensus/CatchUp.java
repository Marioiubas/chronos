package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.MessageBody;
import java.util.Objects;

/**
 * Catch {@code server} up ahead of any membership change (ADR-0032; Ongaro 2014, §4.2.1): a leader
 * replicates its log to the server as a non-voting learner, with no rounds and no deadline, until a
 * change makes it a member or the leader stops leading. A later {@link AddServer} or
 * {@link JointChange} keeps what the learner already holds.
 */
public record CatchUp(NodeId server) implements MessageBody {
    public CatchUp {
        Objects.requireNonNull(server, "server");
    }
}
