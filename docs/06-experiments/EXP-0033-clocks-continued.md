---
title: "EXP-0033 — Every server's clock drifts, and followers run fast: does a lease still hold?"
type: experiment
status: verified
created: 2026-10-24
updated: 2026-10-24
tags: [chronos]
---

# EXP-0033 — Every server's clock drifts, and followers run fast: does a lease still hold?

## Question and hypothesis

Three questions about lease reads when clocks drift otherwise than in
[EXP-0028](EXP-0028-lease-reads.md), as [ADR-0029](../05-decisions/0029-clocks-continued.md)
builds them:
1. **Seeded drift on every server's clock.** With each server's rate drawn once from
   1000 ± D, inside the bound (D = 47 for B = 1100) and far beyond it (300, 900), is a lease
   read ever stale, or answered after a newer leader was elected? Which clock wins the first
   election (Ongaro 2014, §9: "How well does leader election work when servers experience
   severe clock drift?")?
2. **Seeded drift under EXP-0028's slow leader.** Does drift change what a quarter-speed
   cut-off leader does?
3. **Fast followers.** When every server but the cut-off leader runs fast instead (1100, 2000,
   4000 per thousand), do lease reads go stale, what happens to the next leader's lease, and
   does the vote rule matter?

**Scenario:** the `drift` demo (ADR-0024 item 11, ADR-0029 items 5–7) in lease mode with a
bound of 1100: five servers, latency 2, timeouts 20–40, heartbeat 8, a lease of 18 of the
leader's ticks; a writer n6 (`x=1` at t=50, `x=2` at t=90, `x=3` at t=150) and a reader n7
(`?x` at t=55, every ten ticks from t=85 to t=195, at t=215 and t=235), both exactly-once with a
retry timeout of 20; at t=80 the server leading at t=79 is cut off with the reader; the cut
heals at t=200; the run ends at t=300. Clients' clocks stay exact.

### The mechanism, derived before registration

- **Inside the bound the lease's promise holds** (ADR-0029 item 9, with ADR-0024's voters'
  rules as corrected in v1.18): every echoing follower runs at most B/1000 times as fast as
  the leader, so each is still bound when the lease ends, and a newer leader needs one of
  them. At D = 47 every pair of rates is within 1047/953 (`clock_spread` ≤ 1099), and every
  rate is at least 953, far above the 250 per thousand below which rounding would matter.
- **Elections pick fast clocks.** A server's first timeout fires at d·1000/ρ true ticks, d
  drawn from 20–40 of its own ticks. At D = 47 the rates differ by under 10% and the timeouts by
  up to 2×; at D = 900 the rates differ up to 19×. A model of the first election alone (each
  rate uniform in 1000 ± D, each d uniform in 20–40, the first timer to fire wins, ties
  dropped; 200 000 draws per D, a planning script outside the repository) gives the fastest
  clock the first term in 25%, 46%, and 68% of runs at D = 47, 300, and 900, against 20% by
  chance.
  Split votes and lost messages can hand the first term to a slower server, so measured shares
  should sit at or a little below the model's.
- **So seeded drift alone rarely breaks the lease.** The cut-off leader is usually the first
  leader, faster than most others; a newer leader needs three of the four others free, the
  slowest of them binding, and a stale read needs five more delays and a tick after that
  (`20000/ρ_F ≤ 18000/ρ_L − 14` for exact followers' timing). The model extended to the cut (the
  first leader is cut off at t=80 after a round at t=76; the binding voter is the second
  slowest of the four others; its grant needs one more delay) finds a newer leader possible
  inside the lease in 0.21% of runs at D = 300 and 0.02% at 900, none at 47, and the stale
  chain in none of about 187 000. These are necessary conditions only: the model has no read
  timing and no loss.
- **Under the slowdown to a quarter, drift helps.** The slowed clock is a quarter of a clock
  that won its election, usually a fast one, so it is less slow against the voters than a
  quarter of an exact clock: fewer runs overlap as D grows.
