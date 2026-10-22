---
title: "EXP-0027 — Session expiry: what a timeout keeps, and what it costs a client cut off"
type: experiment
status: planned
created: 2026-10-22
updated: 2026-10-22
tags: [chronos]
---

# EXP-0027 — Session expiry: what a timeout keeps, and what it costs a client cut off

## Question and hypothesis

Three questions about session expiry as
[ADR-0023](../05-decisions/0023-session-expiry.md) builds it (Ongaro 2014,
§6.3 and Figure 6.1):
1. **Memory.** How many registered sessions do the servers still keep at the
   end with no timeout, a timeout of 150 ticks, and one of 60?
2. **A client cut off for longer than the timeout.** Its session expires. If
   it stops, does it lose its commands? If it registers again, how often does
   a command run twice, the risk §6.3 warns about?
3. **"Expired too soon"** (§6.3, p. 71). How often does a client that is
   alive, keeping its session with keep-alives, lose it anyway, when messages
   are lost?

The dissertation names both problems and gives no numbers for settings like
these.

**Scenario:** the `sessions` demo (ADR-0023, item 14), with the policy of the
client cut off: `stop` or `reregister`. Every fault and input comes at a fixed
tick, whatever the clients have done by then.
- Five servers, latency 2, the demos' timing (election timeout 20–40,
  heartbeat 8). The run ends at t=400.
- Clients, all exactly once with a retry timeout of 20, numbered after the
  servers; each sends first to n1:
  - **n6, steady:** registers at t=40, has no commands, keeps alive every 20
    ticks, and registers again if its session expires.
  - **n7, cut off:** registers at t=40, writes `x=1` … `x=5`, keeps alive
    every 20 ticks, and is handed `y=1` at t=117 and `z=1` at t=260. It is
    cut off from every server from t=120 to t=220. After an expiry it follows
    the demo's policy.
  - **n8–n11, visitors:** register at t=40, 60, 80, and 100, write three
    commands each, and go quiet.
- **Timeouts** 0 (never), 60, and 150, given by the plan's cluster lines.

**Mechanisms at jitter 0, derived from the rules before registration:**
- **Time moves with the log.** n6's keep-alives append an entry every 20
  ticks, so the log's time keeps up with the clock. Each visitor's session
  expires once an entry's time passes its last write by more than the
  timeout.
