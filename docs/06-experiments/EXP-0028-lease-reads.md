---
title: "EXP-0028 — Lease reads against ReadIndex when the cut-off leader's clock slows"
type: experiment
status: verified
created: 2026-10-23
updated: 2026-10-23
tags: [chronos]
---

# EXP-0028 — Lease reads against ReadIndex when the cut-off leader's clock slows

## Question and hypothesis

Three questions about lease-based reads as
[ADR-0024](../05-decisions/0024-lease-reads.md) builds them (Ongaro 2014,
§6.4.1 and Figure 6.3):
1. **Inside the bound.** With the cut-off leader's clock exact or within the
   assumed drift bound (1100: 950 is 1000/950 ≈ 1.05 times slower), is a
   lease read ever stale?
2. **Beyond it.** As that clock slows further (500, 250, 100 per thousand),
   how often, and how much, do lease reads go stale? §6.4.1 says only that
   the system "could return arbitrarily stale information".
3. **The gain.** What do lease reads save against ReadIndex reads, which wait
   for a round of heartbeats, in answers, ticks, and messages?

**Scenario:** the `drift` demo (ADR-0024, item 11), in its two read modes and
five rates, with the vote lease and a lease bound of 1100. Every fault and
input comes at a fixed tick:
- Five servers, latency 2, the demos' timing (election timeout 20–40,
  heartbeat 8); a lease is 20 × 1000 / 1100 = 18 of the leader's ticks. The
  run ends at t=300.
- A writer n6 and a reader n7, exactly-once, retry timeout 20. The writer is
  handed `x=1` at t=50, `x=2` at t=90, and `x=3` at t=150. The reader is
  handed `?x` at t=55, every ten ticks from t=85 to t=195, and at t=215 and
  t=235: fifteen reads, by ReadIndex or under a lease.
- At t=80 the server leading at t=79 is cut off with the reader, and its clock
  runs at the arm's rate from then on. The cut heals at t=200.

**Mechanisms, derived from the rules before registration:**
- **The lease cannot outlast its last echoed round by more than 18 ticks of
  the leader's clock.** A round's echoes must arrive by t=80 (deliveries at
  t=80 come before the cut, which was scheduled after them), so the last
  round the cut-off leader can count started by t=76, and its lease ends by
  its reading 94: at most 14 of its ticks after the cut, which take
  14 000 / rate true ticks. By true time t=94 at 1000, t=95 at 950, t=108 at
  500, t=136 at 250, and t=220 at 100, unless the heal ends it first.
- **No write is acknowledged on the majority's side before about t=110.** Its
  servers heard from the old leader until about t=80 and refuse votes for 20
  ticks after (the vote lease), so a new leader comes after t=100; the
  writer's `x=2`, sent at t=90 to the old leader, is lost to the cut and
  retried only after its timeout, at t=110.
- **So a stale read needs a read that arrives after an acknowledgment and
  before the lease ends.** The first read that can follow one is handed at
  t=115 and arrives at t=117.
  - **1000, 950, and 500:** the lease ends by t=108. No stale read.
  - **250:** the lease ends by t=136, so only the read handed at t=125 can be
    stale: at most one per run, and only when `x=2` was acknowledged by t=125.
  - **100:** the lease would end only at t=220, so every read handed between
    an acknowledgment and the heal is answered stale.
  - **ReadIndex:** the cut-off leader cannot get a round echoed, so its reads
    wait for the heal, whatever its clock.
- **Lease reads are cheaper:** a ReadIndex read starts a round of
  AppendEntries to every follower; a lease read answers at once. Before the
  cut and after the heal, a lease read takes one round trip (4 ticks at
  jitter 0) and a ReadIndex read two (8). During the cut, a lease read can be
  answered by the old leader; a ReadIndex read waits, and the reads behind it
  queue.

### Hypotheses, committed before any run

- **H1 (ReadIndex is never stale):** `stale_reads` = 0 and `violations` = 0 in
  all 1500 ReadIndex runs, at every rate.
- **H2 (inside the bound):** `stale_reads` = 0 and `violations` = 0 in all 600
  lease runs at 1000 and 950.
