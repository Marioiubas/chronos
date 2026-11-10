---
title: "ADR-0038 — Disks: writes that reach stable storage late, in part, or not at all (v1.27)"
type: adr
status: accepted
created: 2026-11-04
updated: 2026-11-04
tags: [chronos]
---

# ADR-0038 — Disks: writes that reach stable storage late, in part, or not at all (v1.27)

## Context

The tenth of the eleven milestones the owner chose after v1.17 ("okay go ahead with candidates 1-11 in order"):
"disk faults: durable writes that are not atomic or are lost" ([backlog](../99-claude/backlog.md)).

Until now a crash keeps a server's term, vote, log, and snapshot exactly
([ADR-0009](0009-replication-recovery-partitions.md), item 1: "Durable writes are modeled as instantaneous and
atomic with the callback; torn writes and disk faults are out of scope"), so recovery is perfect, and the
[status](../01-project/status.md) note says so under "Not claimed". Raft's safety rests on that durability.
Ongaro's dissertation (PDF SHA-256 `c9b8a814…d9d0b6`) states the rule and why:

- Figure 3.1 (p. 13), the State box: "Persistent state on all servers: (Updated on stable storage before responding
  to RPCs)", for `currentTerm`, `votedFor`, and `log[]` (read from the rendered page).
- §3.8 (p. 27): "each server persists its current term and vote; this is necessary to prevent the server from
  voting twice in the same term or replacing log entries from a newer leader with those from a deposed leader. Each
  server also persists new log entries before they are counted towards the entries' commitment; this prevents
  committed entries from being lost or “uncommitted” when servers restart."
- §3.8 (p. 27): "If a server loses any of its persistent state, it cannot safely rejoin the cluster with its prior
  identity. Such a server can usually be added back into the cluster with a new identity by invoking a cluster
  membership change (see Chapter 4). If a majority of the cluster loses its persistent state, however, log entries
  may be lost and progress on cluster membership changes will not be possible".
- §3.9 (pp. 27–28): Raft elects and keeps a steady leader when "broadcastTime ≪ electionTimeout ≪ MTBF" (p. 27,
  read from the rendered page); "The broadcast time should be an order of magnitude less than the election timeout so
  that leaders can reliably send the heartbeat messages required to keep followers from starting elections" and
  "Raft's RPCs typically require the recipient to persist information to stable storage, so the broadcast time may
  range from 0.5–20 ms, depending on storage technology." (p. 28)
- §5.1 (p. 51): "Raft first stores the state it needs for a restart: the index and term of the last entry included
  in the snapshot and the latest configuration as of that index. Then it discards the prefix of its log up through
  that index." §5.1.3 (p. 56): "LogCabin writes each snapshot to a temporary file first, then renames the file when
  writing is complete and has been flushed to disk; this ensures that no server loads a partially written snapshot
  on startup."
- Chapter 8 (p. 113), on the formal specification's atomic steps: "When a server times out, it does not grant itself
  a vote in the same step. Instead, it requests its own vote with an asynchronous RequestVote request message." And:
  "Reducing this atomic region to just one entry at a time turns out to be important for implementations that write
  to persistent storage. For example, when entries span multiple files, most file systems would not allow truncating
  all of the entries atomically. The specification shows that implementations may safely truncate the entries back
  to front, one or more at a time."
- §10.2.1 (pp. 141–142): "the leader uses its own match index to indicate the latest entry to have been durably
  written to its disk. Once an entry in the leader's current term is covered by a majority of match indexes, the
  leader can advance its commit index." And: "The leader may even commit an entry before it has been written to its
  own disk, if a majority of followers have written it to their disks; this is still safe."
- §11.7.3 (p. 168): in Viewstamped Replication Revisited "servers do not write log entries to stable storage. When a
  server restarts, its log is not used for voting until it learns the current information"; "Raft could be extended
  in similar ways to support disk-less operation, but we think the risk of availability or data loss usually
  outweighs the benefits."

Two studies of real systems show what losing a write does. Alagappan et al., "Protocol-Aware Recovery for
Consensus-Based Storage" (FAST 2018):
- p. 16: "Losing or overwriting committed commands violates the safety property of the state machine."
- p. 17, of a node that drops entries it finds damaged: "When this node forms a majority along with other nodes
  that are lagging, data is silently lost, violating safety."
- p. 18, of a node that deletes its data and abstains from votes for a while: "MarkNonVoting can sometimes violate
  safety as noted by prior work [70]", because a corrupted node "deletes all its state including the promises given
  to leaders" (a footnote mark after "promises" omitted).
- p. 20, of an entry torn by a crash: "it is safe to discard the partially written entry. It is safe because the
  node would not have acknowledged to any external entity that it has written the entry."

