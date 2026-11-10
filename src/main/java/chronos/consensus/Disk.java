package chronos.consensus;

import chronos.core.NodeId;
import java.util.ArrayList;
import java.util.List;
import java.util.Objects;

/**
 * A server's stable storage when it has a disk (ADR-0038; Ongaro 2014, §3.8 and Figure 3.1): what survives a crash.
 * The server keeps its term, vote, log, and snapshot in memory and changes them at once; each change is also a
 * {@link Write} here, in the order the server makes it. A write is durable once a sync covers it: {@link #sync}
 * makes every write made so far durable. Without a sync, {@link #restore} keeps the durable state and the first
 * {@code kept} unsynced writes, and drops the rest, as a crash does.
 *
 * <p>Every write is one record that reaches the disk whole or not at all: a term with its vote, one log entry, a
 * truncation, or a snapshot (written to a temporary file and renamed, as LogCabin does: §5.1.3, p. 56). A write of
 * several records, such as an AppendEntries carrying several entries, can therefore reach it in part. Not thread-safe;
 * owned by one {@link RaftNode}.
 */
final class Disk {
    /** One change to stable storage. */
    sealed interface Write permits TermAndVote, Append, Truncate, Install {}

    /** The server's term and vote (null for none), written together. */
    record TermAndVote(long term, NodeId vote) implements Write {}

    /** An entry appended after the last one. */
    record Append(LogEntry entry) implements Write {
        Append {
            Objects.requireNonNull(entry, "entry");
        }
    }

    /** The entries from {@code from} on are dropped. */
    record Truncate(long from) implements Write {}

    /**
     * A snapshot stored, then the entries it covers dropped (Ongaro 2014, §5.1, p. 51: "Raft first stores the state it
     * needs for a restart ... Then it discards the prefix of its log"): the entries after its last one are kept when
     * the log holds that entry, and the whole log is dropped otherwise (Figure 5.3).
     */
    record Install(Snapshot snapshot) implements Write {
        Install {
            Objects.requireNonNull(snapshot, "snapshot");
        }
    }

    /** What stable storage holds: a term, a vote (null for none), a snapshot (null for none), and the entries after it. */
    record Image(long term, NodeId vote, Snapshot snapshot, List<LogEntry> log) {
        Image {
            log = List.copyOf(log);
        }

        long snapshotIndex() {
            return snapshot == null ? 0 : snapshot.index();
        }

        long lastIndex() {
            return snapshotIndex() + log.size();
        }

        /** Whether this storage holds the entry at {@code index} with {@code term}; the snapshot covers its indexes. */
        boolean holds(long index, long term) {
            if (index <= snapshotIndex()) {
                return true;
            }
            return index <= lastIndex() && log.get(Math.toIntExact(index - snapshotIndex() - 1)).term() == term;
        }

        /** This image with {@code writes} applied in order. */
        Image after(List<Write> writes) {
            long term = this.term;
            NodeId vote = this.vote;
            Snapshot snapshot = this.snapshot;
            var log = new ArrayList<LogEntry>(this.log);
            for (Write write : writes) {
                long offset = snapshot == null ? 0 : snapshot.index();
                switch (write) {
                    case TermAndVote(long newTerm, NodeId newVote) -> {
                        term = newTerm;
                        vote = newVote;
                    }
                    case Append(LogEntry entry) -> log.add(entry);
                    case Truncate(long from) -> {
                        if (from <= offset || from > offset + log.size()) {
                            throw new IllegalStateException("No entries from " + from + " in a log holding "
                                    + (offset + 1) + ".." + (offset + log.size()));
                        }
                        log.subList(Math.toIntExact(from - offset - 1), log.size()).clear();
                    }
                    case Install(Snapshot stored) -> {
                        if (stored.index() <= offset) {
                            throw new IllegalStateException("Snapshot at " + stored.index() + " behind the one at " + offset);
                        }
                        long at = stored.index() - offset;
                        if (at <= log.size() && log.get(Math.toIntExact(at - 1)).term() == stored.term()) {
                            log.subList(0, Math.toIntExact(at)).clear();
                        } else {
                            log.clear();
                        }
                        snapshot = stored;
                    }
                }
            }
            return new Image(term, vote, snapshot, log);
        }

        /** For error messages: the term, the vote, and the log's span, without the entries. */
        String summary() {
            return "term " + term + ", vote " + vote + ", entries " + (snapshotIndex() + 1) + ".." + lastIndex()
                    + (snapshot == null ? "" : " after a snapshot at " + snapshotIndex());
        }
    }

    private Image synced;
    private final List<Write> pending = new ArrayList<>();

    /** A disk holding {@code initial}, all of it durable. */
    Disk(Image initial) {
        this.synced = Objects.requireNonNull(initial, "initial");
    }

    /** Records a write; true when it is the first since the last sync, so a sync must start. */
    boolean write(Write write) {
        pending.add(Objects.requireNonNull(write, "write"));
        return pending.size() == 1;
    }

    /** Whether some write is not durable yet. */
    boolean dirty() {
        return !pending.isEmpty();
    }

    /** How many writes are not durable yet. */
    int pending() {
        return pending.size();
    }

    /** What a crash now would leave with no unsynced write kept. */
    Image synced() {
        return synced;
    }

    /**
     * Makes every write durable. {@code current} is the server's state in memory, which the writes must describe
     * exactly: a change made without a write fails here, explicitly.
     */
    void sync(Image current) {
        Image written = synced.after(pending);
        if (!written.equals(current)) {
            throw new IllegalStateException("Stable storage would hold " + written.summary() + " but the server holds "
                    + current.summary() + ": a durable change was made without a write");
        }
        synced = written;
        pending.clear();
    }

    /** After a crash: the durable state with the first {@code kept} unsynced writes; the others are lost. */
    Image restore(int kept) {
        if (kept < 0 || kept > pending.size()) {
            throw new IllegalArgumentException("Keep 0 to " + pending.size() + " unsynced writes, not " + kept);
        }
        synced = synced.after(pending.subList(0, kept));
        pending.clear();
        return synced;
    }
}
