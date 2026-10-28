package chronos.consensus;

import chronos.network.MessageBody;
import java.util.List;
import java.util.Objects;

/**
 * The Raft RPCs as one-way messages (Raft paper Figure 2). Sealed because consensus
 * owns this set; the sender is the message envelope's source, not a body field.
 */
public sealed interface RaftMessage extends MessageBody {
    long term();

    /**
     * A candidate asks for a vote, describing its last log entry. {@code transfer} marks an
     * election a leadership transfer started (ADR-0021; Ongaro 2014, §4.2.3), which the vote lease
     * does not refuse; printed only when set.
     */
    record RequestVote(long term, long lastLogIndex, long lastLogTerm, boolean transfer) implements RaftMessage {
        public RequestVote {
            if (term < 1) {
                throw new IllegalArgumentException("Elections happen in terms >= 1");
            }
            new LogPosition(lastLogIndex, lastLogTerm); // validates the index/term pair
        }

        /** A request from an election the candidate's own timer started. */
        public RequestVote(long term, long lastLogIndex, long lastLogTerm) {
            this(term, lastLogIndex, lastLogTerm, false);
        }

        @Override
        public String toString() {
            return "RequestVote[term=" + term + ", lastLogIndex=" + lastLogIndex + ", lastLogTerm=" + lastLogTerm
                    + (transfer ? ", transfer=true" : "") + "]";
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

    /**
     * Leader heartbeat or replication request. {@code probe} is the leader's latest round of
     * leadership confirmation while read-only queries wait (ADR-0018), echoed in the reply; 0
     * otherwise, and then the message prints exactly as before.
     */
    record AppendEntries(long term, long prevLogIndex, long prevLogTerm, List<LogEntry> entries,
            long leaderCommit, long probe) implements RaftMessage {
        public AppendEntries {
            if (term < 1) {
                throw new IllegalArgumentException("Leaders exist only in terms >= 1");
            }
            new LogPosition(prevLogIndex, prevLogTerm); // validates the index/term pair
            entries = List.copyOf(entries);
            if (leaderCommit < 0) {
                throw new IllegalArgumentException("Commit index must be non-negative");
            }
            requireProbe(probe);
        }

        /** A request with no probe round. */
        public AppendEntries(long term, long prevLogIndex, long prevLogTerm, List<LogEntry> entries, long leaderCommit) {
            this(term, prevLogIndex, prevLogTerm, entries, leaderCommit, 0);
        }

        /** ADR-0034: each entry is a record. */
        @Override
        public long payload() {
            return entries.size();
        }

        @Override
        public String toString() {
            return "AppendEntries[term=" + term + ", prevLogIndex=" + prevLogIndex + ", prevLogTerm=" + prevLogTerm
                    + ", entries=" + entries + ", leaderCommit=" + leaderCommit + probeText(probe) + "]";
        }
    }

    /**
     * The follower's current term, whether it accepted, its last matching index, and the probe
     * round of the request it answers (ADR-0018; 0 for none, printed as before).
     */
    record AppendReply(long term, boolean success, long matchIndex, long probe) implements RaftMessage {
        public AppendReply {
            requireTerm(term);
            if (matchIndex < 0) {
                throw new IllegalArgumentException("Match index must be non-negative");
            }
            requireProbe(probe);
        }

        /** A reply to a request with no probe round. */
        public AppendReply(long term, boolean success, long matchIndex) {
            this(term, success, matchIndex, 0);
        }

        @Override
        public String toString() {
            return "AppendReply[term=" + term + ", success=" + success + ", matchIndex=" + matchIndex
                    + probeText(probe) + "]";
        }
    }

    /**
     * A transferring leader tells its caught-up target to start an election now, as if its
     * election timer had fired (ADR-0019; Ongaro 2014, §3.10).
     */
    record TimeoutNow(long term) implements RaftMessage {
        public TimeoutNow {
            if (term < 1) {
                throw new IllegalArgumentException("Leaders exist only in terms >= 1");
            }
        }
    }

    /**
     * A leader sends a peer its snapshot when the peer needs entries the leader has already
     * compacted (ADR-0020; Ongaro 2014, Figure 5.3). Whole, it is one message. In chunks (ADR-0034),
     * {@code snapshot} holds only the records from {@code offset} on ({@link Snapshot#slice}), and
     * {@code done} marks the last chunk; the offset and the flag print only then, so a whole snapshot
     * prints as before.
     */
    record InstallSnapshot(long term, Snapshot snapshot, long offset, boolean done) implements RaftMessage {
        public InstallSnapshot {
            Objects.requireNonNull(snapshot, "snapshot");
            if (snapshot.term() > term) {
                throw new IllegalArgumentException("A leader of term " + term + " cannot hold a snapshot of term "
                        + snapshot.term());
            }
            if (offset < 0) {
                throw new IllegalArgumentException("A chunk's offset is a number of records, not " + offset);
            }
        }

        /** A whole snapshot in one message (ADR-0020). */
        public InstallSnapshot(long term, Snapshot snapshot) {
            this(term, snapshot, 0, true);
        }

        /** ADR-0034: the records of the snapshot (or of its chunk) this message carries. */
        @Override
        public long payload() {
            return snapshot.records();
        }

        @Override
        public String toString() {
            return "InstallSnapshot[term=" + term + ", snapshot=" + snapshot
                    + (offset == 0 && done ? "" : ", offset=" + offset + ", done=" + done) + "]";
        }
    }

    /**
     * ADR-0034: a follower's answer to a chunk of the snapshot at {@code index} that did not complete it: it holds
     * that snapshot's first {@code received} records, and the leader resumes from there (0: start again). The last
     * chunk is answered like a whole snapshot, with an {@link AppendReply}.
     */
    record SnapshotReply(long term, long index, long received) implements RaftMessage {
        public SnapshotReply {
            requireTerm(term);
            if (index < 1 || received < 0) {
                throw new IllegalArgumentException("A snapshot's index is at least 1 and its records received at least 0");
            }
        }
    }

    /**
     * A follower asks its leader for a read index on behalf of one or more queries (ADR-0022; Ongaro
     * 2014, §6.4). The request is named after the first of those queries, whose client never sends
     * that number again, so no other request has the name.
     */
    record ReadIndex(long term, RequestId read) implements RaftMessage {
        public ReadIndex {
            if (term < 1) {
                throw new IllegalArgumentException("A follower knows a leader only in terms >= 1");
            }
            Objects.requireNonNull(read, "read");
        }
    }

    /**
     * The leader's answer to a {@link ReadIndex}: granted with the commit index it saved once a
     * majority confirmed its leadership after the request arrived, or refused, with index 0.
     */
    record ReadIndexReply(long term, RequestId read, boolean granted, long readIndex) implements RaftMessage {
        public ReadIndexReply {
            requireTerm(term);
            Objects.requireNonNull(read, "read");
            if (readIndex < 0 || (!granted && readIndex != 0)) {
                throw new IllegalArgumentException("A read index is non-negative, and 0 in a refusal");
            }
        }
    }

    private static void requireProbe(long probe) {
        if (probe < 0) {
            throw new IllegalArgumentException("Probe rounds are non-negative");
        }
    }

    private static String probeText(long probe) {
        return probe == 0 ? "" : ", probe=" + probe;
    }

    private static void requireTerm(long term) {
        if (term < 0) {
            throw new IllegalArgumentException("Terms are non-negative");
        }
    }
}
