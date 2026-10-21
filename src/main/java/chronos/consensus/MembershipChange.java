package chronos.consensus;

import chronos.core.NodeId;
import chronos.network.MessageBody;

/**
 * A request, handed to a server as scenario input (ADR-0021), to add or remove one server. Only
 * a leader with no change in progress accepts it, and only if it changes the membership.
 */
public sealed interface MembershipChange extends MessageBody permits AddServer, RemoveServer {
    /** The server added or removed. */
    NodeId server();

    /** Whether this change changes {@code membership}: adding a non-member, or removing a member. */
    boolean changes(Membership membership);

    /** {@code membership} after this change, which must change it. */
    Membership applyTo(Membership membership);
}
