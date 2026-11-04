---
title: "ADR-0018 — Read-only queries with several clients (v1.7)"
type: adr
status: accepted
created: 2026-10-21
updated: 2026-11-03
tags: [chronos]
---

# ADR-0018 — Read-only queries with several clients (v1.7)

## Context

The owner chose v1.7 with v1.6 (2026-10-21): "lets go for both candidates".
The candidate was read-only queries with several clients on the network.

Since v1.5 a client can only write: every request becomes a log entry
([ADR-0016](0016-client-retries-and-deduplication.md)). The state machine is a
list of applied commands, and nobody can ask what it holds. Ongaro's
dissertation, §6.4 (pp. 72–73), explains why reading is not as simple as
answering from a leader's state machine:
- "a leader might be partitioned from the rest of the cluster, and the rest of
  the cluster might have elected a new leader and committed new entries to the
  Raft log. If the partitioned leader responded to a read-only query without
  consulting the other servers, it would return stale results, which are not
  linearizable."
- "Linearizability requires the results of a read to reflect a state of the
  system sometime after the read was initiated; each read must at least return
  the results of the latest committed write."

It then gives the ReadIndex steps, which bypass the log:
1. "If the leader has not yet marked an entry from its current term committed,
   it waits until it has done so."
2. "The leader saves its current commit index in a local variable readIndex."
3. "It issues a new round of heartbeats and waits for their acknowledgments
   from a majority of the cluster."
4. "The leader waits for its state machine to advance at least as far as the
   readIndex."
5. "Finally, the leader issues the query against its state machine and replies
   to the client with the results."

The `stale-leader` demo ([ADR-0013](0013-checkquorum.md)) already cuts a
leader off alone. With a reader on its side and a writer on the other, it is
the dissertation's example.

## Decision

### Reading the state machine

1. **A key-value view of the applied commands.** A command `k=v` sets key `k` to
   `v`; the value of a key is the last applied command that set it, or none.
   Every command the demos send already has this form, so the state machine
   does not change; only a query is added. A command without `=` (such as the
   no-op) sets nothing.

### The protocol

2. **Two messages, beside `ClientRequest` and `ClientReply`:**
   - `ClientQuery(sequence, key, mode)` from a client to a server;
   - `QueryReply(sequence, answered, value, index, leaderHint)` back, where
     `index` is the applied index the answer was read at.
3. **Two read modes (`ReadMode`), chosen per client:**
   - **`LOCAL`:** a leader answers at once from its own state machine. Fast, and
     stale when the leader has been superseded without knowing it.
   - **`READ_INDEX`:** the dissertation's five steps. Linearizable.

   A non-leader refuses a query in both modes, with its leader hint, as it
   refuses a command. Followers do not serve reads.
4. **Confirming leadership needs an echo.** A reply proves that a follower still
   accepts this leader only if it answers a heartbeat sent *after* the read
   arrived. With jitter, replies can overtake each other, so the leader must
   know which heartbeat a reply answers. `AppendEntries` and `AppendReply` gain
   a `probe` number: the follower copies it into its reply.
   - The leader numbers its probe rounds. A new `READ_INDEX` query starts a
     round and a heartbeat to every peer at once; while queries wait, every
     `AppendEntries` carries the latest round.
   - A reply in the leader's term that echoes round `r` confirms every waiting
     query of round `r` or earlier, refusals included (a refusal still accepts
     the leader, as CheckQuorum already counts it).
   - **Corrected in v1.14:** only a refusal for a missing entry accepts the
     leader. A refusal of an earlier term's request echoed its round too, in
     the follower's newer term; since rounds restart after a crash, that echo
     could reach the same server leading again and confirm a round of the new
     term with a reply to a message sent before the crash. Such a refusal now
     echoes no round. It needs a message delayed past a recovery and an
     election, which no committed plan produces: two golden traces changed in
     print only, and no dataset changed.
   - A query is answered once a majority, counting the leader, has confirmed it.
     The leader applies synchronously, so step 4 holds at once.
   - Without waiting queries the probe is 0, and a message with probe 0 prints
     exactly as before, so every earlier trace and dataset is unchanged.
