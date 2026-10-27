package chronos.consensus;

import chronos.network.MessageBody;

/**
 * A request, handed to a server as scenario input, to change the membership: one server at a time
 * (ADR-0021) or, through joint consensus, to any new membership (ADR-0032). Only a leader with no
 * change in progress accepts it, and only if it changes the membership.
 */
public sealed interface MembershipChange extends MessageBody permits AddServer, RemoveServer, JointChange {
    /** Whether this change changes {@code membership}, a simple one: adding a non-member, removing a member, or another set. */
    boolean changes(Membership membership);

    /** The configuration a leader appends first for this change from {@code membership}, which it must change. */
    Membership applyTo(Membership membership);
}
