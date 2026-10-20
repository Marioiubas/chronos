package chronos.consensus;

/** A Raft server's current role; one node changes role over its lifetime, so this is state, not a subclass. */
public enum Role {
    FOLLOWER,
    CANDIDATE,
    LEADER
}
