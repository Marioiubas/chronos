---
title: "EXP-0025 — A removed server left running, and adding a server over distance"
type: experiment
status: verified
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0025 — A removed server left running, and adding a server over distance

## Question and hypothesis

Two questions about membership changes, one server at a time
([ADR-0021](../05-decisions/0021-membership-changes.md); Ongaro 2014, chapter 4):
1. **A removed server left running** (§4.2.3). How much does it disrupt the
   cluster? What do the vote lease and PreVote change?
2. **Catching up a new server** (§4.2.1). A round must end within the minimum
   election timeout, and progress must come within it. So what does link latency
   do to an addition? What do snapshots change?

The dissertation describes both problems and their remedies; it gives no
numbers for settings like these.

### Part 1: removal

**Scenario:** the `membership-remove` demo.
- Five servers and a writer client on n6. Latency 2, the demos' timing
  (election timeout 20–40, heartbeat 8), and a 20-tick client timeout.
- The writer is handed `x=1` … `x=30`, one every 10 ticks from t=40.
- At t=60, or the first tick after with a leader (call it `r`), the leader is
  asked to remove the member after it (call it R), which keeps running.
- The run ends at `r+300`.

**Four arms:** neither option, PreVote, the vote lease, and both.

**Mechanisms, derived from the rules before registration:**
- **R never learns that it was removed.** A removal is ready at once. The
  leader appends the configuration entry as soon as an entry of its term has
  committed, and in the same step drops R from replication. So R's latest
  membership still includes R, and it stands.
- **Nobody grants R a vote:**
  - R's log lacks the configuration entry, which reaches the members within 2–3
    ticks of being appended.
  - R stands at least 20 ticks after its last message from the leader.
  - Any majority of R's old membership overlaps any majority of the new one, so
    even under loss a voter holding the committed entry refuses.
- **So R's timer restarts only at its own elections, every 20–40 ticks.**
  - Without loss, the configuration entry is appended within one round trip of
    `r` (4–6 ticks).
  - So R stands by `r+46`, and then at least once every 40 ticks until
    `r+300`: at least 7 elections.
  - Without PreVote each one raises R's term, so **R reaches a term of at
    least 8**.
- **Neither option:**
  - R's first vote request carries a higher term. Every member, the leader
    included, adopts it, so the leader steps down.
  - R cannot win, so a member is elected in a later term.
  - So there are **at least two leader terms**, and unavailable ticks.
- **The vote lease:**
  - Without loss, every member hears from the leader at most 9 ticks apart (a
    heartbeat every 8, latency 2–3), well within the minimum timeout of 20; a
    leader counts as hearing from one.
  - So they refuse R in their own terms and adopt nothing.
  - So there is **one leader term and no unavailable tick**, while R's own term
    still climbs.
- **PreVote:**
  - Members that hear from the leader refuse R's pre-votes, so R never raises
    its term at all.
  - Nobody else's term changes either: **one leader term, and the final term is
    the first leader's.** Development seeds never needed more than one split vote
    for that, so it is 1 or 2.
- **Loss** breaks the lease's premise: a member can miss enough heartbeats to
  adopt R's term. It also delays the removal itself.

### Part 2: addition

**Scenario:** the `membership-add` demo.
- Five servers: n1–n4 are members, and n5 is a spare outside the membership. A
  writer client is on n6, as above.
- At `r`, the leader is asked to add n5. The run ends at `r+300`.

**Arms:**
- Link latency `L` = 2, 6, 9, 10, and 12, each without snapshots and with a
  snapshot threshold of 2.
- Election timeout 20–60, heartbeat 8. The minimum, 20, is the catch-up bound.
  The wide range keeps elections working when a vote round trip nears 20: with
  20–40, a development seed had no leader for 300 ticks at `L` ≥ 10, and the
  demo then refuses to run.

**Mechanisms, derived from the rules before registration:**
- **The catch-up timer is 20 ticks.** The leader starts it with the change,
  before its first message to n5. Each later reply that shows progress restarts
  it.
- **`L` ≥ 10 never catches up:**
  - n5's first reply arrives at least 2`L` ≥ 20 ticks after the start, or 2`L`
    to 2`L`+2 with jitter 1.
  - At exactly 20 the timer goes first: it was scheduled earlier, and equal
    ticks run in scheduling order.
  - So **every addition aborts**, with or without snapshots: an
    `InstallSnapshot` is answered the same way.
  - A leader that falls first aborts too.
