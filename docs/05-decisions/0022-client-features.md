---
title: "ADR-0022 — Client features: several requests in flight, follower reads, clients in the laboratory (v1.11)"
type: adr
status: accepted
created: 2026-10-22
updated: 2026-10-28
tags: [chronos]
---

# ADR-0022 — Client features: several requests in flight, follower reads, clients in the laboratory (v1.11)

## Context

The last of the four milestones the owner chose after v1.7 ("lets do 1 through
4 in order"): client features. Three limits recorded by earlier decisions:
- **One request at a time.** A `RaftClient` waits for each operation before
  sending the next ([ADR-0016](0016-client-retries-and-deduplication.md), item
  11).
- **Reads only at the leader.** Followers refuse queries
  ([ADR-0018](0018-read-only-queries.md), item 3), and every `READ_INDEX`
  query starts its own probe round at the leader.
- **No clients in the laboratory** (ADR-0016 and ADR-0018, Consequences).

Ongaro's dissertation (PDF SHA-256 `c9b8a814…`, the copy read for ADR-0016):
- §6.3, p. 71: "This approach also generalizes to allow concurrent requests from
  a single client. Instead of the client's session tracking just the client's
  latest sequence number and response, it includes a set of sequence number and
  response pairs. With each request, the client includes the lowest sequence
  number for which it has not yet received a response, and the state machine
  then discards all responses for lower sequence numbers."
- §11.1.2, pp. 149–150: "If a client pipelines multiple requests, Zab guarantees
  that they are committed in order (if at all); this property is called FIFO
  client order." Raft could too, "However, some extra care would be required to
  prevent network and client retries from reordering the client's commands to
  leaders."
- §6.4, p. 73: "Followers could also help offload the processing of read-only
  queries", but "a partitioned follower might not receive any new log entries
  from the leader for long periods of time, or even if a follower received a
  heartbeat from a leader, that leader might itself be deposed and not yet know
  it. To serve reads safely, the follower could issue a request to the leader
  that just asked for a current readIndex (the leader would execute steps 1–3
  above); the follower could then execute steps 4 and 5 on its own state
  machine for any number of accumulated read-only queries."
- §11.7.1, p. 164: optimizations that reduce the leader's role aim to "more
  evenly balance load between the servers".

## Decision

### Several operations in flight (§6.3)

1. **A client policy value.** `ClientPolicy(mode, readMode, home, window,
   start, timeout)` gathers how a client works: the retry mode (ADR-0016), the
   read mode (ADR-0018), the server it reads at first (follower reads only,
   item 7), how many operations it keeps outstanding, when it starts, and its
   retry timeout. The existing `RaftClient` constructors build a policy with a
   window of 1 and no home.
2. **A window.** A client keeps up to `window` operations outstanding, reads
   and writes alike, starting them in order. Each is retried on its own, by the
   ADR-0016 rules: a refusal from the server it went to sends it to the hint or
   the next server, and a timeout to the next server. The guess at the leader
   is shared. Each slot has its own retry timer, `request-1` to `request-W`; a
   client with a window of 1 keeps the one timer `request` and behaves and
   prints exactly as before.
3. **An acknowledged floor.** A client with a window above 1 sends, with each
   write, the lowest sequence number among its writes that have no success
   reply yet: `ClientRequest(sequence, command, floor)`. The leader copies the
   floor into the entry's `RequestId(client, sequence, floor)`. Floor 0 means
   none, and prints as before; a client with a window of 1 sends none. A
   request's identity stays its client and sequence number: two copies of one
   request may carry different floors.
   - **Corrected before v1.19 (2026-10-24):** a registered client's
     keep-alives ([ADR-0023](0023-session-expiry.md), item 8) go through the
     log with numbers of their own, so the floor counts them too: it is the
     lowest number, write or keep-alive, without an answer (Ongaro 2014, §6.3,
     p. 71: "the lowest sequence number for which it has not yet received a
     response"). A keep-alive's number holds the floor until a success
     answers it, or a refusal comes from the server it went to, which appended
     nothing; it is never sent again. Before, a write sent while a keep-alive
     was on its way could overtake it under jitter; applying the write raised
     the floor past the keep-alive's number, and every server then ignored the
     keep-alive as a duplicate it had never executed, which the monitor
     reported. Found by the v1.19 planner (seed 42, jitter 4, a window of 2;
     `RaftClusterTest`). Only clients with a window above 1 send floors, and
     no packaged fixture or committed dataset has a registered one.
4. **A session keeps a floor.** A client's session is a floor and the numbers
   executed at or above it. A request below the floor, or already executed, is
   a duplicate, ignored as in ADR-0016 (item 6). After an entry applies, the
   session's floor rises to the entry's floor, and smaller numbers are
   forgotten.
   - **Why that is safe:** a number below the floor had a success reply (or,
     for a keep-alive, a refusal from where it went; corrected before v1.19), which
     a leader sends only after applying that request's entry. The client sent
     the later request after that reply, so its entry comes after the earlier
     one in every log, and every server has executed the earlier one before it
     forgets it.
   - Snapshots keep each session's floor. A session prints as before, with the
     floor in front when there is one: `n6:<5,5-7`.
5. **No FIFO client order.** Writes in flight may execute in another order than
   their client issued them: jitter reorders messages, and a lost request is
   retried after later ones. A client's earlier write can then overwrite a
   later one. This is Raft's guarantee in the dissertation; Zab's stronger one
   is not built, but measured (item 12).

### Follower reads (§6.4)

6. **A third read mode, `FOLLOWER`** (`follower`). A client in this mode sends
   each read first to its home server, and retries it as any read (the hint,
   else the next server). `ClientPolicy` requires a home in this mode and
   forbids one in the others.
7. **A follower that knows a leader serves the query** by Ongaro's steps:
   - it asks its leader for a read index with
     `RaftMessage.ReadIndex(term, read)`, named after the first query it
     serves (a client never reuses a read's number, so no other request has
     that name);
   - it keeps one request outstanding: queries that arrive meanwhile wait for
     the next request, because an index the leader chose before they arrived
     may miss writes acknowledged before them;
   - the leader treats the request like one of its own `READ_INDEX` queries
     (a commit in its term, then a probe round confirmed by a majority, steps
     1–3) and replies `ReadIndexReply(term, read, granted, readIndex)` instead
     of answering a client;
   - the follower answers each query of the request once it has applied the
     read index (step 4), from its own state machine (step 5), with its leader
     as the hint.
8. **Everyone else:** a leader serves a `FOLLOWER` query itself, as
   `READ_INDEX`; a candidate, a pre-candidate, or a follower that knows no
   leader refuses it with its hint.
9. **Refusals and losses:**
   - the leader refuses a read index when it does not lead, is transferring
     (ADR-0019), or gets a request from an earlier term; the follower then
     refuses that request's queries;
   - a leader that steps down refuses the requests still waiting, as it
     refuses its own waiting queries (ADR-0018, item 5);
   - a follower whose request has no reply within the minimum election timeout
     (a `readindex` timer) gives it up, refuses its queries, and sends a new
     request for the queries that waited;
   - a crash loses everything waiting; the clients time out.
10. **A grant stays valid** whatever happens afterwards: a majority confirmed
    the leader after the queries arrived, so the index covers every write
    acknowledged before them. A follower answers even if its leader or term
    has changed since.
11. **Checked:** a `FOLLOWER` read, like a `READ_INDEX` one, is never stale
    (ADR-0018, item 9). The answer's index is the follower's applied index.

### Measurements

12. **`metrics sessions`**, three optional columns:
    - `client_finish`: the tick at which the last client operation completed;
      empty if any was abandoned or never completed;
    - `reordered_writes`: writes whose first execution comes after the first
      execution of a write their client issued later;
    - `session_size`: the most sequence numbers one session keeps on any
      server at the end.
13. **`metrics load`**, one optional column: `busiest_messages`, the most
    messages one server sent and received.

### Demos

14. **`pipeline WINDOW`** (1, 2, 4, and 8 in the catalog): five servers and an
    exactly-once client n6 that writes `x=1` to `x=16` from t=40 with that
    window. The report gives when it finished, its reordered writes, the
    final value of `x`, and the sessions.
15. **`readers MODE`** (`read-index` or `follower`): five servers; a writer n6
    writes `x=1` to `x=4` from t=40; three readers n7 to n9, each with a
    window of 4, read `x` twelve times from t=45. In follower mode reader `i`
    reads at the server after the `i`th one (n2, n3, n4 on five servers,
    wrapping on smaller clusters). The report gives the answers, the read
    ticks, and the busiest server's messages.

Both run in the eight configurations (PreVote, CheckQuorum, and the vote
lease), on any cluster of at least three servers, and on the command line.

### The laboratory

16. **Clients in a lab setup.** `LabSetup` gains a number of clients (0 by
    default), their read mode, and their window. A script header may end with
    `clients=N`, `reads=MODE`, and `window=W`; without them there are no
    clients, so earlier scripts keep their meaning and their exact text. Lab
    clients are the nodes after the servers: exactly once, no operations of
    their own, and the maximum election timeout as retry timeout. In follower
    mode, lab client `i` reads at server `i`, wrapping around.
17. **Operations through the command control.** The lab's existing command
    action hands input to a node, and a client takes it as an operation:
    `t=60 command n6 ?x` reads `x`. A read handed to a server is refused: only
    a client reads.
18. **The view shows clients:** a row under the ring of servers, each client
    with its operations and their outcome (waiting, outstanding, done,
    abandoned, the value read), in the inspector too. Messages to and from
    clients move like the others. A client can be partitioned with the servers
    but not crashed: it does not recover (ADR-0016).

### The experiment

19. **EXP-0026, pre-registered:** the four windows under jitter and loss, and
    the two read modes under jitter and loss.

## Alternatives

- **Floors from every client.** A client with one request at a time would send
  one too, and every client trace and the sessions in snapshots would change.
  With one request outstanding the set already stays exact.
- **The floor in the request's identity.** Two copies of one request retried
  with a higher floor would look like two requests, and the monitor's
  exactly-once check would miss a duplicate.
- **FIFO client order** (Zab). The leader would have to hold back a request
  until the client's earlier ones are in its log, and retries would need the
  same care. It is more mechanism than the dissertation asks of Raft; the
  experiment measures what its absence costs.
- **One read-index request per follower query.** Simpler, but then the leader
  handles as many requests as when it serves the reads, so follower reads
  would relieve it of nothing.
- **A follower that sends every query on to the leader.** The leader would
  still answer every read.
- **A follower that answers at once from its own state.** Stale by design, as
  `LOCAL` is at the leader; EXP-0022 already measures staleness.
- **Lease-based follower reads** (§6.4.1): rest on bounded clock drift, which
  one logical clock cannot show (ADR-0018).
- **A new lab action for client operations.** The command action already hands
  input to any node.

## Consequences

- `RaftClient` gains the policy, the window, the floor, and follower reads;
  `RaftNode` gains floors in sessions, follower reads, and the leader's side of
  read-index requests; `RaftInvariants` checks follower reads.
- New types: `ClientPolicy`, `RaftMessage.ReadIndex`, and
  `RaftMessage.ReadIndexReply`. `ClientRequest`, `RequestId`, `Snapshot`, and
  `ReadMode` change, printing as before without a floor or a follower read.
- `Metric` gains two groups; plans gain `metrics sessions` and
  `metrics load`.
- The laboratory gains clients; `LabSetup`, `LabScript`, `ClusterView`, the
  canvas, the inspector, and the controller change.
- **Limits:** no FIFO client order; follower reads take more hops; the leader
  starts one probe round per request (its own queries or a follower's); no
  session expiry; clients still do not recover; no geographic latency, so a
  follower read is never nearer than the leader.
  - Later (2026-10-28): [ADR-0035](0035-servers-in-regions.md) places servers
    in regions, so a follower can be nearer than the leader; a follower read,
    which still asks the leader, is then never faster than the same read at the
    leader.

## Implementation notes

Settled while implementing, on 2026-10-22, before any result of EXP-0026 was
seen.
1. **Sessions are an object** (item 4): a package-private `Sessions` replaces
   the map in `RaftNode`, so applying an entry, taking a snapshot, and loading
   one share the floor rule. Every applied copy of a request raises the floor,
   a duplicate included: its floor was the client's when it was sent, so it is
   as safe as the first copy's.
2. **An answer may name no leader** (item 10): a follower answers a granted
   read even if it has since lost its leader, so an answered `QueryReply` may
   carry a null hint. The earlier check that an answer names its leader was
   removed for that reason, not to make a test pass.
3. **Floors for writes only** (item 3): the first version computed a floor for
   every request, a read's too. A reader with a window and no write without a
   success then failed on an empty set. The client now computes it only for a
   write; a unit test covers the reader.
4. **The readers' timeout is 40** (item 15): with the demos' 20, a follower
   read that waited for the next request took exactly 20 ticks. The retry
   timer, scheduled first, won the tie, which gave 9 spurious retries and 45
   answers for 36 reads. 40, the maximum election timeout, is longer than such
   a read without faults (ten latencies). The golden masters were made after
   the change.
5. **The stale-read demo keeps its two modes:** `StaleReadScenario.MODES` is
   `local` and `read-index`. Follower reads have their own demo, so the catalog
   gains no `stale-read-follower`.
6. **Lab clients** (item 16) start at tick 1, retry after the maximum election
   timeout, and read in follower mode at server `i` for client `i`, wrapping.
   `RaftClient` gained `outcome`, `answer`, and `requireNew`, so the view can
   show each operation and the session can refuse an operation before
   recording it.
7. **A script with clients runs only on its own size:** clients are numbered
   after the servers, so on another size they would be renamed. The catalog
   refuses such a run instead.
8. **Earlier output.** A client with a window of 1 keeps the timer `request`
   and sends no floor, so every earlier fixture and committed dataset is
   unchanged (regenerated and compared at the gate).

## Validation

- **Client:** windows of 1 and more, independent retries, the floor's value,
  and a window-1 client printing as before.
- **Server:** sessions with floors, duplicates below the floor, snapshots
  with floors; follower reads with scripted peers, batching, the step-4 wait,
  refusals, the timer, and a grant after a leader change.
- **Monitor:** a hand-built stale follower read, which it must catch.
- **Demos:** golden masters checked by hand for `pipeline 1`, `pipeline 4`,
  and both `readers` modes; all of them over seeds and configurations.
- **Laboratory:** script headers, the view's clients, controller rules, and a
  walkthrough on a virtual display.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0016](0016-client-retries-and-deduplication.md) (clients and
sessions), [ADR-0018](0018-read-only-queries.md) (reads),
[ADR-0010](0010-swing-laboratory.md) (the laboratory), and
[ADR-0011](0011-experiment-runner.md) (metrics). Source: Ongaro 2014, §6.3,
§6.4, §11.1.2, and §11.7.1.

Later (2026-10-28): its rejected alternative of a follower that answers at once
from its own state is taken up as a separate mode, `serializable`, by
[ADR-0035](0035-servers-in-regions.md); follower reads keep their meaning.