Ganesan et al., "Redundancy Does Not Imply Fault Tolerance" (FAST 2017):
- p. 149: "a single file-system fault can induce catastrophic outcomes in most modern distributed storage systems."
- p. 159: "in Kafka, a local data loss in one node can lead to a global data loss due to the subtleties in its leader
  election protocol."

Both papers study corruption and I/O errors found by checksums, and recovery from other replicas; this decision
models only what a crash does to writes that were not yet stable, and the rule that makes that harmless.

## Decision

### The disk

1. **Opt in with a delay.** `RaftConfig.diskDelay` (command line, lab scripts, and cluster lines: `disk=TICKS`): a
   server's writes to stable storage reach it only when a **sync** completes, `diskDelay` of its own clock's ticks
   after its first write since the last sync (a timer named `sync`); one sync makes every write made by then
   durable. 0, the default, keeps today's model: every write durable at once, and nothing else below happens.
2. **What is written.** The server keeps its term, vote, log, and snapshot in memory and changes them at once, as
   before; each change is also one **write**, in the order made: a term with its vote; one entry appended; a
   truncation; a snapshot stored (with the entries it covers dropped, by Figure 5.3's rule: the entries after its
   last one stay when the log holds that entry). Each write is one record that reaches the disk whole or not at
   all (a snapshot is written aside and renamed, §5.1.3); a change of several records, such as an AppendEntries
   carrying several entries, can reach it in part. At every sync the server checks that its writes, applied to
   what its disk held, give exactly what it holds in memory, and fails explicitly otherwise.
3. **A crash.** A crashed server keeps what its disk holds and none of its unsynced writes; with
   `RaftConfig.tornWrites` (`torn=on`) it keeps the first `k` of its `n` unsynced writes, `k` drawn uniformly from
   0 to `n` on the server's own **disk stream**, `SplitMix64` keyed by the seed, domain 4, and the server's number
   (`NodeContext.drawDisk`; [ADR-0007](0007-seeded-variability.md)), counted in the trace footer's draws. It
   recovers from that state ([ADR-0009](0009-replication-recovery-partitions.md)), falls back to the membership
   its log then holds ([ADR-0021](0021-membership-changes.md)), and observes
   `DiskRestored(kept, lost, term, vote, lastIndex)` when it had unsynced writes. Messages it held are never sent.
   The cluster reports a crashed server's log and snapshot index as its disk holds them, so the end-of-run checks
   see what a recovery would load.
