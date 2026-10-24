---
title: "ADR-0030 — Sessions, continued: registrations not run twice, retried keep-alives, and a bound on open sessions (v1.19)"
type: adr
status: accepted
created: 2026-10-24
updated: 2026-10-24
tags: [chronos]
---

# ADR-0030 — Sessions, continued: registrations not run twice, retried keep-alives, and a bound on open sessions (v1.19)

## Context

The second of eleven milestones the owner chose after v1.17 ("okay go ahead
with candidates 1-11 in order"): sessions, continued: retried keep-alives, a
bound on open sessions, and registrations that are not run twice.

[ADR-0023](0023-session-expiry.md) registered clients, expired their sessions
by the log's time, and left three limits:
- "registrations are not deduplicated": a retried `RegisterClient` that was
  appended twice opens two sessions (item 2). In
  [EXP-0027](../06-experiments/EXP-0027-session-expiry.md), 30 of 100 lossy
  runs without a timeout had one to three such sessions;
- "keep-alives are not retried, so under loss a client that is alive can
  still lose its session": the steady client lost its session in 19 of 100
  lossy runs at a timeout of 60;
- "no LRU bound".

Ongaro's dissertation (the copy read for ADR-0016, PDF SHA-256 `c9b8a814…`):
- §6.3, p. 71: "One option is to set an upper bound on the number of sessions
  and remove entries using an LRU (least recently used) policy. Another
  option is to expire sessions based on an agreed upon time source."
- §6.3, p. 71: "session expiry must be deterministic, just as normal state
  machine operations must be."
- §6.3, p. 71: "With each request, the client includes the lowest sequence
  number for which it has not yet received a response, and the state machine
  then discards all responses for lower sequence numbers."
- §6.3, p. 71: "Live clients issue keep-alive requests during periods of
  inactivity, which are also augmented with the leader's timestamp and
  committed to the Raft log, in order to maintain their sessions."
- §6.3, p. 71: the second problem is "how can they deal with an active client
  whose session was unfortunately expired too soon?"
- §6.3, p. 72: "When a client first starts up, it can register itself with the
  cluster using the RegisterClient RPC. This allocates the new client's
  session and returns the client its identifier". ADR-0023 quotes only the
  first sentence; the second was read again for this ADR in the same copy
  (PDF SHA-256 `c9b8a814…`), under the page header 72.
- Figure 6.1, p. 67: `RegisterClient` takes no arguments; the client's
  identifier is the index of the register command (quoted in ADR-0023).

The dissertation does not say how a retried RegisterClient is told from a new
one. ADR-0023 gave the request a number only so that a client could tell one
attempt's answer from another's.

Corrected before this ADR (commit `a7892a3`, "A keep-alive on its way holds
the floor its client's writes carry"): [ADR-0022](0022-client-features.md)'s
floor counted writes only, and ADR-0023's keep-alives went through the log
with numbers of their own. A write could overtake a keep-alive under jitter,
raise the session's floor past it, and make every server ignore the
keep-alive as a duplicate it never executed. Since that correction a
keep-alive's number holds the floor until a success answers it, or until the
server it went to refuses it (then it was not appended there, and it is never
sent again). ADR-0022 and ADR-0023 say so in place. This ADR keeps that rule
and extends it to keep-alives that are sent again (item 6).

[ADR-0029](0029-clocks-continued.md) gave every server's clock a seeded drift.
Leaders stamp entries with their own readings (ADR-0023, ADR-0024), so the
log's time runs at the leader's rate, and a fast leader ages sessions faster
than the clients, whose clocks stay exact, keep them alive.

## Decision

### Registrations not run twice

1. **A registration's number is its identity.** `RegisterClient(sequence)`
   keeps its form. A client whose `SessionPolicy` is `retried` sends every
   attempt of one registration with the number of the first; registering
   again after an expiry is a new registration, with a new number. A real
   client would choose a unique nonce for its registration; the client's node
   and this number play that role here.
2. **A session remembers its registration.** Each registered session keeps the
   number of the registration that opened it. Applying a registration entry
   whose client and number match an open session's opens nothing:
   - it is observed as a duplicate (`EntryApplied[..., duplicate=true]`);
   - it is activity in that session, like a duplicate request (ADR-0023,
     item 7);
   - the leader that appended it answers `RegisterReply` with that session.

   Otherwise the entry opens a session named by its index, as before. The rule
   is always on: a client that takes a new number for each attempt never
   matches it, so every earlier run is unchanged.
3. **Not run twice while its session is open.** Once that session has expired
   or been evicted, a later copy opens another. A copy sent before the answer
   arrived can still be applied after its session is gone. It then opens a
   session its client may never use: the client uses the first session it
   hears of. Remembering registrations beyond their sessions would need memory
   that never goes away, which is what expiry and the bound are for.
4. **The monitor** checks that a registration opens a session only while no
   session it opened is open on that node, is ignored as a duplicate only
   while one is, and that every node that applies it decides alike. The
   exactly-once rule for requests no longer covers registrations (item 3).

### Retried keep-alives

5. **With `retried`, a keep-alive is retried like an exactly-once write**
   (ADR-0016): with its number, one at a time, under its own timer
   `keepalive-retry` with the client's retry timeout. A refusal from the
   server it went to sends it again at once to the hint, or else to the next
   server; the timer sends it to the next server; a success ends it, and so
   does an answer that the session expired. A success makes the leader that
   applied it the client's guess, as a write's success does (ADR-0016). While
   one is outstanding the interval sends no other. It takes no window slot,
   names no earlier write (ADR-0028), and carries no floor. Without `retried` a
   keep-alive behaves as in ADR-0023, with the floor as corrected.
6. **A retried keep-alive holds the floor until it succeeds.** A refused
   retried keep-alive is sent again, so it may still be appended: its number
   stays among the numbers without an answer through refusals, until a
   success answers it or the session is lost. A write's floor never passes it.

### A bound on open sessions (§6.3, LRU)

7. **Opt-in `RaftConfig.maxSessions`; 0 sets no bound.** Each registered
   session keeps the index of its latest applied entry: its registration, a
   request in it (a duplicate included), a keep-alive, or a copy of its
   registration (item 2).
8. **Eviction.** Just before applying a registration that would open a session
   while `maxSessions` registered sessions are open, a server first expires
   those the entry's time leaves idle too long (ADR-0023), then, if still at
   the bound, evicts the open session whose latest entry has the lowest index,
   and observes `SessionExpired(index, client, session, evicted=true)`.
   - The same entries in the same order give the same evictions on every
     server; indexes never tie and exist without a session timeout, so the
     bound needs no clock.
   - Implicit sessions (ADR-0023, item 5) do not count.
9. **The client of an evicted session** gets the expired answer to its next
   request (ADR-0023, item 4) and follows its policy.
10. **Snapshots** keep each registered session's registration number and latest
    index: `registered={6=n7#4:1-5@119 last=12}`.
11. **The monitor** checks that an eviction comes only just before a
    registration that opens a session, and takes only the least recently used
    open session there; and that every node that applies an index removes the
    same sessions just before it, each evicted or expired by time alike.

### Measurements, demos, and the laboratory

12. **`metrics retention`:** `duplicate_registrations` (registration entries
    applied as copies), `sessions_evicted`, `sessions_peak` (the most
    registered sessions any server had open at once, spares and removed
    servers included), `sessions_lost` (expired answers clients acted on, by
    either cause), and `keepalive_retries` (keep-alives sent again with their
    number). `registrations` counts the
    registrations that opened a session, and `sessions_expired` counts evicted
    sessions too; both give the same values as before for every earlier run.
13. **Options.** The `sessions` demo takes `retried=on` (every client of the
    demo retries). `maxsessions=N` is taken only where clients register, since
    elsewhere it would bound nothing (CLAUDE.md: fail explicitly on invalid
    state):
    - the `sessions` demo, with or without `expiry=T` (its clients always
      register, so `expiry=0 maxsessions=N` bounds sessions by recency alone);
    - plans' `cluster` lines (a `max_sessions` column, all lines or none),
      when a scenario's clients register under them: a `sessions-*`
      scenario, or a lab script with clients and a session timeout;
    - `lab`, lab scripts, and the walkthrough, with clients and `expiry=T`
      (lab clients register only with a session timeout).

    It is refused with a message on every other Raft demo, in a lab without
    clients or a timeout, and in a plan whose bounded cluster line has no
    scenario with registering clients, or runs a script without them, and in a
    plan whose cluster line sets `expiry=0` without `maxsessions=` under a
    script that bounds open sessions itself (the script keeps its bound). The
    catalog adds `sessions-stop-retried` and `sessions-reregister-retried` in
    the eight configurations, and trace headers name `-maxsessionsN`.
14. **Clocks.** The bound is decided by indexes and needs no clock. Expiry by
    time follows the stamping leader's clock. As an estimate, not a
    guarantee: a session kept alive every K client ticks and retried after R
    survives k lost attempts in a row about while (K + k·(R + d))·ρ/1000 ≤ T,
    for the leader's rate ρ and a detour d = 2λ (one refusal with a useful
    hint; latency λ). Jitter adds to it, and during an election a refusal may
    carry no useful hint and the detour may take several hops. In the
    `sessions` demo (K = R = 20, λ = 2, T = 60) one lost attempt gives a gap of
    about 44–46 ticks, which a leader clock expires only above a rate of about
    1300.

### The experiment

15. **EXP-0034, pre-registered:** retried clients against ADR-0023's clients at
    timeouts 0, 60, and 150 without loss, with 50‰ and 100‰ loss, and with 50‰
    and a drift of 47; and bounds of 5, 4, and 3 sessions for both kinds of
    client. Both plans repeat EXP-0027's committed rows as their controls.

## Alternatives

- **A table of every client's latest registration, kept for ever.** It stops a
  copy even after its session is gone, but per-client memory that never goes
  away is what sessions must not need.
- **Deduplicating at the leader only**, by looking for the registration in its
  log (as ADR-0028's leader looks for a write). Copies appended by different
  leaders would still both apply; the state machine must decide.
- **A random nonce chosen by the client.** Equivalent here: the client's node
  and number already identify one registration.
- **Exempting keep-alives from the exactly-once check** instead of the
  correction before this ADR, or of item 6. It would hide a real disagreement
  between the client's floor and the log.
- **Answering a registration copy at the leader** when its state machine
  already holds an open session of that registration, instead of appending
  the copy (as ADR-0028's leader holds a write). It prevents some copies, but
  not one that arrives before the first entry is applied, so the state
  machine must decide anyway; it would be a second path for one rule.
- **LRU by time,** or **evicting the oldest registration.** The first needs a
  session timeout and ties often; the second evicts a steady client first.
- **Retrying a timed-out keep-alive at the same server.** Faster when loss is
  the cause, but a second retry rule beside ADR-0016's.
- **Two flags,** one for registration numbers and one for keep-alive retries.
  Both are the session's own requests retried like an exactly-once write.
- **Bounding implicit sessions too.** It would change every earlier scenario.

## Consequences

- `consensus`: `SessionPolicy.retried`; `RaftConfig.maxSessions`;
  `RegisteredSession` gains the registration number and latest index;
  `SessionExpired` gains `evicted`; `Sessions.register` and the eviction;
  `RaftNode.peakSessions()` for measurement; the client's retried requests and
  their floor; the monitor's registration and eviction rules, and the kind of
  each removal.
- `experiment`: `ClusterShape.maxSessions`, the `RETENTION` metric group.
- `app`, `visualization`: `retried=on`, `maxsessions=N` where clients register
  and its refusal elsewhere, two catalog entries per configuration, the lab
  header field.
- A registered session prints its registration and latest index
  (`n7#4:1-5@119 last=12`); no fixture or dataset prints one.
- **Limits:**
  - a registration can open a second session after its first is gone (item 3);
  - a copy applied after its session went opens a session no client uses. As
    a registration, it is the most recently used session, so under a bound it
    evicts a live client, and without a timeout it stays until evicted;
  - LRU evicts a live client whenever enough other sessions were used since
    its latest entry: a bound must exceed the sessions used within one
    keep-alive interval, and loss reorders who is least recent;
  - with a bound below the number of clients that register again, there is
    no progress guarantee: such clients can evict each other before any of
    their writes applies;
  - implicit sessions are not bounded;
  - without retries, a lost keep-alive's number stays the floor for the rest
    of the session (since the correction before this ADR), so the session
    keeps the numbers above it;
  - reads do not go through the log and are not activity;
  - one keep-alive at a time, with the writes' retry timeout;
  - drift: a fast leader ages sessions faster in true time, and a leader
    change can make the log's time jump or stand still.

## Validation

- **Server:** a copy opens nothing while its session is open and opens a new
  one after it expired; the least recently used session is evicted, a copy
  counts as use; snapshots keep registration numbers and recency across a
  crash.
- **Client:** the same number on every attempt, and a new number for a new
  registration after an expiry; a keep-alive retried to the next server and
  to the hint, none sent while one is out, none for a stale refusal, none
  after an expiry; a success that makes its leader the guess; the floor held
  by an unanswered keep-alive with retries, through a refusal.
- **Monitor:** hand-built traces of a second session for one registration, a
  copy with no session open, an eviction of a session that was not the least
  recently used, an eviction before an entry that opens nothing, two servers
  deciding differently, and two servers removing one session in different
  ways (evicted and expired by time) before one index.
- **Options:** `maxsessions=N` refused where no client would register, on
  the command line, in the lab and its scripts, and in plans.
- **Demo:** the seed-9 copy; the bound of 4 at seed 0 (golden master); property
  runs under loss, crashes, partitions, snapshots, and every configuration.
- **Unchanged:** every earlier fixture and committed dataset.
- **A mutation probe and the pre-registered experiment.**

## Relationships

Extends [ADR-0023](0023-session-expiry.md) (registration, keep-alives, expiry),
follows the correction of [ADR-0022](0022-client-features.md)'s floor for
keep-alives (commit `a7892a3`), and keeps
[ADR-0016](0016-client-retries-and-deduplication.md)'s retry rule,
[ADR-0020](0020-snapshots-and-log-compaction.md)'s snapshots,
[ADR-0028](0028-fifo-client-order.md)'s FIFO order, and
[ADR-0029](0029-clocks-continued.md)'s clocks. Source: Ongaro 2014, §6.3
(pp. 71–72) and Figure 6.1 (p. 67).
