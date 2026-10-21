---
title: "ADR-0016 — Client retries with deduplication (v1.5)"
type: adr
status: accepted
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# ADR-0016 — Client retries with deduplication (v1.5)

## Context

The owner chose v1.5 together with v1.4 (2026-10-21): "go ahead with the two
candidates". The second candidate was client retries with deduplication, that
is, exactly-once commands.

Today a client command is scenario *input*
([ADR-0009](0009-replication-recovery-partitions.md)): the scenario hands a
`ClientCommand` to a node at a tick of its choosing.
- **The scenario is omniscient.** It aims at the current leader by reading the
  cluster, which no real client can do.
- **Nothing replies.** A non-leader observes `CommandRejected`, but no client
  hears it, and nobody acknowledges an applied command.
- **Nothing retries.** EXP-0015's cut-off leader lost 1–3 commands with
  CheckQuorum and refused the rest. A real client would retry the refused ones
  elsewhere, and the unanswered ones after a timeout.

Retrying alone is not safe. Ongaro's dissertation, §6.3 (pp. 69–71):
- "As described so far, Raft provides at-least-once semantics for clients; the
  replicated state machine may apply a command multiple times." A leader may
  commit an entry and crash "before responding to the client". The client then
  "resubmits the command to the new leader, which in turn appends the command
  as a new entry in its log and also commits this new entry".
- The remedy: "each client is given a unique identifier, and clients assign
  unique serial numbers to every command. Each server's state machine maintains
  a session for each client."
- "Commands take effect instantaneously and exactly once according to their
  first appearance in the Raft log, since any subsequent appearances are
  filtered out by the state machines."

## Decision

### A client is a node on the network

1. **`RaftClient`** (in `consensus`) is a `NodeBehavior` on its own node, linked
   to every server like any other node. Its requests and the replies can be
   delayed, lost, cut by a partition, or sent to a crashed server. It is not a
   member: it never votes, and majorities count servers only.
2. **`RaftCluster` takes clients.** A new constructor names the client nodes and
   their behaviors; every other topology node is a member. `members()`,
   `logs()`, `converged()`, and the monitors see members only, as before.
   Clusters without clients are built exactly as before.

### The protocol

3. **Two messages.** They are not `RaftMessage`s, because they carry no term:
   - `ClientRequest(sequence, command)` from a client to a server; the client
     is the envelope's source;
   - `ClientReply(sequence, applied, leaderHint)` back.
4. **A leader** appends `LogEntry(term, command, request)`, where the request is
   `RequestId(client, sequence)`, and replicates it like any entry. A
   **non-leader** replies `applied = false` with the leader it knows (or none),
   and appends nothing.
5. **Only the leader that received a request answers it.** When a leader applies
   an entry of its own current term that carries a request (an entry it
   appended itself), it replies `applied = true`. A later leader that commits
   the entry has no connection to that client and stays silent. This is how a
   real server answers over the connection a request came in on, and it is what
   makes the dissertation's case possible: an entry committed with no reply.

### Deduplication in the state machine

6. **A session per client:** the set of sequence numbers already executed for
   it, part of the state machine. Applying an entry whose request is in its
   client's session:
   - executes nothing (the command is not added to the state machine);
   - observes `EntryApplied` as for any entry, with its request and
     `duplicate = true`, so applied indexes stay contiguous for the monitors and
     the timeline;
   - still lets the leader that appended it reply `applied = true`.

   (Revised before the code: the first version of this ADR observed a separate
   `DuplicateIgnored` after `EntryApplied`. One observation per applied index
   lets the monitor judge each one on its own.)

   A set, not the latest number alone: then only a true repeat is filtered,
   whatever order requests reach the log in.
7. **Sessions are rebuilt, not stored.** Like the state machine, they are
   volatile and rebuilt by applying the log again after a recovery. Every server
   applies the same log in the same order, so all make the same decisions. With
   a fixed set of clients no session ever expires, so the dissertation's expiry
   problem does not arise.
8. **Entries without a request** (scenario input, no-ops) are never filtered.
   `LogEntry` and `EntryApplied` print exactly as before when they carry no
   request, so every earlier trace and dataset is unchanged.
9. **`converged()` compares the applied index, not the state machine's size,**
   with the log length. With an ignored duplicate the two differ; without one
   they are equal, so earlier results do not change.
10. **A new monitor check:** a request is executed at most once per node
    incarnation, and ignored as a duplicate only after it was executed. A
    recovery resets the record, because the node applies its log again.

### The client's policy

11. **One request outstanding,** commands in order, from a given start tick. The
    client's first guess at the leader is the first server. Then:
    - `applied = true` for the current command (by any of the sequence numbers
      it used for it): it records completion and sends the next command;
    - `applied = false` from the server it last asked: it tries the hint, or the
      next server in order when there is none;
    - no answer within its retry timeout: it tries the next server in order.

    Answers to earlier requests, and refusals from servers it is no longer
    waiting on, are ignored.
12. **Three modes,** so one scenario shows both the problem and the fix:
    - **at-most-once:** never retries; a refusal or a timeout abandons the
      command;
    - **at-least-once:** retries with a *new* sequence number each time, so the
      cluster cannot tell a retry from a new command;
    - **exactly-once:** retries with the *same* sequence number, so the
      sessions filter any second appearance.