4. **The rule: persist before answering** (Figure 3.1; the default with a disk, `persist=first`). A server sends
   nothing while it has unsynced writes: what it sends waits, in order, and leaves when the sync completes. A
   leader counts itself toward an entry's commitment only once its disk holds the entry (§10.2.1); its own
   AppendEntries wait for its sync like everything else (Figure 10.2(a)'s pipeline, not 10.2(b)'s). Likewise a
   candidate counts its own vote toward a majority only once its disk holds it: the specification asks for that
   vote with a message to itself ("When a server times out, it does not grant itself a vote in the same step.
   Instead, it requests its own vote with an asynchronous RequestVote request message", p. 113), which the rule
   answers only once the term and vote are stable. With two or more members neither self-count changes anything
   by itself, since a majority needs another server's answer and every message waits for the sync; both matter
   where the server's own copy is a majority, a configuration of one member, where a candidate leads at its sync.
5. **Answering early** (`RaftConfig.persistLater`, `persist=later`). A server sends at once, and a leader counts
   itself and a candidate its vote at once, as without a disk, while its writes still sync later. Raft cannot tell
   this from a disk that acknowledges a sync before its data is stable, so the model has no separate "lying disk".
6. **Halting.** A server answering early can meet a state Raft rules out. Two checks name such states: a server
   asked to truncate an entry it knows to be committed ("Refusing to truncate committed entry", `truncateFrom`),
   and a server that hears from a second leader of its term while it leads or follows another ("Two leaders in
   term", `followLeader`). Under `persist=later` each throws a dedicated exception, and only that exception halts
   the server: it observes `Halted(reason)`, the check's own message, gives up every timer and its role, and does
   nothing more for the rest of the run, a recovery included. Every other failure fails the run in every mode; and
   under the rule, or without a disk, these two fail it too, since there they would be bugs.

### Checking and measuring

7. **The monitor** ([`RaftInvariants`](../02-architecture/overview.md)) checks Raft's safety properties as before:
   one leader per term and one leadership per term (Election Safety), the same entry applied at an index everywhere
   (State Machine Safety), and on the final logs, crashed servers' as their disks hold them, Log Matching and Leader
   Completeness. Two changes: after a `DiskRestored`, a server's term and vote are checked from what its disk kept
   (its votes in later terms are forgotten, and a leadership it held before the crash has ended), so losing a write
   is not itself a violation, only what follows from it; and every `Halted` is a violation.
8. **The timeline** ([ADR-0014](0014-time-series-metrics.md)): once a server has lost writes in a crash (a
   `DiskRestored` with a loss earlier in the trace), a tick with two available leaders has none, instead of failing:
   after the first lost write the timeline leaves election safety to the monitor, which still reports every split.
   Before that, two still fail loudly.
9. **`metrics disk`:** `syncs`, `writes_lost` (over every recovery), `double_votes` (for each server and term, the
   candidates beyond the first it sent a granted `VoteReply`), `split_terms` (terms whose leadership started twice),
   `lost_commits` (indexes where an entry other than the first applied there was applied), and `halts`.
10. **Cluster lines** end with `disk=TICKS`, then optionally `persist=first|later` and `torn=on|off`, in every line
    or none; the tables gain the columns `disk`, `persist`, and `torn`. A line's disk replaces the scenario's.

### Showing it

11. **The command line and the laboratory.** The Raft demos and `lab` take `disk=TICKS`, `persist=first|later`, and
    `torn=on|off`; the last two need a disk, and named without one they are refused, on the command line, in lab
    scripts, and in cluster lines. A lab script's header carries them after `anchor` (written only when set);
    `tools/LabWalkthrough.java` takes them too and, with a disk, crashes the leader after a command and recovers it.
    The time axis ([ADR-0037](0037-time-axis-in-the-laboratory.md)) marks every `DiskRestored` and `Halted` with a new
    kind, `DISK`.
12. **A demo, `power-loss writes|election`:** five servers with a disk of 4 (unless `disk=` names another) and an
    exactly-once client writing `x=1` to `x=6` from t=40; every server loses power one tick after the leader
    applies the third write (`writes`) or one tick after the first leader is observed (`election`), and gets it
    back 20 ticks later; the run ends at t=300. Catalog names `power-loss-writes` and `power-loss-election` in each
    of the eight configurations.
13. **A pre-registered experiment, EXP-0042:** the same
    power losses with and without the rule, lost and torn, at three delays; and the rule's cost to a client.

## Alternatives

- **Faults named at the crash** ("lose the last k writes") without sync timing: simpler, but there is then no rule
  to test, since the loss would not depend on whether the server waited.
- **A separate disk that loses synced writes:** to Raft it is the same as answering early (item 5); a disk that
  holds data longer before it is stable is a larger `disk=`.
- **The leader's parallel write** (§10.2.1, Figure 10.2(b)): the leader would send its AppendEntries before its
  own sync. Left out: one rule for every server is simpler; only the self-count is taken, which a one-server
  majority needs.
- **A candidate that counts its own vote at once,** as without a disk: alone in its configuration it then leads on
  a term its disk does not hold yet, and a crash within the delay lets it lead that term a second time, a
  violation under the rule (found by the plan's audit). Rejected for item 4's self-vote.
- **Holding only the replies that reveal a write:** the same safety with less delay, but every send would need to
  say what it reveals; holding everything is safe by construction, and EXP-0042 measures what it costs.
- **A disk that writes its queue at a rate**, so that a crash tears by time rather than by a draw: more realistic,
  more to explain.
- **Recovery that knows it lost something:** rejoining with a new identity (§3.8), abstaining from votes until
  caught up (VR, §11.7.3; MarkNonVoting, which the FAST 2018 paper notes, citing earlier work, can violate safety),
  or protocol-aware recovery from other replicas (CTRL, FAST 2018). All need a server that can tell it lost data,
  checksums and identifiers on disk, and new protocol messages; left for later. This milestone shows the hazard and
  the rule only.
- **Corruption, latent sector errors, misdirected writes** (FAST 2017, FAST 2018): not modeled.
- **Stopping the run** at the first impossible state instead of halting one server: an experiment would then end
  at the first such run.
- **Halting on any failure** while answering early: an experiment would survive whatever state a lost write leads
  to, but a defect would be counted, not reported (a change made without a write, caught by the sync's own check,
  would halt servers and pass as a fault of the disk). Rejected for item 6's two named checks.
- **The disk in the network**, like the clock ([ADR-0024](0024-lease-reads.md)): the network knows nothing of
  Raft's state; only the disk stream's randomness lives there.

## Consequences

Without `disk=` nothing changes: no `sync` timer, no held message, no draw from a disk stream, no new note, and
every fixture, golden trace, committed dataset, and lab script stays byte for byte. With a disk, every server that
persists first answers later: each reply that follows a write waits up to `diskDelay` ticks, and a client's write
waits for a leader's sync and then a follower's.

Holding every message, heartbeats included (item 4), is what keeps the safety argument short, and it costs time. A
follower's gap between a steady leader's messages grows to at most heartbeat + `diskDelay` + jitter: 8 + 8 + 1 = 17
ticks at `disk=8` with the demos' timing, against a minimum election timeout of 20. An election waits for two syncs,
the candidate's before its RequestVotes leave and each voter's before its grant does (2·`diskDelay` + 2·latency =
20 ticks at `disk=8`, the minimum timeout itself): in the development runs of EXP-0042's power plan (seeds 1-100) the
median first leader at `disk=8` came at t=65.5 persisting first, against t=27 answering early. At `disk=8` the demos'
timing deliberately violates §3.9's "broadcastTime ≪ electionTimeout" (pp. 27–28); EXP-0042 measures what that
costs, and nothing enforces the requirement.

### Limits

- A sync takes the same time whatever it carries, and covers every write made before it completes (group commit):
  a write is durable within `diskDelay` ticks, and may be durable sooner. A crash and a sync due at the same tick run in
  the order they were scheduled: a crash scheduled before the sync started comes first and loses the writes.
- Torn writes tear between records, never inside one, and keep a prefix in the order written; a disk that reorders
  writes is not modeled.
- Only crashes lose writes. A server that loses data it had synced is not modeled except as answering early, and
  then only within one delay; no server knows that it lost anything, and none recovers specially.
- A server that persists first holds every message while it has unsynced writes, heartbeats included, so a
  `diskDelay` close to the election timeout can cost elections; timing is stated, not enforced (§3.9). A candidate
  alone in its configuration leads at its sync, up to `diskDelay` later than without a disk.
- After the first lost write the timeline's tolerance holds for the rest of the run, after harmless losses too (under
  the rule a lost write is routine); election safety is then the monitor's alone.
- Answering early, the monitor sees a vote granted twice only through what follows from it (a second leadership of
  a term); `double_votes` counts the grants themselves.
- Answering early, a lost write can also reach a check that is not one of item 6's two: a `TimeoutNow` of a server's
  own term reaching it as a candidate or a leader (`onTimeoutNow`), when the leader that sent it took the server for
  caught up from an acknowledgement the server's crash then lost (a partition, a heal, and a transfer; DiskTest
  `aLostWriteCanReachATransferCheckThatFailsTheRun`). Such a run fails, as every other failure does; the searches on
  development seeds never reached it, and EXP-0042's scenarios have no transfers.
- A halted server stays up on the network, receives messages, and ignores them; the laboratory shows it as the
  follower it last noted, with its `DISK` mark on the time axis and its note in the event log.
- While a server is down, the report's node lines and the laboratory show the log it held in memory, writes its
  recovery will drop included; the loss appears at the recovery, as a `DiskRestored`. The end-of-run checks use what
  its disk holds (item 3).
- Clients keep nothing on disk and still do not recover ([ADR-0016](0016-client-retries-and-deduplication.md)).

## Validation

- Scripted-peer tests: a reply waits for the sync; a crash before it loses every unsynced write, and the reply;
  a torn crash keeps the drawn prefix; answering early forgets what it acknowledged; a lost vote granted twice only
  when answered early; the leader's self-count; a lone candidate that leads only at its sync and keeps its term
  through a crash; truncations, snapshots, and configuration entries as writes; a crashed server's log and snapshot
  index; halting at each of the two named checks, a halt's last state note, another failure that still fails the
  run, and failing under the rule.
- The disk itself (writes, sync check, restore, Figure 5.3's rule), every `RaftConfig` wither keeping the disk, the
  monitor on hand-built traces, the metrics, cluster lines, lab headers and the `lab` command's options, the axis
  marks, the disk stream, and the command line.
- A property test persisting first under power cuts, membership changes down to one member, and a one-server
  cluster: no violation.
- The `power-loss` demo's runs with their ticks derived by hand, three golden traces, and a plan fixture.
- EXP-0042 on the held-out seeds; a mutation probe.

## Relationships

Amends [ADR-0009](0009-replication-recovery-partitions.md) item 1 (durable writes instantaneous and atomic): still
so without a disk. Builds on [ADR-0007](0007-seeded-variability.md) (a fourth stream domain),
[ADR-0008](0008-timers-and-raft-elections.md) (crash-stop, timers), [ADR-0014](0014-time-series-metrics.md),
[ADR-0020](0020-snapshots-and-log-compaction.md) and [ADR-0034](0034-message-sizes-and-chunked-snapshots.md)
(snapshots as one write; partial snapshots stay in memory), [ADR-0021](0021-membership-changes.md) and
[ADR-0032](0032-joint-consensus-and-catch-up-ahead.md) (a membership falls back with its lost entry), and
[ADR-0037](0037-time-axis-in-the-laboratory.md) (the axis's marks). Sources:
[Ongaro 2014](../08-research/sources.md) Figure 3.1, §3.8, §3.9, §5.1, §5.1.3, chapter 8, §10.2.1, §11.7.3;
Alagappan et al. (FAST 2018); Ganesan et al. (FAST 2017).
