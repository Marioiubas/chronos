package chronos.consensus;

import chronos.core.NodeId;
import java.util.Collection;
import java.util.Collections;
import java.util.Objects;
import java.util.SortedSet;
import java.util.TreeSet;

/**
 * The voting servers of a cluster configuration (ADR-0021; Ongaro 2014, chapter 4). Majorities
 * count members only: a vote, an acknowledgement, or a confirmation from any other server does
 * not count. Immutable; prints as {@code n1,n2,n3}, or {@code -} when empty.
 */
public record Membership(SortedSet<NodeId> members) {
    /** No members: a spare server's bootstrap membership. */
    public static final Membership EMPTY = new Membership(new TreeSet<>());

    public Membership {
        members = Collections.unmodifiableSortedSet(new TreeSet<>(Objects.requireNonNull(members, "members")));
    }

    /** A membership of these servers. */
    public static Membership of(Collection<NodeId> members) {
        return new Membership(new TreeSet<>(members));
    }

    public boolean contains(NodeId server) {
        return members.contains(server);
    }

    public int size() {
        return members.size();
    }

    public boolean isEmpty() {
        return members.isEmpty();
    }

    /** True when {@code servers} include more than half of the members; other servers do not count. */
    public boolean isMajority(Collection<NodeId> servers) {
        var counted = new TreeSet<NodeId>(servers);
        counted.retainAll(members);
        return counted.size() * 2 > members.size();
    }

    /** This membership with {@code server} added; it must not be a member yet. */
    public Membership with(NodeId server) {
        if (contains(server)) {
            throw new IllegalArgumentException(server + " is already a member of " + this);
        }
        var added = new TreeSet<>(members);
        added.add(server);
        return new Membership(added);
    }

    /** This membership without {@code server}; it must be a member. */
    public Membership without(NodeId server) {
        if (!contains(server)) {
            throw new IllegalArgumentException(server + " is not a member of " + this);
        }
        var removed = new TreeSet<>(members);
        removed.remove(server);
        return new Membership(removed);
    }

    /** True when exactly one server is in one membership and not the other. */
    public boolean differsByOne(Membership other) {
        var difference = new TreeSet<>(members);
        difference.addAll(other.members);
        var common = new TreeSet<>(members);
        common.retainAll(other.members);
        return difference.size() - common.size() == 1;
    }

    @Override
    public String toString() {
        return members.isEmpty() ? "-" : String.join(",", members.stream().map(NodeId::toString).toList());
    }
}