- **H3 (beyond the bound, inside the demo's margin):** `stale_reads` = 0 in all
  300 lease runs at 500.
- **H4 (at a quarter speed, at most one):** `stale_reads` ≤ 1 in all 300 lease
  runs at 250.
- **H5 (at a tenth, usually):** in the lease runs at 100, `stale_reads` > 0 in
  at least 80 of 100 runs at jitter 0 and at least 80 of 100 at jitter 1
  without loss; under each condition, fewer lease runs at 250 than at 100 have
  `stale_reads` > 0.
- **H6 (the gain):** pairing each lease run with the ReadIndex run of the same
  rate, seed, and condition:
  - the lease run has lower `sent` in all 1500 pairs;
  - without loss, it has higher `client_reads` and lower `read_ticks` per
    answered read in all 1000 pairs;
  - with loss, it has both in at least 85 of the 100 pairs at each rate.

**Exploratory, with no prediction:**
- How many reads go stale at 100, and why some runs have none.
- `lease_fallbacks`: lease reads a leader answered by ReadIndex.
- Which server the cut takes under jitter and loss, and how often the reader
  was following it.

**Known before registration:**
- The unit tests, among them the demo over development seeds 1–2 in three
  configurations, both modes, every rate, and jitter 1 with and without loss
  (100‰): faults and inputs at their ticks, and no violation for ReadIndex or
  for a lease at 1000 and 950.
- The golden masters `drift lease 1000` and `drift lease 100` at seed 0,
  checked against the mechanisms above (the lease ends at t=93 in the first;
  eight stale reads, from t=129, in the second), and the packaged fixture
  `experiment-lease.plan` (seeds 1–2).
- **Development runs of the plan on seeds 1–100** (3000 runs), which shaped
  these hypotheses:
  - ReadIndex: no stale read in 1500 runs.
  - Lease reads at 1000, 950, and 500: no stale read in 900 runs.
  - At 250: a stale read in 40, 14, and 6 of 100 runs (jitter 0, jitter 1,
    jitter 1 at 50‰), never more than one.
  - At 100: in 98, 91, and 46 of 100 runs, up to eight reads. Seed 19 at
    jitter 0, traced: the last round n3 counted started 11 ticks before the
    cut, so its lease ended at t=150, and a split vote delayed the new
    leader's acknowledgment of `x=2` to t=154.
  - Pairs: the lease run sent fewer messages in all 1500; without loss it
    answered more reads, with fewer ticks per read, in all 1000; with loss,
    more reads in 90 to 99 of 100 per rate and fewer ticks per read in 96 to
    100.
  - Seed 0 at jitter 0, ReadIndex at 1000, traced: the read handed at t=85
    waited for the heal (answered at t=214), the reads behind it queued, and
    each after the heal took 8 ticks, so 12 of the 15 were answered by t=300.

None of these used seeds 101–200.

**Counterexamples:**
- H1, H2: a stale read or a violation in any such run.
- H3: a stale read in a lease run at 500.
- H4: a lease run at 250 with two or more stale reads.
- H5: fewer than 80 runs with a stale read at 100 at jitter 0 or at jitter 1
  without loss; a condition where 250 has as many runs with a stale read as
  100, or more.
- H6: a pair where the lease run sends as many messages or more; a loss-free
  pair where it answers no more reads, or takes as many ticks per read or
  more; fewer than 85 such pairs at some rate with loss.

## Method and controls

- **Plan:** [exp-0028.plan](data/exp-0028.plan): two read modes, five rates,
  jitter 0 and 1 without loss and jitter 1 at 50‰, seeds 101–200, 3000 runs.
  It measures clients, reads, and leases.
- **Pairing** uses the run table's identity columns: the seed, jitter, and
  loss, across the two modes at one rate (H6) or across rates (H5).
- **The same faults in every arm.** The cut, the clock change, the heal, and
  every input come at fixed ticks (a unit test checks them in development
  runs), so arms differ only in the read mode and the rate. The fault's target
  is the server leading at t=79, which depends on the run. The rate changes
  nothing before t=80. The read mode changes the messages of the read handed
  at t=55 (a ReadIndex read adds a round), which can shift later jitter and
  loss draws on the same links; in 80 development pairs (seeds 1–40, rate
  1000, jitter 1 with and without loss) the cut took the same server in both
  modes.
- **The run:** the plan and these hypotheses are committed and pushed before
  the held-out run. The run is from a clean worktree at that commit, and the
  datasets are committed separately.

## Results

Run at `d2e2412` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18: 3000
runs in about 4 seconds. Datasets: `exp-0028-runs.csv` and
`exp-0028-summary.csv` in [data](data/), committed at `fcba035`. The plan
names no charts.

| Hypothesis | Result |
|---|---|
| H1 ReadIndex is never stale | **Supported:** no stale read and no violation in 1500 runs |
| H2 inside the bound | **Supported:** none in the 600 lease runs at 1000 and 950 |
| H3 beyond the bound, inside the margin | **Supported:** none in the 300 lease runs at 500 |
| H4 at a quarter speed, at most one | **Supported:** at most one stale read in all 300 runs at 250 |
| H5 at a tenth, usually | **Supported:** a stale read in 97 of 100 runs at jitter 0 and 95 at jitter 1 without loss; at 250 against 100: 29 against 97, 12 against 95, and 4 against 52 with loss |
| H6 the gain | **Supported:** fewer messages in all 1500 pairs; more reads answered and fewer ticks per read in all 1000 loss-free pairs; with loss, both in 94, 94, 95, 96, and 97 of 100 at 1000, 950, 500, 250, and 100 |

**Runs with a stale read, of 100, by the cut-off leader's clock rate:**

| Condition | 1000 | 950 | 500 | 250 | 100 |
|---|---|---|---|---|---|
| ReadIndex, any condition | 0 | 0 | 0 | 0 | 0 |
| lease, jitter 0 | 0 | 0 | 0 | 29 | 97 |
| lease, jitter 1 | 0 | 0 | 0 | 12 | 95 |
| lease, jitter 1, 50‰ | 0 | 0 | 0 | 4 | 52 |

**Stale reads per run at 100** (runs with each count, of 100):

| Condition | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 |
|---|---|---|---|---|---|---|---|---|---|
| jitter 0 | 3 | 0 | 4 | 5 | 8 | 4 | 23 | 24 | 29 |
| jitter 1 | 5 | 3 | 17 | 8 | 2 | 9 | 14 | 27 | 15 |
| jitter 1, 50‰ | 48 | 8 | 13 | 8 | 4 | 3 | 3 | 8 | 5 |

**Exploratory answers:**
- **Never more than eight** stale reads in a run, of the twelve handed
  between the cut and the heal. The first three (t=85 to t=105) begin before
  any write can be acknowledged, so at most nine could be.
- **Runs at 100 with no stale read, traced.**
  - Seed 107 at jitter 0: n5 led and was cut off; a split vote gave the
    majority its leader only at t=130 (term 3), and `x=2` was acknowledged
    at t=158. The read handed at t=155 was answered under the old lease with
    `x=1` but began before the acknowledgment, so it was not stale, and the
    lease ended before the next one.
  - Seed 102 with loss: n1 was cut off. The read handed at t=125 was lost,
    so the reader timed out and moved its guess to the next server, cut off
    from it; that read and the ones behind it waited for the heal. Loss
    takes the reader away from the cut-off leader: this is why only 52 lossy
    runs had a stale read.
- **`lease_fallbacks`:** 4 in 3000 runs, all with loss (seeds 162 and 169 at
  500 and 250). Seed 162 at 500, traced: after the heal the new leader n3,
  whose echoes had been lost, held no lease when the read handed at t=214
  arrived, and answered it by ReadIndex.
- **The cut's target:** the server leading at t=79 was n1 in 22, 21, and 21
  of 100 seeds (jitter 0, jitter 1, with loss); the seed also sets the
  election timeouts. The reader's first read after the cut, handed at t=85,
  was answered at once under the cut-off leader's lease in 100, 100, and 84
  of 100 runs at 100: before the heal only that server can answer it.

## Analysis and limitations

- **Inside the bound the lease held, as Figure 6.3 says it should.** At 1000
  and 950 no read was stale in 600 runs. The lease ends 18 of the leader's
  ticks after a round's start, and with exact or nearly exact clocks that is
  before the majority's servers stop refusing votes.
- **The bound is a sufficient condition, not a sharp one.** At 500, twice the
  drift the bound allows, no read was stale either. The demo has a margin:
  the cut-off leader's last countable round started at least four ticks
  before the cut, and no write can be acknowledged on the other side until
  about t=110, so the lease must stretch past that to do harm. At 250 it
  stretches far enough for one read in some runs; at 100 for nearly every
  read until the heal.
- **How stale is "arbitrarily stale"?** Here, up to eight reads, each
  missing up to two writes, for as long as the cut lasted. The heal ended it:
  the old leader learned the new term. A longer cut would give longer
  staleness.
- **ReadIndex was never stale, whatever the clock.** It pays for that: during
  the cut its reads waited, and after the heal each took a round trip and a
  round, so fewer were answered by t=300 and each took longer.
- **What a lease buys.** Fewer messages in every pair, and faster answers;
  part of the gain is reads answered during the cut, which is exactly where
  the risk lies.
- **Limits:**
  - One fault per run: the leader's clock slows at the cut, and every other
    clock stays exact. A fast follower's clock is the other way to break the
    bound, not measured here.
  - Five servers, latency 2, one writer, one reader, fixed ticks; a lease
    bound of 1100 with the vote lease, not PreVote.
  - The lease starts at a round's start, as Figure 6.3 says; a lease counted
    from the first reply would be longer.
  - Finite seeded runs are evidence, not proof.
