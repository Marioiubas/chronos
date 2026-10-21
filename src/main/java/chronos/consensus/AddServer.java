package chronos.consensus;

import chronos.core.NodeId;
import java.util.Objects;

/** Add {@code server} to the cluster, after catching it up as a non-voting learner (ADR-0021; Ongaro 2014, §4.2.1). */
public record AddServer(NodeId server) implements MembershipChange {
    public AddServer {
        Objects.requireNonNull(server, "server");
    }

    @Override
    public boolean changes(Membership membership) {
        return !membership.contains(server);
    }

    @Override
    public Membership applyTo(Membership membership) {
        return membership.with(server);
    }
}
