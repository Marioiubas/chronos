package chronos.consensus;

/**
 * A Raft server's current role; one node changes role over its lifetime, so this is
 * state, not a subclass. {@code PRE_CANDIDATE} exists only with PreVote: the node is
 * asking for pre-votes and has not changed its term (ADR-0012).
 */
public enum Role {
    FOLLOWER,
    PRE_CANDIDATE,
    CANDIDATE,
    LEADER
}
