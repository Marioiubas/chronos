---
title: "EXP-0025 — A removed server left running, and adding a server over distance"
type: experiment
status: planned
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

Not run yet.
