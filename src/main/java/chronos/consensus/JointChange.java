package chronos.consensus;

import java.util.Objects;

/**
 * Change the membership to {@code target} in one step, through joint consensus (ADR-0032; Ongaro
 * 2014, §4.3): the leader first catches up every new server, then appends C_old,new, whose
 * decisions need a majority of the old members and a majority of the new ones, and once that
 * commits, C_new. Any number of servers may be added and removed, the leader among them.
 */
public record JointChange(Membership target) implements MembershipChange {
    public JointChange {
        Objects.requireNonNull(target, "target");
        if (target.isJoint() || target.isEmpty()) {
            throw new IllegalArgumentException("A joint change moves to a non-empty simple membership, not " + target);
        }
    }

    @Override
    public boolean changes(Membership membership) {
        return !membership.incoming().equals(target.incoming());
    }

    @Override
    public Membership applyTo(Membership membership) {
        return membership.jointWith(target);
    }
}