- **Fast followers break the promise but no read** (ADR-0029, plan section b.3): the exact
  cut-off leader's lease ends by t=94; the read handed at t=85 reaches it at t=87 or 88 and is
  answered before any newer leader exists (one needs t ≥ 91 at 2000, t ≥ 88 at 4000, and the
  read was scheduled first); the next reaches it at t ≥ 97. `x=2` cannot be acknowledged before
  t=96. So without loss no stale read and no overlap, with either vote rule. With loss, at
  4000 under the vote lease, one member of the old majority (free at about t=84) and two
  servers that lost the leader's last round can elect a leader at t=86–87, before the read is
  answered at t=88: an overlap, but no stale read (`x=2`, handed at t=90, is acknowledged at
  t ≥ 98). Under PreVote the pre-vote round pushes such a leader to t ≥ 90.
- **The fast new leader's lease.** It holds without gaps only while 18 > 8 + R·ρ/1000 (R the
  round trip, 4 ticks at jitter 0 and up to 6 at jitter 1): at 1100 always; at 2000 only at
  jitter 0; at 4000 never. Gaps are fallbacks to ReadIndex.
- **The vote rule at 4000.** Timeouts of 20–40 of a 4000-clock's ticks last 5–10 true ticks,
  about a round trip: under the vote lease alone a candidate that fires before the new leader's
  first message reaches it raises its term and deposes that leader through its refusal; under
  PreVote it stays a pre-candidate. Since ADR-0024's correction (v1.18), a server under PreVote
  with a lease bound also refuses votes while it hears from a leader, so the two arms differ
  only in PreVote's pre-vote round.

### Hypotheses, committed before any run

**Seeded drift (`exp-0033-drift`, 2400 runs):**
- **HA0 (control):** every drift-0 row of both scenarios equals EXP-0028's row of the same
  scenario, seed, jitter, and loss in every shared column (procedure below).
- **HA1 (inside the bound):** in all 300 `drift-lease-1000` runs at drift 47:
  `clock_spread` ≤ 1100, `stale_reads` = 0, `lease_overlaps` = 0, `violations` = 0.
- **HA2 (elections pick fast clocks):** in `drift-lease-1000`, `first_leader_rank` = 1 in at
  least 33 of 100 runs at drift 300 and at least 44 of 100 at drift 900, in each condition;
  and in each condition more runs at 900 than at 300, and more at 300 than at 47. The
  thresholds lie halfway between chance (20) and the timer model (46, 68), rounded down.