- **n7's last activity is `y=1`.** Its request, sent at t=117, reaches the
  leader at t=119, which appends it with time 119; the answer is dropped at
  the cut. n7 retries every 20 ticks until the heal, and its first retry after
  it is appended at about t=243.
  - **Timeout 150:** 243 − 119 < 150, so the session lives. The retry is a
    duplicate and is answered as applied. Only the four visitors expire.
  - **Timeout 60:** the session expires at the first entry later than 179
    (one of n6's keep-alives). The retry is answered as expired.
    - `stop`: n7 gives up `y=1`, and `z=1` when handed it. `y=1` ran once.
    - `reregister`: n7 registers again and resends `y=1` with a new number in
      the new session, where it runs a second time; `z=1` runs once.
- **So, at jitter 0, in every seed** (when a leader is elected before t=40 and
  keeps leading):

| Policy | Timeout | `registrations` | `sessions_expired` | `expired_replies` | `sessions_live` | `client_duplicates` | `client_completed` (of 19) |
|---|---|---|---|---|---|---|---|
| either | 0 | 6 | 0 | 0 | 6 | 0 | 19 |
| either | 150 | 6 | 4 | 0 | 2 | 0 | 19 |
| stop | 60 | 6 | 5 | 1 | 1 | 0 | 17 |
| reregister | 60 | 7 | 5 | 1 | 2 | 1 | 19 |

**With jitter 1 (0 or 1 extra tick per message), without loss:**
- `y=1` reaches the leader at t=119 or t=120. At t=120 the cut comes first (it
  was scheduled before the run), so the request is dropped and `y=1` has not
  run before the cut. Then a re-registering client runs it only once.
- So every value in the table holds, except that `reregister` at 60 has
  `client_duplicates` of 0 or 1, about half the time each.

**Whatever the network:**
- A client that stops never resends in a new session, and in one session the
  sessions deduplicate: `stop` never runs a command twice.
- Without a timeout nothing expires, and every registration's session stays
  open. Under loss a retried registration can append a second register entry;
  that session stays open too (ADR-0023, item 2).
- n7 is silent for at least 100 ticks, so at a timeout of 60 its session
  always expires before it can use it again. `stop` then loses `y=1` and
  `z=1` at least.
- A keep-alive is not retried (ADR-0023, item 8). Under loss, a lost reply or
  refusal can send the next keep-alive to the wrong server; with keep-alives
  every 20 ticks against a timeout of 60, one or two such losses can let a
  client that is alive lose its session.

### Hypotheses, committed before any run

- **H0 (safety):** `violations` = 0 in all 1800 runs; `client_duplicates` = 0
  in all 900 `stop` runs.
- **H1 (no timeout, no expiry):** in all 600 runs with timeout 0,
  `sessions_expired` = 0, `expired_replies` = 0, `client_duplicates` = 0, and
  `sessions_live` = `registrations`; `client_completed` = 19 in all 400
  loss-free runs and in at least 190 of the 200 lossy runs.
- **H2 (jitter 0, exactly):** at least 90 of the 100 seeds have
  `first_leader_tick` < 40 and `leader_terms` = 1 in all six arms at jitter 0.
  Every such seed has exactly the values of the table, in every arm.
- **H3 (jitter 1, without loss):** at least 90 of the 100 seeds qualify as in
  H2. Every such seed has the values of the table in every arm, except that
  `client_duplicates` for `reregister` at 60 is 0 or 1. It is 1 in between 30
  and 70 of the 100 seeds.
- **H4 (a timeout keeps fewer sessions):** in all 600 pairs of a policy,
  seed, and condition, `sessions_live` is lower at 60 and at 150 than at 0.
  It is no higher at 60 than at 150 in all 300 `stop` pairs and in all 200
  loss-free `reregister` pairs, and in at least 90 of the 100 lossy
  `reregister` pairs.
- **H5 (the cut-off client):**
  - `client_completed` ≤ 17 in all 300 `stop` runs at timeout 60;
  - under each condition, more `reregister` runs have `client_duplicates` > 0
    at timeout 60 than at 150.
- **H6 (expired too soon):** n6, the steady client, loses its session (it
  observes `SessionLost`):
  - in none of the 400 loss-free runs at timeouts 60 and 150 (`stop`, jitter
    0 and 1);
  - at timeout 60 with loss, in at least 5 of 100 runs;
  - at timeout 150 with loss, in at most 5 of 100.

  Measured from the demo's trace, not from a metric: for each seed `S`,
  condition, and timeout `T`, run
  `java -jar build/chronos.jar sessions stop seed=S jitter=J loss=L expiry=T`
  and count the runs whose output has a line with `NOTE n6 SessionLost`. That
  command runs the same scenario as the plan's `sessions-stop` row.

**Exploratory, with no prediction:**
- Under loss: extra registrations, the sessions still open at the end, and
  what n7 got done before the cut.
- Why some runs expire n7 even at a timeout of 150.
- Why `reregister` at 150 can still run a command twice under loss.
- `expired_replies` beyond one.

**Known before registration:**
- The unit tests, among them the demo over development seeds 1–2 in four
  configurations, both policies, the three timeouts, and jitter 1 with and
  without loss (100‰): faults and inputs at their ticks, and no violation.
- The golden masters `sessions stop` and `sessions reregister` at seed 0,
  checked by hand, and the packaged fixture `experiment-expiry.plan` (seeds
  1–2).
- **Development runs of the plan on seeds 1–100** (1800 runs), which shaped
  these hypotheses:
  - 0 violations; no duplicate in a `stop` run.
  - Timeout 0: nothing expired, every session stayed open, and all 19
    commands completed in all 600 runs. Under loss, 27 of 100 runs had one to
    three extra registrations.
  - Jitter 0: all 100 seeds qualified, and every one had the table's values.
    The first leader came by t=38.
  - Jitter 1 without loss: 99 seeds qualified (one first leader at t=49), all
    with the table's values; `reregister` at 60 ran `y=1` twice in 55 of 100.
  - Sessions still open: lower at 60 and 150 than at 0 in all 600 pairs;
    at 60 no higher than at 150 in every pair but one, a lossy `reregister`
    pair (seed 40: 3 against 2).
  - `client_completed` ≤ 17 in all 300 `stop` runs at 60; under loss as low
    as 12. Seed 11 at 150 with loss, traced: n7 registered only at t=95 after
    four attempts, `x=1` was still unanswered at the cut, and its last
    activity, the registration, was more than 150 ticks old after the heal.
  - Runs where `reregister` ran a command twice, at 60 against 150: 100 and 0
    at jitter 0, 55 and 0 at jitter 1, 61 and 3 with loss.
  - n6 lost its session in 19 of 100 lossy runs at 60, and in no run at 150
    or without loss. Seed 2 with 100‰ loss, traced while writing the
    fixture: one refusal and one request in a row were lost, so n6's
    keep-alives went to n3 and n4 for 40 ticks while n2 led.

None of these used seeds 101–200.

**Counterexamples:**
- H0: any violation, or a duplicate in a `stop` run.
- H1: at timeout 0, an expiry, an expiry answer, a duplicate, or an open
  session count that differs from the registrations; a loss-free run with
  fewer than 19 completed, or more than 10 such lossy runs.
- H2: fewer than 90 qualifying seeds, or a qualifying seed with another value.
- H3: fewer than 90 qualifying seeds, a qualifying seed with another value, or
  a count of double runs outside 30–70.
- H4: a pair with as many or more sessions open under a timeout than without;
  a pair with more open at 60 than at 150 where none may have it, or more
  than 10 among the lossy `reregister` pairs.
- H5: a `stop` run at 60 with more than 17 completed; a condition where 150
  has at least as many runs with a duplicate as 60.
- H6: a loss-free run where n6 loses its session; fewer than 5 such lossy runs
  at 60, or more than 5 at 150.

## Method and controls

- **Plan:** [exp-0027.plan](data/exp-0027.plan): two policies, three
  timeouts, jitter 0 and 1 without loss and jitter 1 at 50‰, seeds 101–200,
  1800 runs. It measures clients and expiry.
- **Pairing** uses the run table's identity columns: the seed, jitter, and
  loss, across the timeouts (H4, H5) or the policies.
- **The same faults in every arm.** The cut, the heal, and both inputs come at
  fixed ticks in every run (a unit test checks them in development runs), so
  an arm differs only in its timeout and policy. This is the lesson of
  EXP-0020 and EXP-0022, where a fault that waited for the client's progress
  came late under loss.
- **H6** is counted from the demo's trace, as above, for the 600 held-out
  `stop` runs at timeouts 60 and 150.
- **The run:** the plan and these hypotheses are committed and pushed before
  the held-out run. The run is from a clean worktree at that commit, and the
  datasets are committed separately.
- **A deviation, before registration.** After these hypotheses were written,
  and before they were committed, the plan was executed once on its held-out
  seeds by a check meant only to load it: `experiment exp-0027.plan` with its
  output sent to `/dev/null`. No output was read, and nothing here changed
  afterwards. A load check should not run the plan; the unit test that loads
  every committed plan does that without running it.

## Results

Not run yet.

## Analysis and limitations

Not run yet. Known limits of the setup:
- Five servers, latency 2, one steady client, one client cut off, and four
  visitors in fixed places; one cut of 100 ticks.
- Keep-alives every 20 ticks against timeouts of 60 and 150; a shorter
  interval would make "expired too soon" rarer.
- One logical clock: no leader's clock runs ahead of another's (v1.13 adds
  clocks that drift).
- `converged` is not used: n6's keep-alives keep the log moving, so an entry is
  often still on its way at t=400.
- Finite seeded runs are evidence, not proof.