- **`L` ≤ 9 at jitter 0 catches up in one round:**
  - n5's first reply arrives after 2`L` ≤ 18 ticks.
  - n5's log fits in one message (at most 16 entries at `r`), so round 1 ends
    within the timeout and n5 is ready.
  - The leader's no-op went out before the change and is answered in the same
    2`L`, so an entry of the term has committed. The configuration entry is
    appended at once.
  - It commits one round trip later, with three of the five servers.
  - So **membership_ticks = 4`L`**: 8, 24, and 36.
- **The exception is a lost leadership.** At `L` = 9, elections are slow. A
  candidate that lost can time out one tick before the new leader's first
  heartbeat reaches it, and so depose that leader during the change.
  Development seeds 8 and 31 did exactly this. Such an abort shows as more than
  one leader term.
- **A snapshot cannot cause a timeout below `L` = 10.** Its reply comes after
  2`L` ≤ 18 ticks too, and is progress.
  - It can add a round trip to round 1: the snapshot first, then the entries
    after it. At `L` = 6 or 9 that round takes at least 20 ticks and is not fast
    enough.
  - The next round is one round trip, so the change still becomes ready, later.
  - Whether an addition commits should not change; when it commits may.

### Hypotheses, committed before any run

- **H0 (safety):** `violations` is 0 in all 3200 runs.
- **H1 (unprotected, a removed server deposes leaders):** in all 200 loss-free
  runs with neither option, `leader_terms` ≥ 2, `final_term` ≥ 8, and
  `unavailable_ticks` > 0.
- **H2 (the lease keeps the leader):** in all 200 loss-free runs with the lease
  alone, `leader_terms` = 1, `unavailable_ticks` = 0, and `final_term` ≥ 8 (R
  still stands). At jitter 0, all 30 writes complete and every run converges.
- **H3 (PreVote stops the terms too):** in all 400 loss-free runs with PreVote,
  with or without the lease, `leader_terms` = 1, `unavailable_ticks` = 0, and
  `final_term` ≤ 2. At jitter 0, all 30 writes complete and every run
  converges.
- **H4 (within the timeout, one round):** at jitter 0 without snapshots:
  - at `L` = 2 and 6, all 100 additions commit, each with
    `membership_ticks` = 4`L`;
  - at `L` = 9, every committed addition takes exactly 36 ticks, every addition
    that does not commit is in a run with `leader_terms` ≥ 2, and at least 90
    commit.
- **H5 (beyond the timeout, never):** at `L` = 10 and 12, all 800 additions
  (both jitters, with and without snapshots) abort: `membership_aborted` = 1
  and `membership_committed` = 0.
- **H6 (snapshots do not decide):** at jitter 0, for every latency and seed,
  `membership_committed` is the same with a threshold of 2 as without.

**Exploratory, with no prediction:**
- Removal under loss: how often the lease still keeps a single leader, and the
  writes and unavailability in each arm.
- How many writes the unprotected cluster loses within the run.
- Addition at jitter 1 with `L` = 9: how often a round trip of 20 loses the race
  to the timer.
- What snapshots cost: `membership_ticks` with and without, per seed; the
  snapshots sent and installed.

**Known before registration:**
- The unit tests. Among them, the demos at seed 0 (golden masters checked by
  hand) and a property test: two additions and two removals under loss, jitter,
  and a crash, in all eight configurations (all 128 changes committed).
- The packaged fixture `experiment-membership.plan` (seeds 1–2).
- Development stress sweeps on seeds 1–40: 1920 runs with additions, removals,
  a crash, and a partition, up to 250‰. I looked at the violation count (0),
  exceptions (none once my harness was fixed), and totals of changes committed
  and aborted.