13. **A client's commands are distinct strings,** so an execution can be traced
    to the command the client meant.
14. **Client observations:** `CommandCompleted(command, attempts)` and
    `CommandAbandoned(command)`.

### The demo and the measurements

15. **A demo, `client`,** that makes the dissertation's case happen on purpose.
    - Five servers and a client sending six commands from t=40.
    - At the first tick at which a majority of servers stores the third command,
      the scheduled crash takes the leader down one tick later, before the
      followers' acknowledgements reach it.
    - By the election restriction, the new leader must hold that entry, so it
      commits it without replying. The client times out and retries.
    - In at-least-once mode the third command is then executed twice; in
      exactly-once mode the second copy is ignored; in at-most-once mode the
      client abandons a command that was in fact executed.

    It runs in the three modes and the four PreVote/CheckQuorum configurations
    (`client-exactly-once-prevote`, and so on), and on any cluster of at least
    three servers (ADR-0015). If no majority stores the third command by t=150,
    the leader at that tick, if any, crashes at t=151.
16. **Client metrics, as optional columns.** A plan line `metrics clients` adds
    five columns to the run table and the summary, only then, as `cluster`
    lines do (ADR-0015):
    - `client_commands`: commands the clients meant to send;
    - `client_requests`: requests sent, retries included;
    - `client_completed`: commands acknowledged with `applied = true`;
    - `client_executed`: commands executed at least once;
    - `client_duplicates`: executions beyond the first, summed over commands.

    Executions are counted on distinct log indexes with an `EntryApplied` that
    carries a request and is not a duplicate. A `chart` line may name a
    client metric only in a plan that measures clients.
17. **A pre-registered experiment** over the three modes and message loss.

## Alternatives

- **Keep the scenario as the client.** No network change, but replies could not
  be lost, so the case the dissertation describes could not happen.
- **Let any leader answer on apply.** Simpler, but a new leader would answer a
  request it never received, and the duplicate would rarely appear.
- **Filter when a request arrives, not when it is applied.** A leader cannot
  know whether an earlier copy still pending in its log will commit. Only the
  state machine, applying the log in order, can decide.
- **The latest sequence number per client, as in the dissertation's simplest
  form.** Correct for a client with one request outstanding and rising numbers.
  The set is as simple, and it stays exact even if requests reach the log out
  of order.
- **A `RaftConfig` flag for deduplication.** It would double the scenario
  catalog again. The client modes show both sides with one server
  implementation.
- **The request inside the command text** (such as `n6#3 x=1`). No new field,
  but the state machine would parse protocol data out of user data.
- **New metric columns always.** Every committed dataset would change format.

## Consequences

- `LogEntry`, `EntryApplied`, `RaftNode`, `RaftCluster`, and `RaftInvariants`
  change. Entries and clusters without clients behave and print as before.
- New types: `RaftClient`, `ClientRequest`, `ClientReply`, `RequestId`,
  `CommandCompleted`, and `CommandAbandoned`.
- `Metric` gains a group of client metrics, and plans gain `metrics clients`.
- The laboratory and lab scripts get no clients in v1.5.
- **Limits:** one request at a time per client; replies carry no result (the
  state machine is a list of commands, so even an idempotent assignment shows
  up twice when executed twice); no read-only queries; no session expiry; the
  client knows the servers from the start.

## Validation

- **Server:** the session rule, replies only from the leader that appended,
  hints from non-leaders, sessions rebuilt after recovery, and the new monitor
  check (including a broken session it must catch).
- **Client:** each mode's reaction to success, refusal with and without a hint,
  timeouts, and stale answers.
- **Demo:** a golden master checked by hand in at-least-once and exactly-once
  modes, and the three modes over seeds.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0009](0009-replication-recovery-partitions.md) (client input),
[ADR-0011](0011-experiment-runner.md) (metrics), and
[ADR-0015](0015-cluster-shapes-in-plans.md) (optional columns, clusters).
Source: Ongaro 2014, §6.3.

## Implementation notes (2026-10-21)

The decision stands, with the one revision recorded in item 6. Details the
code (`624c599`) adds:

- **`RaftCluster.withClients`** is a factory method: a fourth constructor
  argument would have clashed by erasure with the initial-logs constructor.
  Each client must name exactly the members as its servers.
- **The client's matching rules:** a success counts for the current command by
  any sequence number it used for it; a refusal counts only from the server the
  client last asked, for its latest number. The first guess is the first
  server; after a success the guess is the answering leader.
- **The client refuses to recover** from a crash: it keeps nothing on disk. No
  scenario crashes it.
- **`RaftNode.appliedIndex()`** is new; `converged()` uses it.
- **Catalog:** the three modes in the four configurations, on any cluster of at
  least three servers; the client runs on the node after the servers.
- **Metrics:** `Metric.Group.CLIENTS`; `ExperimentRunner.metrics(plan)` decides
  the columns. Executions are counted per distinct log index, then per client
  and command text.
- **Result:** [EXP-0020](../06-experiments/EXP-0020-client-retries.md).
  Exactly-once had no duplicate in 240 runs, at-least-once ran 149 commands
  again, and the two sent identical traffic. Under loss the demo's crash often
  missed the third command (the deadline path in item 15), which the
  pre-registration overlooked.
