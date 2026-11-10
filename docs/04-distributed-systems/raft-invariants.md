---
title: "Raft invariants and evidence boundaries"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-11-10
tags: [chronos]
---

# Raft invariants and evidence boundaries

They summarize target properties from the Raft paper. The **Monitored** column
says how `RaftInvariants` checks each one. Trace checks run over the typed
observations (`RaftState`, `EntryApplied`). Final-log checks run over every
member's durable log at the end of a run. Evidence:
[EXP-0008](../06-experiments/EXP-0008-raft-elections.md) (elections) and
[EXP-0009](../06-experiments/EXP-0009-raft-replication.md) (logs).

| Property | Meaning | Monitored |
|---|---|---|
| Election safety | At most one elected leader per term; votes counted by distinct member ID | Trace, since v0.3; `RaftNode` also fails on a second same-term leader, except that since v1.27 a server with a disk answering early halts there instead (`Halted`, a violation) |
| Leader legitimacy | A leader was observed holding a majority of votes in its term (an extra check) | Trace, since v0.3 |
| Term monotonicity | Current term never decreases through messages or recovery | Trace, since v0.3. Since v1.27 a server with a disk may recover with an earlier term than it held (`DiskRestored`): the monitor then checks it from the term its disk kept, so the loss is not itself a violation; persisting first, nothing it sent carried the lost term |
| Vote discipline | A member grants at most one candidate its vote in a term, retaining it across recovery | Trace, since v0.3 (recovery tested since v0.4). Since v1.27, after a `DiskRestored` the server's votes in later terms are forgotten and its vote in the restored term is the one its disk kept; persisting first, a grant leaves only once its term and vote are synced, so no restore frees a vote anyone heard; `double_votes` counts grants answering early |
| Leader append-only | Leader does not overwrite/remove its own log entries | By construction (only followers truncate); not separately monitored |
| Log matching | Same index+term implies matching prefix | Final logs, since v0.4 |
| Leader completeness | Committed entry is retained in leaders elected in later terms | Final logs, end-of-run form: every applied entry is on a majority and in the last leader's log |
| State-machine safety | No two nodes apply different commands at the same log index | Trace, since v0.4, across nodes and incarnations |
| Final states (v1.23, [ADR-0034](../05-decisions/0034-message-sizes-and-chunked-snapshots.md)) | Servers that applied through the same index hold the same state machine: keys, clients' executed numbers and floors, registered sessions, and commands executed, however each got there (applying entries, restoring its snapshot, installing one whole or in chunks) | End of run, since v1.23 (`RaftInvariants.stateViolations`, in `RaftCluster.violations()` for every run); a state that differed earlier and was overwritten since goes unseen |
| Read values and linearizable reads (v1.7, [ADR-0018](../05-decisions/0018-read-only-queries.md); v1.24, [ADR-0035](../05-decisions/0035-servers-in-regions.md)) | An answered read gives the key's value in the executed log at the read's index, in every mode; a read in a mode that promises linearizability (`ReadMode.linearizable()`: `READ_INDEX`, `FOLLOWER`, and `LEASE`) never misses a write acknowledged before it began. `LOCAL` and `SERIALIZABLE` reads may be stale by design | Trace, since v1.7 (`Reads`), the linearizable modes named by `ReadMode.linearizable()` since v1.24; `stale_reads` measures staleness in every mode. Monotonic reads for one client are monitored only for a client that tracks what it has seen (next row) |
| Commit/apply discipline | Applied index ≤ commit index ≤ last local log index; monotonic advancement | Apply order is traced (1, 2, 3, … per incarnation); commit bounds are enforced in `RaftNode` and checked by scripted-peer tests |
| Sessions and registrations (v1.12, [ADR-0023](../05-decisions/0023-session-expiry.md); v1.19, [ADR-0030](../05-decisions/0030-sessions-continued.md)) | A request runs only in a session open for its client; every node removes the same sessions just before an index. A registration opens a session only while no session it opened is open, and is a duplicate only while one is, alike on every node; an eviction takes the least recently used open session, only just before a registration that opens one; each removal is evicted or expired by time alike on every node | Trace, per node incarnation, with a snapshot's sessions replayed from the first node's applied entries. A registration is not held to "a request runs at most once": after its session is gone a copy may open another. Not monitored: the bound itself (the trace has no configuration); `sessions_peak` measures it |
| Configuration discipline (v1.10, [ADR-0021](../05-decisions/0021-membership-changes.md); v1.21, [ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md)) | A leader appends a configuration entry only one server apart from its latest simple membership, into a joint membership C_old,new that leaves it, or out of a joint membership to its incoming half C_new, and only after applying the entry its membership comes from and an entry of its term. A joint membership's majority is a majority of each half | Trace, per node, across crashes (`mayChangeTo`); leader legitimacy and the final-log check count a majority of each half of a joint membership. Not monitored: that a committed change matches the membership a leader reports |
| Transfer discipline (v1.8, [ADR-0019](../05-decisions/0019-leadership-transfer.md); v1.22, [ADR-0033](../05-decisions/0033-automatic-transfer-target.md)) | A node starts a leadership transfer only while it leads that term, appends nothing until the transfer ends, and, since v1.22, transfers only to another member of its latest membership, whether the target was named or chosen | Trace, since v1.8 (leading the term, nothing appended while transferring); the target rule since v1.22 (a transfer to itself, or to a server outside its latest membership, is a violation; without memberships, a transfer to itself) |
| FIFO client order (v1.17, [ADR-0028](../05-decisions/0028-fifo-client-order.md)) | A request whose entry names the client's write before it runs only after that write ran | Trace, since v1.17, per node incarnation: the write must be among those the incarnation ran, or those a snapshot it installed or restored covers. Duplicates and expired copies run nothing and are not checked. Not a full FIFO check: a write that names nobody is not checked, and `reordered_writes` measures order over first executions |
| What a client has seen (v1.25, [ADR-0036](../05-decisions/0036-reads-that-follow-what-a-client-has-seen.md)) | A read whose query carried the highest index its client had seen is served at an index no lower than the first execution of any write of that client whose success the client had observed, and no lower than any answer to its reads it had observed, before it sent that query, in every read mode | Trace, since v1.25 (`Reads.Before`): "before" is trace order (the `CommandCompleted` or `QueryAnswered` precedes the query's `Sent`); an answer is judged by the attempt that was answered, linked through the delivered reply. Clients never recover, so the rule holds per client for the whole run. Untracked clients are measured (`missed_own_writes`, `backward_reads`), not checked; writes following reads hold by construction and are not monitored |

**Disks (v1.27, [ADR-0038](../05-decisions/0038-disks-and-lost-writes.md); an
argument, not a proof).** Claim: if every server persists before it answers,
then whatever servers crash, at whatever ticks, with lost or torn unsynced
writes, the run satisfies every property above.
1. *Nothing anyone learned is lost.* A server with unsynced writes sends nothing
   (the `Gate`), so every message it ever sent left when its disk held its whole
   durable state; a crash loses only writes made since its last sync, which no
   message reflects.
2. *A restored state is one the server passed through.* The pending writes are
   records in the order made, and a crash keeps the synced image plus a prefix of
   them. Adopting a term (with its cleared vote), granting a vote, appending one
   entry, and truncating a suffix are the formal specification's own steps
   (Ongaro 2014, p. 113: implementations "may safely truncate the entries back to
   front, one or more at a time"); a snapshot record is atomic by the rename
   (§5.1.3) and drops its prefix after storing it (§5.1), in one record, so that
   order cannot be inverted. By 1, the server had told nobody anything after that
   state, so to the rest of the cluster the crash is indistinguishable from a
   crash at that earlier instant, which Raft's proof covers.
3. *Commitment counts only durable copies.* A follower acknowledges entries only
   after its sync; a leader counts itself only for entries its disk holds
   (§10.2.1); so a majority of match indexes is a majority of durable copies, and
   crashes lose only unsynced writes. Leader Completeness and State Machine
   Safety follow as in Raft.
4. *A vote is never granted twice, its own included.* A grant leaves only once
   `TermAndVote(T, C)` is durable, so a restore has term ≥ T and, at T, vote C.
   A candidate's vote for itself is a vote given without a message: the
   specification asks for it with a RequestVote to itself (p. 113: a server "does
   not grant itself a vote in the same step. Instead, it requests its own vote
   with an asynchronous RequestVote request message"), so the candidate counts it
   toward a majority only once its disk holds it. With two or more members that
   changes nothing, since a majority needs another answer and every message
   waits for the sync; with one member alone in its configuration the server
   leads at its sync, and a crash before it loses a term nobody led on. (The plan
   audit found the gap: counting the vote at once, a lone server crashed within
   the delay led its term a second time.)
5. *A term never goes back as seen from outside:* any message carrying term T
   left after T was durable.

With earlier options: PreVote changes nothing durable; CheckQuorum hears a
follower's replies later, by up to the delay; snapshots and their installation
are one write each, a lost one leaving the older snapshot and the full log;
membership changes, single and joint, are configuration entries, and a lost one
is dropped at recovery and the server falls back to the membership its log then
holds; in a one-member configuration the self-count and the self-vote are the
whole majority, which item 4 covers; transfers' `TimeoutNow` waits behind pending
writes; leases count from a round's start, which holding only delays, so they
stay conservative. Evidence: scripted-peer tests, a property test persisting
first under power cuts, a one-server cluster, and membership changes down to one
member, and the plan audit's search (development seeds only). Answering early
(`persist=later`), the same faults lose committed entries and split terms
([EXP-0042](../06-experiments/EXP-0042-disks-and-lost-writes.md): on seeds 101–200, 0 violations in 4 200 runs
persisting first; answering early, lost commits in up to 100 and split terms in up to 99 runs of 100).

**Which configurations can be in use together (v1.21, an argument, not a
proof).** A server uses the latest configuration in its log. Four facts follow
from the rules of [ADR-0021](../05-decisions/0021-membership-changes.md) and
[ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md):
(F1) a leader appends a configuration entry only when its latest one is
committed, one step at a time: C to C±1, C to (C, C'), or (C, C') to C';
(F2) the majorities of consecutive configurations meet: any majority of C
meets any majority of C±1 (§4.1), and every majority of (C, C') contains a
majority of C and one of C'; (F3) two different
successors of one committed configuration, appended in different terms, each
meet it; (F4) once a configuration entry has committed, a candidate whose
latest configuration is older cannot win, because the voters that stored the
entry hold a log it lacks. So any two configurations that can elect leaders
in one term, or decide while another server can win, are equal, consecutive,
or siblings, and their majorities meet. In particular C_old and C_new never
decide independently: C_new is appended only after C_old,new has committed,
and from then on a candidate that knows only C_old cannot win (Ongaro 2014,
§4.3, Figure 4.8). The monitor checks the consequences (one leader per term,
the same entry applied at each index) on every traced run; the property test
P1 and EXP-0036 exercise it.

Indexes are one-based; index 0 with term 0 means "before the first entry". Empty
logs, stale replies, reordered replies, and even-sized clusters each have explicit
fixtures.

A finite test suite is evidence over tested executions, not a universal proof. A
scenario where a majority elects a leader is a liveness observation under its
assumptions. A minority's inability to commit is a safety-relevant negative test.
Two isolated nodes believing themselves leaders in different terms is not by itself
a violation of election safety.

[Original paper and Figure 2](https://raft.github.io/raft.pdf) ·
[Roadmap](raft-roadmap.md) · [Experiment methodology](../06-experiments/methodology.md)