- **Development runs of both plans on seeds 1–100**, which shaped these
  hypotheses:
  - Removal: per arm and condition, the ranges of `leader_terms`, `final_term`,
    `client_completed`, and `unavailable_ticks`, and the converged counts.
    Neither option: 4–7 leader terms, final terms 9–14, and 94–165 unavailable
    ticks without loss. The lease: one leader term, final terms 9–12. PreVote:
    final terms 1–2. At jitter 1, a few protected runs left writes unfinished,
    which is why the service claims are limited to jitter 0.
  - Addition, first with timeout 20–40: a seed without a leader made the plan
    fail at `L` ≥ 10, which led to 20–60. A first pass on seeds 1–10 with a
    threshold of 4 showed no snapshot effect at jitter 0, which led to 2.
  - Addition with the registered arms: per arm, commits and aborts, the range
    of `membership_ticks` and how many equal 4`L`, the latest first leader, and
    the most snapshots sent and installed. At jitter 0: 100 of 100 at 4`L` for
    `L` = 2 and 6; at `L` = 9, 98 commits (all at 36) and 2 aborts, both
    leadership lost (traced: seeds 8 and 31); all aborted at `L` ≥ 10. At
    jitter 1, `L` = 9: 28 aborted.

None of these used seeds 101–200.

**Counterexamples:**
- H0: any violation.
- H1, H2, H3: a qualifying run outside the stated values.
- H4: a run at `L` = 2 or 6 that did not commit, or took other than 4`L`. At
  `L` = 9: a commit taking other than 36, an abort with one leader term, or
  fewer than 90 commits.
- H5: a commit, or a run with neither a commit nor an abort.
- H6: a pair that differs.

## Method and controls

- **Plans:**
  - [exp-0025-removal.plan](data/exp-0025-removal.plan): four arms, jitter 0
    and 1 without loss and jitter 1 at 100‰, seeds 101–200, 1200 runs. It
    measures clients and membership changes, and the `available` series, so the
    report also writes the timeline table (`unavailable_ticks`).
  - [exp-0025-addition.plan](data/exp-0025-addition.plan): ten `cluster` lines
    (five latencies, each without and with a threshold of 2), jitter 0 and 1
    without loss, seeds 101–200, 2000 runs. It measures membership changes and
    snapshots.
- **Pairing** uses the run table's identity columns: for H4 and H5 the latency,
  threshold, jitter, and seed, and for H6 the latency, jitter, and seed. The
  timeline table pairs with the run table by scenario, seed, jitter, and loss.
- **Charts** are drawn per cluster (ADR-0015), so comparisons across latencies
  come from the tables.
- **The run:** the plans and these hypotheses are committed and pushed before
  the first run. The run is from a clean worktree at that commit, and the
  datasets are committed separately.

## Results

Run at `83e410c` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18: 3200
runs in about 8 seconds. Datasets: `exp-0025-removal-*.csv` (runs, summary,
timeline, timeline summary, series) and `exp-0025-addition-*.csv` (runs,
summary) in [data](data/), committed at `54b8e3c`. All 26 charts were looked
at.

| Hypothesis | Result |
|---|---|
| H0 safety | **Supported:** 0 violations in 3200 runs |
| H1 unprotected, a removed server deposes leaders | **Supported:** in all 200 loss-free runs, 4–7 leader terms, final terms 9–14, and 91–177 unavailable ticks |
| H2 the lease keeps the leader | **Supported:** in all 200, one leader term, no unavailable tick, and final terms 9–12; at jitter 0, 30 of 30 writes and converged in all 100 |
| H3 PreVote stops the terms too | **Supported:** in all 400, one leader term, no unavailable tick, final terms 1–2; at jitter 0, 30 of 30 writes and converged in all 200 |
| H4 within the timeout, one round | **Supported:** at `L` = 2 and 6, 100 of 100 committed, in exactly 8 and 24 ticks; at `L` = 9, 99 committed in exactly 36, and the one abort (seed 192) is in a run with two leader terms |
| H5 beyond the timeout, never | **Supported:** all 800 additions at `L` = 10 and 12 aborted |
| H6 snapshots do not decide | **Supported:** all 500 jitter-0 pairs committed (or not) alike |

**A removed server left running, mean over 100 seeds:**

| Arm | Condition | Leader terms | Final term | Writes completed | Converged | Unavailable ticks |
|---|---|---|---|---|---|---|
| neither | jitter 0 | 5.17 | 9–14 | 20.25 | 2 | 119.2 |
| neither | jitter 1 | 5.10 | 9–14 | 14.83 | 4 | 131.3 |
| neither | jitter 1, 100‰ | 4.79 | 9–15 | 7.80 | 26 | 140.4 |
| lease | jitter 0 / jitter 1 | 1 | 9–12 | 30 / 30 | 100 / 100 | 0 / 0 |
| lease | jitter 1, 100‰ | 1.11 | 9–12 | 17.36 | 37 | 4.2 |
| PreVote (with or without the lease) | jitter 0 / jitter 1 | 1 | 1 / 1–2 | 30 / 29.99 | 100 / 99 | 0 / 0 |
| PreVote (with or without the lease) | jitter 1, 100‰ | 1 | 1–2 | 17.51 | 39 | 0 |