- **HA3 (beyond the bound, no fault):** in the 600 `drift-lease-1000` runs at drift 300 and
  900, `stale_reads` = 0; `lease_overlaps` > 0 in at most 2 of 100 runs per drift and
  condition. In the model a newer leader is possible inside the lease in at most 0.21% of runs
  (D = 300), so three or more such runs in a group of 100 have a chance of about 0.1%; loss
  adds a path the model omits (voters that lost the leader's last round).
- **HA4 (drift weakens a later slowdown):** in `drift-lease-250`, the runs with
  `lease_overlaps` > 0 are fewer at drift 300 than at drift 0, and fewer at 900 than at 300, in
  each condition.

**Fast followers (`exp-0033-followers`, 2400 runs):**
- **HB0 (control):** every `drift-lease-250-leasevote` row equals EXP-0028's row in every shared
  column.
- **HB1 (no harm here):** in all 1800 follower runs: `stale_reads` = 0 and `violations` = 0;
  `lease_overlaps` = 0 in every run without loss and in every PreVote run; among the 100
  vote-lease runs at 4000 with loss, `lease_overlaps` > 0 in at most 1 (the path of the
  mechanism above needs two servers to lose the leader's last round).
- **HB2 (the new leader's lease):** runs with `lease_fallbacks` > 0, per scenario and condition:
  at 1100 at most 5 of 100; at 2000 none of the 200 jitter-0 runs (both rules) and at least 40
  of 100 in each jitter-1 condition; at 4000 at least 95 of 100.
- **HB3 (the vote rule):** at 4000 with jitter 1, with and without loss: `leader_terms` > 2 in
  at least 15 of 100 runs under the vote lease, and in at most 2 of 100 under PreVote.

**Exploratory, with no prediction:**
- `first_leader_tick` against the drift; runs at drift 900 where the majority side elected
  nobody before the heal.
- `stale_reads` per drift at rate 250, and how many per run.
- Messages sent and reads answered by t=300 with fast leaders.
- The vote lease against PreVote at rate 250 (PreVote's runs were not in EXP-0028).

**Known before registration:**
- The correction of ADR-0024 (v1.18, before ADR-0029): two `RaftClusterTest` schedules that
  gave a stale lease read with exact clocks (under PreVote alone; with a follower that crashed
  and recovered while the lease held) now give none.
- Unit tests (`ClockTest`, `ClockDriftTest`, `LeaseReadTest`, `RunMetricsTest`,
  `DriftScenarioTest`): among them the demo at seed 0 with followers at 4000 (n5 leads term 3
  at t=96, after n1's lease ended at t=93; 2 reads under a lease, 11 fallbacks, 0 stale) and
  under drift 300 (n4, the fastest, leads and is cut off; at a quarter its clock runs at 298),
  and the drift demo on seeds 1–5 at drift 47 with both vote rules (no overlap).
- Golden masters `drift lease 4000 clock=followers` and `drift lease 1000 drift=300` at seed 0,
  and the fixture `experiment-clocks.plan` (seeds 1–2).
- **Development runs of both plans on seeds 1–100**, with the correction of ADR-0024 in place,
  which shaped these hypotheses (HA2's and HA3's thresholds come from the model):
  - control: the drift-0 rows (600) and the 250 rows of the followers plan (300) equal
    EXP-0028's plan run on the same seeds, in every shared column;
  - `drift-lease-1000`: no stale read and no overlap in 1200 runs; `first_leader_rank` = 1 in
    24, 23, 22 (drift 47), 43, 43, 42 (300), and 60, 59, 60 (900) of 100; `clock_spread` ≤ 1100
    in every run at 47 and in 2 of 100 at 300;
  - `drift-lease-250`, runs with an overlap: 83, 69, 44 (drift 0); 77, 68, 46 (47); 58, 39, 22
    (300); 12, 7, 3 (900); with a stale read: 40, 14, 6; 32, 9, 1; 9, 5, 3; 1, 1, 0;
  - followers: no stale read, overlap, or violation in 1800 runs; runs with fallbacks at 1100:
    0, 0, 2 (vote lease) and 0, 0, 1 (PreVote); at 2000: 0, 73, 64 and 0, 64, 60; at 4000: 100,
    99, 98 and 100, 100, 100; runs with more than two leader terms at 4000: 2, 32, 52 (vote
    lease) and 0, 0, 0 (PreVote);
  - before the correction one row differed (PreVote, followers at 4000, seed 29, jitter 1,
    loss 50: 10 lease reads and no fallback, instead of 3 reads, 1 under the lease, and 2
    fallbacks); every other development row is the same with and without it;
  - the vote lease against PreVote at 250: stale reads in 40, 14, 6 and 18, 7, 1 runs.

None of these used seeds 101–200.

**Counterexamples:**
- HA0, HB0: any differing cell.
- HA1: a run at drift 47 with a spread above 1100, a stale read, an overlap, or a violation.
- HA2: fewer runs with rank 1 than the thresholds (33 at 300, 44 at 900) in some condition,
  or an order broken.
- HA3: a stale read at drift 300 or 900; three or more runs with an overlap in some group.
- HA4: in some condition, as many runs with an overlap at 300 as at 0, or at 900 as at 300, or
  more.
- HB1: any stale read or violation in a follower run; an overlap in a run without loss or
  under PreVote; two or more runs with an overlap among the vote-lease runs at 4000 with loss.
- HB2: more than 5 runs with fallbacks at 1100; any at 2000 without jitter; fewer than 40 at
  2000 with jitter; fewer than 95 at 4000 — in some group.
- HB3: fewer than 15 runs with more than two leader terms under the vote lease, or more than 2
  under PreVote, in some jitter-1 condition at 4000.

## Method and controls

- **Plans:** [exp-0033-drift.plan](data/exp-0033-drift.plan) (two scenarios, twelve
  conditions lines: jitter 0 and 1 without loss and jitter 1 at 50‰, each at drift 0, 47, 300,
  and 900) and [exp-0033-followers.plan](data/exp-0033-followers.plan) (eight scenarios, three
  conditions), seeds 101–200, 4800 runs. Both measure clients, reads, leases, and clocks.
- **Pairing** uses the identity columns: seed, jitter, loss, and drift. A clock's stream
  depends only on the seed and the node, not on jitter or loss, so at one drift the three
  conditions share each seed's rates: they are not independent replications of HA2.
- **The controls (HA0, HB0).** From the repository root:

  ```sh
  D=docs/06-experiments/data; T=$(mktemp -d)
  grep -E '^drift-lease-(1000|250)-leasevote,' $D/exp-0028-runs.csv > $T/old.csv
  grep -E '^drift-lease-(1000|250)-leasevote,[0-9]+,[0-9]+,[0-9]+,0,' $D/exp-0033-drift-runs.csv \
      | cut -d, -f1-4,6-29 > $T/new.csv
  cmp $T/old.csv $T/new.csv                 # 600 rows
  grep -E '^drift-lease-(1000|250)-leasevote,' $D/exp-0028-summary.csv > $T/old-summary.csv
  grep -E '^drift-lease-(1000|250)-leasevote,[0-9]+,[0-9]+,0,' $D/exp-0033-drift-summary.csv \
      | cut -d, -f1-3,5-101 > $T/new-summary.csv
  cmp $T/old-summary.csv $T/new-summary.csv # 6 groups
  grep -E '^drift-lease-250-leasevote,' $D/exp-0028-runs.csv > $T/old-250.csv
  grep -E '^drift-lease-250-leasevote,' $D/exp-0033-followers-runs.csv | cut -d, -f1-28 > $T/new-250.csv
  cmp $T/old-250.csv $T/new-250.csv         # 300 rows
  ```

  The drift runs file has 32 columns: four identity columns, `drift` fifth, EXP-0028's 24
  measured columns (6–29), and the three clock columns; its summary has 113 (four group
  columns, `runs`, and 27 metrics × 4). The followers file has 31 columns (no `drift`). The
  rows keep scenario, condition, seed order, so the filtered files line up with EXP-0028's.
  Any difference stops the analysis until it is explained.
- **The run:** the plans and these hypotheses are committed and pushed before the first run on
  seeds 101–200. The run is from a clean worktree at that commit:
  `java -jar build/chronos.jar report docs/06-experiments/data/exp-0033-drift.plan OUT` and the
  same for the followers plan; the datasets are committed separately. The plans name no
  charts.

## Results

Run at `1a9a001` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18: 4800
runs. Datasets in [data](data/), committed at `3753d83`:
`exp-0033-drift-runs.csv`, `exp-0033-drift-summary.csv`,
`exp-0033-followers-runs.csv`, and `exp-0033-followers-summary.csv`. The
controls ran first, by the commands above.

| Hypothesis | Result |
|---|---|
| HA0 control | **Supported:** the 600 drift-0 rows equal EXP-0028's in every shared column, and their 6 summary groups too |
| HA1 inside the bound | **Supported:** all 300 runs at drift 47 had `clock_spread` ≤ 1100 (at most 1095), no stale read, no overlap, no violation |
| HA2 elections pick fast clocks | **Supported:** `first_leader_rank` = 1 in 28, 27, 28 runs at drift 47, 43, 42, 43 at 300, and 64, 65, 63 at 900 (thresholds 33 and 44; chance 20; the model 25, 46, 68) |
| HA3 beyond the bound, no fault | **Supported:** no stale read and no overlap in any of the 600 runs at drift 300 and 900 |
| HA4 drift weakens a later slowdown | **Supported:** runs with an overlap at rate 250: 88, 58, 6 (drift 0, 300, 900) without jitter; 71, 40, 8 with jitter; 48, 22, 2 with loss |
| HB0 control | **Supported:** the 300 `drift-lease-250-leasevote` rows equal EXP-0028's |
| HB1 no harm here | **Supported:** no stale read and no violation in the 1800 follower runs; one overlap, in one of the 100 vote-lease runs at 4000 with loss (seed 107, two leader terms, no stale read), the most the hypothesis allowed |
| HB2 the new leader's lease | **Supported:** runs with fallbacks at 1100: 0, 0, 2 under both rules; at 2000: 0 at jitter 0, 71 and 64 (vote lease) and 65 and 68 (PreVote) with jitter; at 4000: 100, 99, 98 and 100, 100, 99 |
| HB3 the vote rule | **Supported:** at 4000 with jitter, runs with more than two leader terms: 33 and 52 under the vote lease, 0 and 0 under PreVote |

**Exploratory** (no prediction):
- **The first election:** the first leader's tick averaged 28.0, 28.1, 28.2, and
  23.6 at drift 0, 47, 300, and 900; at 900 the fastest clocks elect sooner. In 3
  of the 300 runs at drift 900 only one leader term was seen: the majority side
  elected nobody before the heal. `clock_spread` reached 1812 at drift 300 and
  17 799 at 900.
- **Stale reads at rate 250:** 45, 46, 34, and 0 in all at drift 0, 47, 300,
  and 900, at most 1, 2, 4, and 0 in one run.
- **The vote rule at rate 250:** runs with a stale read, vote lease against
  PreVote: 29 and 30 without jitter, 12 and 2 with jitter, 4 and 1 with loss.
- **Fast leaders cost reads under a lease:** at 4000 a run answered 10.7 reads
  on average, only 1.6 to 1.8 of them under the lease; at 1100 about 14.1, all
  but a few under it. Messages sent rose from about 440 (1100) to about 1110
  (4000) under the vote lease; PreVote sent 5 to 7% more.

## Analysis and limitations

- **Inside the bound the lease held,** as derived: no stale read and no
  overlap at drift 47, with every pair of clocks within the bound.
- **Seeded drift beyond the bound did not break the lease by itself.** At
  drift 300 and 900 no run went stale or overlapped: the cut-off leader was
  usually a fast clock, so its lease ended early, and a newer leader needed the
  slower voters. Elections picked the fastest clock in about 43% and 64% of
  runs, close to the timer model's 46% and 68%.
- **Drift weakened EXP-0028's slow-leader fault:** a quarter of a fast clock is
  less slow against the voters, so runs with an overlap fell from 88 to 6
  without jitter as drift rose from 0 to 900.
- **Fast followers broke the promise once and no read:** the single overlap was
  the path the mechanism allowed (two voters that lost the leader's last round,
  under the vote lease, with loss). Their cost is liveness and lease value: at
  4000 nearly every run fell back to ReadIndex, and the vote lease alone saw
  extra leader terms in a third to a half of the runs, PreVote in none.
- **Limits:** one demo, one cluster and timing, three conditions; clients'
  clocks exact; a rate drawn once per run, without wander; an overlap is
  counted only where a lease answer was sent; the conditions share each seed's
  clock draws, so they are not independent replications of HA2; finite seeded
  runs are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-24 | `1a9a001` | 4800 runs on seeds 101–200; HA0–HA4 and HB0–HB3 supported |

[EXP-0028](EXP-0028-lease-reads.md) ·
[ADR-0029](../05-decisions/0029-clocks-continued.md) ·
[Experiments](index.md)
