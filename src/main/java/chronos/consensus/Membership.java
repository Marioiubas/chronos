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
 *
 * <p>A simple configuration has one set of members, {@code incoming}, and no {@code outgoing}
 * ones. During joint consensus (ADR-0032; Ongaro 2014, §4.3) a configuration C_old,new has two:
 * {@code outgoing} is C_old and {@code incoming} is C_new. Its members are both, and a majority is
 * a majority of each. It prints as {@code n1,n2,n3->n1,n4,n5}, the outgoing members first.
 */
public record Membership(SortedSet<NodeId> incoming, SortedSet<NodeId> outgoing) {
    /** No members: a spare server's bootstrap membership. */
    public static final Membership EMPTY = new Membership(new TreeSet<>());

    public Membership {
        incoming = Collections.unmodifiableSortedSet(new TreeSet<>(Objects.requireNonNull(incoming, "incoming")));
        outgoing = Collections.unmodifiableSortedSet(new TreeSet<>(Objects.requireNonNull(outgoing, "outgoing")));
        if (!outgoing.isEmpty() && (incoming.isEmpty() || incoming.equals(outgoing))) {
            throw new IllegalArgumentException("A joint configuration moves from " + outgoing + " to another non-empty"
                    + " set, not " + incoming);
        }
    }

    /** A simple configuration of these members. */
    public Membership(SortedSet<NodeId> members) {
        this(members, new TreeSet<>());
    }

    /** A membership of these servers. */
    public static Membership of(Collection<NodeId> members) {
        return new Membership(new TreeSet<>(members));
    }

    /** Every member: the incoming ones, and during joint consensus the outgoing ones too. */
    public SortedSet<NodeId> members() {
        var all = new TreeSet<>(incoming);
        all.addAll(outgoing);
        return Collections.unmodifiableSortedSet(all);
    }

    /** Whether this is a joint configuration, C_old,new (ADR-0032). */
    public boolean isJoint() {
        return !outgoing.isEmpty();
    }

    public boolean contains(NodeId server) {
        return incoming.contains(server) || outgoing.contains(server);
    }

    /** How many members, counted once each. */
    public int size() {
        return members().size();
    }

    public boolean isEmpty() {
        return incoming.isEmpty();
    }

    /**
     * True when {@code servers} include more than half of the incoming members and, during joint
     * consensus, more than half of the outgoing ones too (§4.3); other servers do not count.
     */
    public boolean isMajority(Collection<NodeId> servers) {
        return majorityOf(incoming, servers) && (outgoing.isEmpty() || majorityOf(outgoing, servers));
    }

    private static boolean majorityOf(SortedSet<NodeId> members, Collection<NodeId> servers) {
        var counted = new TreeSet<NodeId>(servers);
        counted.retainAll(members);
        return counted.size() * 2 > members.size();
    }

    /** This simple membership with {@code server} added; it must not be a member yet. */
    public Membership with(NodeId server) {
        requireSimple();
        if (contains(server)) {
            throw new IllegalArgumentException(server + " is already a member of " + this);
        }
        var added = new TreeSet<>(incoming);
        added.add(server);
        return new Membership(added);
    }

    /** This simple membership without {@code server}; it must be a member. */
    public Membership without(NodeId server) {
        requireSimple();
        if (!contains(server)) {
            throw new IllegalArgumentException(server + " is not a member of " + this);
        }
        var removed = new TreeSet<>(incoming);
        removed.remove(server);
        return new Membership(removed);
    }

    /** C_old,new (ADR-0032): the joint configuration from this simple one to {@code target}, which differs. */
    public Membership jointWith(Membership target) {
        requireSimple();
        target.requireSimple();
        return new Membership(target.incoming, incoming);
    }

    /** C_new (ADR-0032): the simple configuration this joint one moves to. */
    public Membership leaving() {
        if (!isJoint()) {
            throw new IllegalStateException(this + " is not a joint configuration");
        }
        return new Membership(incoming);
    }

    /** True when exactly one server is in one simple membership and not the other. */
    public boolean differsByOne(Membership other) {
        var difference = new TreeSet<>(members());
        difference.addAll(other.members());
        var common = new TreeSet<>(members());
        common.retainAll(other.members());
        return difference.size() - common.size() == 1;
    }

    /**
     * Whether a leader may append {@code next} as the configuration after this one: two simple
     * configurations one server apart (ADR-0021); a simple one to a joint one that leaves it; or a
     * joint one to its incoming members (ADR-0032).
     */
    public boolean mayChangeTo(Membership next) {
        if (isJoint()) {
            return !next.isJoint() && next.incoming.equals(incoming);
        }
        return next.isJoint() ? next.outgoing.equals(incoming) : differsByOne(next);
    }

    private void requireSimple() {
        if (isJoint()) {
            throw new IllegalStateException(this + " is a joint configuration");
        }
    }

    @Override
    public String toString() {
        return (outgoing.isEmpty() ? "" : names(outgoing) + "->") + names(incoming);
    }

    private static String names(SortedSet<NodeId> members) {
        return members.isEmpty() ? "-" : String.join(",", members.stream().map(NodeId::toString).toList());
    }
}