The `available` series shows the unprotected arm falling to about 10% of seeds
available around t≈100, when R first stands, and then hovering near half for
the rest of the run.

**Adding a server over distance (jitter 0 / jitter 1):**

| Latency | Committed without snapshots | Committed with a threshold of 2 | Ticks to commit, without (committed runs) |
|---|---|---|---|
| 2 | 100 / 100 | 100 / 100 | 8 / 8–12 |
| 6 | 100 / 100 | 100 / 100 | 24 / 24–28 |
| 9 | 99 / 71 | 99 / 71 | 36 / 36–39 |
| 10 | 0 / 0 | 0 / 0 | — |
| 12 | 0 / 0 | 0 / 0 | — |

**Exploratory answers:**
- **Removal under loss.** The lease kept a single leader in 91 of 100 lossy runs.
  Losing two or three heartbeats in a row lets a member's lease lapse and adopt
  R's term: up to 64 unavailable ticks. A member adopts a vote request's term
  before it compares logs. PreVote kept one leader in all 100: R's pre-votes
  also fail the log check, since R's log lacks the configuration entry, and a
  refused pre-vote changes nobody's term.
- **The cost of no protection.** The unprotected cluster completed 20.25 of 30
  writes on average at jitter 0, against 30 with either option. It converged in
  2 of 100 runs, because R is still deposing leaders when the run ends.
- **The race at `L` = 9, jitter 1:** 29 of 100 additions aborted. In 24 of them
  there was one leader term, which leaves the catch-up timeout as the cause.
  Seed 111, traced: the first reply took 10 + 10 ticks, and the timer fired at
  exactly 20.
- **What snapshots cost, at jitter 0:**
  - At `L` = 2, 95 of 100 additions took 4 ticks longer: one more round trip.
    The leader had compacted before the change, so the new server first
    installed a snapshot and then needed the entries after it (traced: seed
    101, ready at t=68 instead of t=64).
  - At `L` = 6 and 9 the times were identical. The leader had not compacted when
    the change started, so its first message carried the entries from index 1,
    and snapshots came only after the round (traced: seed 101 at `L` = 6).
- **Slow elections.** At `L` = 10 and 12, 16–46 of each 100 runs saw a second
  leader term. The latest first leader came at t=158 at jitter 0 and t=200 at
  jitter 1 for `L` = 12. The 20–60 timeout kept every run within the demo's
  300-tick limit.
- **Reading the charts:** a run without a commit has `membership_ticks` 0, so
  the chart means at `L` = 9 (35.64 and 26.59) include aborted runs. The table
  above gives committed runs only.

## Analysis and limitations

- **The removed-server problem is real here, and both remedies work in a
  stable network.** The vote lease leaves R standing forever in ever higher
  terms that nobody adopts. PreVote stops R from raising its term at all. The
  lease lets loss through when heartbeats are lost in a row, because a member
  whose lease has lapsed adopts R's term before comparing logs. PreVote did not
  let it through in these runs: R's log is behind, so its pre-votes fail
  whatever the lease. The dissertation offers the lease (§4.2.3); PreVote is
  ADR-0012's addition.
- **Catch-up is bounded by the minimum election timeout, which is a design
  choice.** A server whose round trip to the leader reaches the minimum election
  timeout can never be added here: the bound and the abort timer are both the
  minimum timeout (§4.2.1). Real deployments pick timeouts well above round
  trips for elections anyway; the experiment shows the same margin is needed
  for additions.
- **Limits:**
  - Single-server changes, one at a time.
  - The new server joins with an empty log; there is no transfer of state
    before the change.
  - Latency is uniform across all links. A distant new server with fast links
    elsewhere is not modelled.
  - The leader resends from `nextIndex` with every heartbeat (no pipelining),
    which adds duplicate messages but not round trips.
  - Finite seeded runs are evidence, not proof.