5. **A leader that steps down refuses its waiting queries,** with the new leader
   as its hint if it knows one, so their clients retry at once. A crash simply
   loses them; the clients time out.

### Clients

6. **`RaftClient` gains reads.** An operation `?k` reads key `k`; every other
   operation is a write, as before. Writes must still be distinct strings;
   reads may repeat.
   - A read is retried on a refusal or a timeout in every mode, always with a
     new sequence number: it changes nothing, so it needs no session, and even
     an at-most-once client may repeat it.
   - Its answer is observed as `QueryAnswered(key, value, index, mode,
     invokedAt, attempts)`, where `invokedAt` is the tick of its first
     request.
   - Each client has one read mode; a client without reads behaves exactly as
     before.
   - **A scenario can hand a client an operation at a tick,** as input
     (`ClientCommand`), the way it hands commands to servers. The client queues
     it behind any operation in progress and performs it over the network. So a
     scenario decides *when* a user asks; the client decides how.
7. **Several clients at once.** `RaftCluster.withClients` already takes any
   number. The demo has a writer and a reader on separate nodes.

### Checking linearizability

8. **A stale read** is a read served at an index below the log index of a write
   whose client observed its completion at an earlier tick than the read's
   `invokedAt`. (A write's index is its first execution.) A read that sees
   everything acknowledged before it began is linearizable for this store:
   every server applies the same log, so a prefix of it is a state the system
   was in. One class in `consensus` computes every read's outcome from the
   trace, for the monitor and for the metrics alike.
9. **Two monitor checks:**
   - an answered read's value equals the key's value in the committed log at the
     read's index;
   - a `READ_INDEX` read is never stale.

   A `LOCAL` read may be stale; that is measured, not a violation.

### The demo and the measurements

10. **A demo, `stale-read`,** that makes the dissertation's example happen.
    - Five servers, a writer on n6, and a reader on n7.
    - At t=40 the writer writes `x=1`; at t=60 the reader reads `x`, which
      also teaches it who leads.
    - At t=80 (or the first tick after with a leader) the leader and the reader
      are cut off from the rest, as `stale-leader` cuts the leader off alone.
      One tick later the writer is handed `x=2`; its first try goes to the old
      leader, times out, and moves on until the new leader takes it.
    - One tick after the writer observes `x=2` completed, the reader is handed
      a second read of `x`, which goes to the old leader it knows. If `x=2` has
      not completed by t=200, the reader reads at t=201 anyway.
    - The network heals at t=260; the run ends at t=400.
    - If leadership changed between the first read and the cut, the reader's
      guess is not the cut-off leader, and its second read starts elsewhere.
    - Expected: `LOCAL` without CheckQuorum, the old leader answers `x=1`, a
      stale read. `READ_INDEX`: the old leader cannot confirm, so the read
      times out, keeps retrying on its side, and is answered after the heal
      with `x=2`. With CheckQuorum the old leader may already have stepped down
      and refuse; whether it has depends on timing.

    It runs in both modes and the four PreVote/CheckQuorum configurations
    (`stale-read-local`, `stale-read-read-index-checkquorum`, and so on), on any
    cluster of at least three servers (ADR-0015, ADR-0017), and from the
    command line as `stale-read local|read-index`.
11. **Read metrics, as optional columns.** A plan line `metrics reads` adds
    three columns, only then:
    - `client_reads`: reads answered;
    - `stale_reads`: answered reads that were stale (item 8);
    - `read_ticks`: the ticks from invocation to answer, summed over answered
      reads.
12. **A pre-registered experiment (EXP-0022)** over the two modes, PreVote and
    CheckQuorum, and message loss.

## Alternatives

- **Reads through the log** (append a read entry and answer when it is applied).
  Linearizable and simple, but every read costs a log entry and a commit; the
  dissertation recommends ReadIndex instead. It is the baseline ReadIndex is
  compared against in the text, not a mode here.
- **Lease-based reads** (§6.4.1): answer without messages while a lease based on
  clocks holds. Its safety rests on a bound on clock drift; here every node
  shares one logical clock, so the bound holds by construction and an
  experiment could not show the lease's risk.
- **Follower reads** (a follower asks the leader for a readIndex). They spread
  load, which this model does not measure.
- **Count any reply after the read arrived, without an echo.** With jitter, a
  reply that arrives late can answer a heartbeat sent before the read. A test
  can build that case; the echo rules it out.
- **A separate probe message** instead of a field. A follower would have to
  treat it exactly like a heartbeat, which duplicates the heartbeat rules.
- **Read metrics inside `metrics clients`.** EXP-0020's datasets would change
  format.

## Consequences

- `RaftMessage.AppendEntries` and `AppendReply` gain a field that prints only
  when it is not 0. `RaftNode` gains query handling and probe rounds;
  `RaftClient` gains reads; `RaftInvariants` gains two checks.
- New types: `ClientQuery`, `QueryReply`, `ReadMode`, and `QueryAnswered`.
- `Metric` gains a group of read metrics, and plans gain `metrics reads`.
- **Limits:** reads only at the leader; no lease reads; one read mode per
  client; no clients in the laboratory.

## Validation

- **Server:** both modes at a leader and a non-leader; the no-op wait; rounds
  confirmed by echoes only, refusals included; a late reply to an old round
  ignored; waiting queries refused on a step-down; probe 0 printing as before.
- **Client:** reads mixed with writes, retries, and the `QueryAnswered`
  observation.
- **Monitor:** hand-built traces with a wrong value and a stale linearizable
  read, which it must catch.
- **Demo:** a golden master checked by hand in both modes, and both modes over
  seeds and configurations.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0016](0016-client-retries-and-deduplication.md) (clients),
