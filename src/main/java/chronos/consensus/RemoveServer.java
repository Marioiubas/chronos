package chronos.consensus;

import chronos.core.NodeId;
import java.util.Objects;

/** Remove {@code server} from the cluster, which may be the leader itself (ADR-0021; Ongaro 2014, §4.2.2). */
public record RemoveServer(NodeId server) implements MembershipChange {
    public RemoveServer {
        Objects.requireNonNull(server, "server");
    }

    @Override
    public boolean changes(Membership membership) {
        return membership.contains(server);
    }

    @Override
    public Membership applyTo(Membership membership) {
        return membership.without(server);
    }
}
