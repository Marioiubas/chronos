package chronos.consensus;

import chronos.network.MessageBody;
import java.util.List;

/**
 * The Raft RPCs as one-way messages (Raft paper Figure 2). Sealed because consensus
 * owns this set; the sender is the message envelope's source, not a body field.
 */
public sealed interface RaftMessage extends MessageBody {
    long term();

    /** A candidate asks for a vote, describing its last log entry. */
    record RequestVote(long term, long lastLogIndex, long lastLogTerm) implements RaftMessage {
        public RequestVote {
            if (term < 1) {
                throw new IllegalArgumentException("Elections happen in terms >= 1");
            }
            new LogPosition(lastLogIndex, lastLogTerm); // validates the index/term pair
        }
    }

    /** The voter's current term and whether it granted its vote in that term. */
    record VoteReply(long term, boolean granted) implements RaftMessage {
        public VoteReply {
            requireTerm(term);
        }
    }

    /**
     * A pre-candidate asks whether it would get a vote in {@code term}, its current
     * term plus one, describing its last log entry (ADR-0012). The term is a proposal:
     * nobody holds it yet, so receiving it changes no one's term.
     */
    record PreVote(long term, long lastLogIndex, long lastLogTerm) implements RaftMessage {
        public PreVote {
            if (term < 1) {
                throw new IllegalArgumentException("Elections happen in terms >= 1");
            }
            new LogPosition(lastLogIndex, lastLogTerm); // validates the index/term pair
        }
    }

    /** A pre-vote answer: a grant echoes the proposed term; a refusal carries the voter's current term. */
    record PreVoteReply(long term, boolean granted) implements RaftMessage {
        public PreVoteReply {
            requireTerm(term);
        }
    }

    /** Leader heartbeat or replication request; v0.3 sends only empty heartbeats. */
    record AppendEntries(long term, long prevLogIndex, long prevLogTerm, List<LogEntry> entries,
            long leaderCommit) implements RaftMessage {
        public AppendEntries {
            if (term < 1) {
                throw new IllegalArgumentException("Leaders exist only in terms >= 1");
            }
            new LogPosition(prevLogIndex, prevLogTerm); // validates the index/term pair
            entries = List.copyOf(entries);
            if (leaderCommit < 0) {
                throw new IllegalArgumentException("Commit index must be non-negative");
            }
        }
    }

    /** The follower's current term, whether it accepted, and its last matching index. */
    record AppendReply(long term, boolean success, long matchIndex) implements RaftMessage {
        public AppendReply {
            requireTerm(term);
            if (matchIndex < 0) {
                throw new IllegalArgumentException("Match index must be non-negative");
            }
        }
    }

    private static void requireTerm(long term) {
        if (term < 0) {
            throw new IllegalArgumentException("Terms are non-negative");
        }
    }
}