[ADR-0013](0013-checkquorum.md) (the stale-leader scenario), and
[ADR-0011](0011-experiment-runner.md) (metrics). Source: Ongaro 2014, §6.4.

Later (2026-11-03): for a client that tracks the highest index it has seen
([ADR-0036](0036-reads-that-follow-what-a-client-has-seen.md)), a leader that
has applied less than that index serves a `local` query by ReadIndex instead of
answering it at once.

## Implementation notes (2026-10-21)

The decision stands. Details the code (`f338746`) adds:

- **Waiting reads** live in two lists on the leader, `awaitingCommit` and
  `awaitingConfirmation`, of a small private class with the round, the read
  index, and the peers that confirmed it. Both are volatile.
- **Rounds:** `probeRound` only grows within an incarnation; every
  `AppendEntries` carries the latest round while any read waits, so later
  heartbeats can confirm a read whose first round was lost.
- **Step 4** is checked, not assumed: the leader applies as it commits, and
  answering below the read index would throw.
- **`Reads`** judges reads incrementally (`accept`), so the monitor reports in
  trace order and the metrics reuse the same definition. **`KeyValue`** is the
  shared key-value view.
- **A stepping-down leader refuses with no hint.** It steps down on seeing a
  higher term, before any message from its successor, so it never knows one
  yet; the mutation probe showed the hint was always empty (item 5 allowed it).
- **`RaftClient`** keeps `commands()` as the writes only, so the v1.5 client
  metrics are unchanged; `operations()` lists everything.
- **Catalog:** `stale-read-local` and `stale-read-read-index` in the four
  configurations, on any cluster of at least three servers and any latency.
- **Result:** [EXP-0022](../06-experiments/EXP-0022-stale-reads.md). No stale
  `READ_INDEX` read; `LOCAL` stale whenever the designed story happened without
  CheckQuorum; CheckQuorum prevented stale reads by a timing margin.
