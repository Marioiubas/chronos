---
title: "ADR-0023 — Session expiry: registered clients, the log's time, and faults at fixed ticks (v1.12)"
type: adr
status: accepted
created: 2026-10-22
updated: 2026-10-24
tags: [chronos]
---

# ADR-0023 — Session expiry: registered clients, the log's time, and faults at fixed ticks (v1.12)

## Context

The owner chose six candidates after v1.11, in order ("okay go ahead 1-6 in
order"). This is the first: session expiry (Ongaro 2014, §6.3), and client
scenarios whose faults do not depend on the clients' progress.

Since v1.5 a server keeps a session for every client it has seen, for ever
([ADR-0016](0016-client-retries-and-deduplication.md), item 7). That was safe
because the clients were fixed. It is also why a session can only grow, and
nothing in the laboratory shows what the dissertation says happens when
sessions must go.

Ongaro's dissertation (the copy read for ADR-0016, PDF SHA-256 `c9b8a814…`):
- §6.3, p. 71: "Unfortunately, sessions cannot be kept forever, as space is
  limited. The servers must eventually decide to expire a client's session,
  but this creates two problems: how can servers agree on when to expire a
  client's session, and how can they deal with an active client whose session
  was unfortunately expired too soon?"
- §6.3, p. 71: "session expiry must be deterministic, just as normal state
  machine operations must be. One option is to set an upper bound on the
  number of sessions and remove entries using an LRU (least recently used)
  policy. Another option is to expire sessions based on an agreed upon time
  source. In LogCabin, the leader augments each command that it appends to the
  Raft log with its current time. [...] Live clients issue keep-alive
  requests during periods of inactivity, which are also augmented with the
  leader's timestamp and committed to the Raft log, in order to maintain their
  sessions."
- §6.3, pp. 71–72: allocating a session for any unknown client "would risk
  duplicate execution of commands that were executed before the client's
  previous session was expired. [...] When a client first starts up, it can
  register itself with the cluster using the RegisterClient RPC. [...] If a
  state machine encounters a command with no record of the session, it does
  not process the command and instead returns an error to the client.
  LogCabin currently crashes the client in this case".
- Figure 6.1, p. 67: `RegisterClient` takes no arguments, appends a register
  command, allocates the session when it applies, and returns the client's
  identifier: "the log index of this register command can be used".
  `ClientRequest` step 3 replies `SESSION_EXPIRED` "if no record of clientId".

The second half of the candidate comes from EXP-0020 and EXP-0022. The
`client` demo crashes the leader once the client's third command reaches a
majority, and `stale-read` cuts off the leader once the writer's first write
has committed. Under loss the clients are slower, so the planned fault often
came late, at a deadline, or not at all. EXP-0020's H3 and H4 and EXP-0022's
H2 were not supported for that reason, not because of the protocol.

## Decision

### Clients that register (§6.3, Figure 6.1)

1. **A session policy.** `ClientPolicy` gains a `SessionPolicy`: none (the
   v1.5 client, which never registers), or registration with a keep-alive
   interval (0 for none) and what to do after an expiry (item 9).
2. **Registration.** A registering client first sends
   `RegisterClient(sequence)`, retried like a write, in every mode and with a
   new number each attempt: to the hint or the next server after a refusal,
   and to the next server after a timeout. A leader
   appends a register entry, `LogEntry(term, register, RequestId(client,
   sequence))`. When it applies, every server opens a session for the client
   whose identifier is the entry's index (Figure 6.1). The leader that
   appended it answers `RegisterReply(sequence, session, leaderHint)`; a
   refusal carries session 0. The client keeps the session of the first
   success, observes `SessionOpened`, and starts its operations only then.
   - A retried registration can append a second register entry; the client
     never uses that session, and it expires like any idle one. Figure 6.1
     does not filter registrations either.
3. **Requests name their session.** `ClientRequest` and `RequestId` gain a
   session, 0 for an unregistered client, printed only when set. A request's
   identity is its client, session, and sequence number.
4. **No record, no execution.** A request in a session the server has no
   record of (never opened, or expired) is not executed when its entry
   applies. It is observed as expired, and the leader that appended it answers
   `ClientReply(..., applied=false, expired=true)`: Figure 6.1's
   `SESSION_EXPIRED`, printed only when set.
5. **Unregistered clients are unchanged.** A client without a session policy
   keeps the implicit v1.5 session, keyed by its node, which never expires.
   Every earlier scenario, fixture, and dataset stays as it was.

### Expiry by the log's time (§6.3, LogCabin)

6. **Opt-in `RaftConfig.sessionTimeout`, in ticks; 0 means never.** When it is
   above 0, a leader stamps every entry it appends with its current tick:
   `LogEntry.time`, printed only when set. Committing the entry commits its
   time, so every server sees the same times: the agreed time source.
7. **Expiry as entries apply.** Before applying an entry with time `T`, a
   server expires every registered session whose last activity is earlier
   than `T − timeout`, and observes `SessionExpired(index, client, session)`.
   A session's last activity is the time of the latest applied entry in it: its
   registration, a request (a duplicate included), or a keep-alive.
   - Time moves in the state machine only with the log. While nothing is
     appended, nothing expires.
   - The same entries, times, and order give the same expiries on every server.
8. **Keep-alives.** A registered client with a keep-alive interval sends, each
   time that interval passes with nothing outstanding, a request with the
   reserved command `keepalive` in its session. It is appended and committed
   like a write. Applying it changes nothing but the session's activity, and
   the metrics do not count it as a command. It is not retried: if it is
   refused, or unanswered by the next interval, the client only moves its
   guess at the leader (to the hint, else the next server).
   - **Corrected before v1.19 (2026-10-24):** a keep-alive's number holds the
     floor that a client with a window above 1 sends with its writes
     ([ADR-0022](0022-client-features.md), item 3), until a success answers it
     or the server it went to refuses it. Before, a write could overtake a
     keep-alive under jitter and make every server ignore the keep-alive as a
     duplicate it had never executed (`RaftClusterTest`). A lost keep-alive is
     never answered, so its number stays the floor for the rest of the
     session.
9. **After an expiry.** A client that is told its session expired observes
   `SessionLost` and, by its policy, either:
   - **stops:** abandons every operation outstanding or waiting, and any it is
     handed later (LogCabin crashes the client); or
   - **registers again:** opens a new session and resends its outstanding
     operations in it with new numbers. A command that ran before the expiry
     may run a second time. This is §6.3's risk, taken by the client and
     measured, not prevented.
10. **Snapshots keep registered sessions:** identifier, executed numbers,
    floor, and last activity. Implicit sessions are kept as before.

### Checks and measurements

11. **The monitor** gains two checks:
    - a server never executes a request in a session it has expired;
    - every server that applies an index expires the same sessions there.
    The exactly-once check stays per request. A resend in a new session is a
    new request, so a command run twice that way is a client-visible duplicate
    (`client_duplicates`), not a monitor violation.
12. **`metrics expiry`**, four columns: `registrations` (sessions opened),
    `sessions_expired`, `expired_replies` (answers saying expired), and
    `sessions_live` (the most registered sessions open on any server at the
    end).

### Faults at fixed ticks

13. **New client scenarios schedule every fault and every input at a fixed
    tick,** never at a point in a client's progress. Then all arms of an
    experiment, and all loss levels, face the same faults at the same times. The
    `client` and `stale-read` demos keep their designs, because their datasets
    are committed; their records already say so.
14. **The `sessions stop|reregister` demo** (the policy of the client cut off;
    `expiry=T` sets the timeout):
    - five servers;
    - a steady client n6 that registers at t=40 and keeps alive every 20
      ticks, so that time moves in the log;
    - a client n7 that registers at t=40, writes `x=1` to `x=5`, keeps alive
      every 20 ticks, and is handed `y=1` at t=117 and `z=1` at t=260;
    - visitors n8 to n11 that register at t=40, 60, 80, and 100, write three
      commands each, and go quiet;
    - n7 cut off from every server from t=120 to t=220; the run ends at t=400.

    Without jitter, `y=1` reaches the leader before the cut and runs, and its
    answer is dropped after it. n7 retries until the heal. After the heal, a
    timeout shorter than its silence finds n7's session expired.
15. **The catalog** has `sessions-stop` and `sessions-reregister` in the eight
    configurations. Cluster lines take `expiry=T`, as they take `snapshot=N`.

### The laboratory

16. The header and the command line take `expiry=T`. With a timeout, lab
    clients register, keep alive every half timeout, and stop on an expiry, so
    cutting a client off for longer than the timeout shows it.

### The experiment

17. **EXP-0027, pre-registered:** both policies, timeouts 0, 60, and 150,
    without and with jitter and loss, on held-out seeds.

## Alternatives

- **An LRU bound on the number of sessions** (§6.3's other option). It needs
  no clock, but it expires an active client whenever enough others arrive.
  Not chosen: a time bound shows the "expired too soon" problem with a fault
  the laboratory already models, a partition.
- **Each server expiring by its own clock.** Servers would disagree, and their
  state machines would diverge: exactly what §6.3 warns against. There is one
  logical clock here anyway, until v1.13 gives nodes clocks that drift.
- **Opening a session for any unknown client.** This is the unsafe option §6.3
  rejects. A client that registers again shows the same risk, as its own
  choice.
- **A counter for session identifiers.** The register entry's index is already
  unique and agreed (Figure 6.1).
- **A periodic time entry from the leader,** so that time moves without
  clients. The dissertation describes keep-alives instead; the demo's steady
  client provides them.
- **Expiring implicit sessions too.** It would change every earlier scenario.
  Implicit sessions stand for v1.5's clients, which never registered.
- **Moving the `client` and `stale-read` faults to fixed ticks.** Their
  committed datasets would no longer regenerate, and their records would
  describe experiments that no longer exist.

## Consequences

- New types: `SessionPolicy`, `RegisterClient`, `RegisterReply`,
  `RegisteredSession` (a snapshot's copy), the server's `SessionExpired`, and
  the client's `SessionOpened` and `SessionLost`. `LogEntry` gains a
  time; `RequestId`, `ClientRequest`, and `ClientReply` gain a session or an
  expiry flag; `EntryApplied` gains the expired outcome; `Snapshot` gains
  registered sessions; `RaftConfig` gains the timeout; `ClusterShape`, the
  command line, and the lab header gain `expiry=T`. Each prints as before
  when unset.
- `Sessions` keeps registered sessions beside implicit ones and applies expiry.
- `Metric` gains a group; plans gain `metrics expiry`.
- **Limits:**
  - one logical clock, so no clock skew between leaders;
  - no LRU bound; (An opt-in bound since
    [ADR-0030](0030-sessions-continued.md).)
  - expiry happens only as entries apply;
  - registrations are not deduplicated; (Since
    [ADR-0030](0030-sessions-continued.md), for clients with `retried`, while
    their session is open.)
  - keep-alives are not retried, so under loss a client that is alive can
    still lose its session when several in a row go astray: §6.3's "expired
    too soon". The demo keeps alive every 20 ticks against a default timeout
    of 60, which leaves little margin (found in development runs); (Retried,
    as an option, since ADR-0030.)
  - responses are not stored (writes have none), so a request below the floor
    is answered as applied, as in v1.11.

## Validation

- **Server:** registration and its reply; requests in a live, an expired, and
  an unknown session; expiry at the right entry on two servers alike;
  keep-alives; snapshots with registered sessions.
- **Client:** registration before operations, retries, keep-alives, stopping,
  and registering again.
- **Monitor:** hand-built traces of a request executed in an expired session,
  and of two servers expiring different sessions at one index.
- **Demo:** golden masters checked by hand for both policies and a timeout of
  60; all arms over seeds and configurations.
- **Laboratory:** the header, the clients' registration, and an expiry in the
  view.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0016](0016-client-retries-and-deduplication.md) (sessions),
[ADR-0022](0022-client-features.md) (client policy, floors), and
[ADR-0020](0020-snapshots-and-log-compaction.md) (snapshots); follows the
method lesson of [EXP-0020](../06-experiments/EXP-0020-client-retries.md) and
[EXP-0022](../06-experiments/EXP-0022-stale-reads.md). Source: Ongaro 2014,
§6.3 (pp. 71–72) and Figure 6.1 (p. 67).
