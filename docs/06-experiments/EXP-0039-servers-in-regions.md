---
title: "EXP-0039 — Servers in regions, and serializable reads at a near server"
type: experiment
status: verified
created: 2026-10-28
updated: 2026-11-03
tags: [chronos]
---

# EXP-0039 — Servers in regions, and serializable reads at a near server

## Question and hypothesis

[ADR-0035](../05-decisions/0035-servers-in-regions.md) places servers in
regions and adds serializable reads. Two questions, from the backlog's "so that
a follower read can be nearer than the leader and the follower-read trade-off
can turn" ([EXP-0026](EXP-0026-pipelining-and-follower-reads.md),
[EXP-0031](EXP-0031-one-round-for-many-reads.md)):

1. When a reader's server is near and the leader far, are follower reads
   faster, or lighter on the links between regions, than reads at the leader?
2. What does a read that asks nobody (`serializable`) save, and how often is it
   stale?

**Scenario:** the `readers` demo (ADR-0022), unchanged: five servers, one writer
handed `x=1`…`x=4` from t=40, three readers each reading `x` twelve times from
t=45 with a window of 4, a 40-tick client timeout, horizon t=300. Arms:
`read-index` and `follower`, each without and with read batching (ADR-0027), and
`serializable`. **Part A** runs them on the demo's own cluster (one latency, 2
ticks). **Part B** places the servers in regions `abbaa` (n1, n4, n5 in `a`; n2,
n3 in `b`), 2 ticks apart within a region and `f` = 2, 4, or 8 between two. Each
client sits with a server: the writer with n1, readers n7, n8, n9 with n2, n3,
n4, their homes in `follower` and `serializable` modes. So readers n7 and n8 sit
in `b`, n9 in `a`. Far 2 is the control (every link 2 ticks), far 4 sits inside
every timer, and far 8 sits exactly on the follower's give-up boundary: a
follower's read-index round to a leader in `a` takes `2·8 + 4 = 20` ticks, the
minimum election timeout, a tie the scheduler decides by insertion order.

### Mechanisms, derived from the rules before registration

At jitter 0 without loss. `d` is a one-way latency; a reader's trip home is
`c = 4` ticks. A **qualifying** run is one whose first leader was elected before
t=40 and kept leading (`first_leader_tick` < 40, `leader_terms` = 1).

- **Why a follower read cannot be faster.** At the leader a read takes
  `2·d(c, L) + M(L)`, where `M(L)` is the leader's round to its nearest
  majority; at a follower `2·d(c, F) + 2·d(F, L) + M(L)` plus any wait for the
  follower's next request. With two latency levels `d(c, L) ≤ d(c, F) +
  d(F, L)` always, so follower reads are never faster per read under a stable
  leader.
- **`M(L)`:** 4 for a leader in `a` (two near servers); `2f` for a leader in `b`
  (it needs a server in `a`).
- **Reads at the leader (`read-index`):** each reader sends its first four reads
  to its first guess, n1; if n1 does not lead it refuses them with a hint. So
  `read_ticks` = **48f + 192** when n1 leads (n7, n8: `2f + 4` per read; n9: 8),
  **64f + 208** when n4 or n5 leads (the same plus the refusals: `4 × 2f` for n7
  and n8, `4 × 4` for n9), and **112f + 112** when n2 or n3 leads. At `f` = 2
  these are EXP-0026's 288 and 336.
- **Follower reads:** a follower keeps one read-index request outstanding, so of
  a reader's first window the first read takes `c + R`, the three behind it
  `c + 2R`, and each later read `2R`, where `R = 2·d(F, L) + M(L)`: per reader
  `4c + 23R`; a reader whose home leads reads at the leader, `12 × 8`. So
  **92f + 416** when n1 or n5 leads, **92f + 312** when n4 leads, and
  **162f + 172** when n2 or n3 leads (EXP-0026's 600 and 496 at `f` = 2). These
  hold while the follower's give-up timer does not interrupt a request: it gives
  up a request after the minimum election timeout, 20 ticks (ADR-0022), and when
  the grant arrives in the same tick the timer, scheduled first, fires first.
  For a leader in `a`, `R = 2f + 4` reaches 20 at `f` = 8; for a leader in `b`,
  `R = 4f` (n9) reaches 20 at `f` = 5. So the formulas hold for every leader at
  `f` ≤ 4 and for leaders in `a` up to `f` = 7, and fail at `f` = 8 for every
  leader: there every request whose round reaches 20 ticks is given up (from n2
  and n3 under a leader in `a`; from every home but the leader under a leader in
  `b`, whose own round takes 2f = 16) and its reads are refused with the leader
  as hint. The readers' own 40-tick timer can fire too (from `f` = 7 for
  readers in `b`), but it does not change `read_ticks`: the client sends the
  read again, and the first answer still completes it. Far 8 sits exactly on the
  give-up boundary: with a minimum timeout of 21 the formulas would hold there
  for leaders in `a`.
- **Serializable reads:** answered by the home at once: `read_ticks` = **36 × 4
  = 144** at any `f` and with any leader. With jitter 1, each of a read's two
  messages may take one tick more: 144 to 216, and the same at every `f`
  (each reader–home link is near, and its draws do not depend on the latency).
  A read is stale when its home has not yet applied a write acknowledged before
  the read began, which happens while followers learn of a commit one message
  after the writer does.
- **Far messages.** Every message between `a` and `b`. Replication and heartbeats
  cross in every arm, and the writer's requests when the leader is in `b`. Reads
  at the leader add a crossing each way per read for each reader in the other
  region; follower reads add one round trip per read-index request (one per
  batch) from a home in the other region; serializable reads never leave the
  reader's region. Batching at the leader cuts its probe rounds, not the
  readers' crossings. So follower reads can carry fewer far messages than one
  round per read at the leader; in development, unbatched follower reads rarely
  beat a leader that batches its own rounds, batched ones often did at far 4,
  and neither did once the far round trip reached the follower's give-up time.
- **Where the first leader lands.** A candidate in `b` needs a far vote, one in
  `a` two near votes, so as `f` grows the first leader sits in `a` more often
  than its 3 in 5 share.
- **`f` = 2 is the uniform cluster:** every link takes 2 ticks, exactly as in
  Part A.

### Hypotheses, committed before any run

"Per read" is `read_ticks / client_reads`. A **pair** is two runs with the same
seed, conditions, and (in Part B) far latency. Loss-free conditions are jitter 0
and jitter 1 without loss.

**Part A (`exp-0039-control`, 1500 runs):**

- **HA0 (safety):** `violations` = 0 and `client_duplicates` = 0 in every run;
  `stale_reads` = 0 in every run of the four linearizable arms.
  *Counterexample:* any run otherwise.
- **HA1 (control):** below their provenance lines, the first 1201 lines of the
  runs table and the first 13 of the summary equal EXP-0031's committed tables
  ([runs](data/exp-0031-readers-runs.csv), [summary](data/exp-0031-readers-summary.csv))
  line for line. *Counterexample:* any differing line.
- **HA2 (serializable timing):** in `readers-serializable`, `read_ticks` = 144
  in all 100 runs at jitter 0, and between 144 and 216 with `client_reads` = 36
  in all 100 at jitter 1 without loss. *Counterexample:* any run outside.
- **HA3 (serializable staleness):** `stale_reads` > 0 in at least 20 of the 100
  `readers-serializable` runs in each condition. *Counterexample:* fewer in any.

**Part B (`exp-0039-regions`, 4500 runs):**

- **HB0 (safety):** as HA0, in every run.
- **HB1 (far = near):** at `far` = 2, every run's line equals the Part A run's
  with the same scenario, seed, and conditions in all 28 columns the tables
  share, and `far_messages` = 0. *Counterexample:* any differing cell, any far
  message at `far` = 2.
- **HB2 (serializable reads ignore distance):** `readers-serializable` has
  `read_ticks` = 144 in every jitter-0 run at every far latency, and equal
  `read_ticks` at `far` = 2, 4, and 8 for each seed in both loss-free
  conditions. *Counterexample:* any other value or unequal triple.
- **HB3 (reads at the leader, by leader):** at jitter 0 at least 95, 80, and 70
  runs of `readers-read-index` qualify at `far` = 2, 4, 8, and every qualifying
  run has `read_ticks` = 48f + 192 (first leader n1), 64f + 208 (n4, n5), or
  112f + 112 (n2, n3). *Counterexample:* fewer qualifying runs, or one
  qualifying run off its value.
- **HB4 (follower reads, by leader):** at jitter 0 and `far` = 2 and 4, every
  qualifying `readers-follower` run has `read_ticks` = 92f + 416 (n1, n5),
  92f + 312 (n4), or 162f + 172 (n2, n3). *Counterexample:* one off its value.
- **HB5 (follower reads are never faster):** in every loss-free pair in which
  both runs keep one leader term (`leader_terms` = 1), at every far latency, per
  read `readers-follower` > `readers-read-index` and
  `readers-follower-batchreads` > `readers-read-index-batchreads`. Pairs with
  more terms are reported, not claimed. *Counterexample:* one such pair with the
  follower arm not slower.
- **HB6 (serializable reads are faster):** in every loss-free pair at every far
  latency, per read `readers-serializable` < each of the four other arms.
  *Counterexample:* one pair otherwise.
- **HB7 (the far-8 follower read is interrupted):** at `far` = 8 and jitter 0,
  every qualifying `readers-follower` run whose first leader is n1, n4, or n5 has
  `read_ticks` above its value in HB4's formula (1152 for n1 and n5, 1048 for
  n4). *Counterexample:* one run at or below.
- **HB8 (the first leader moves to the larger region):** in `readers-read-index`
  at `far` = 8, the first leader is n1, n4, or n5 in at least 70 of 100 runs at
  jitter 0 and at jitter 1 without loss, and in at least 10 more runs than at
  `far` = 2 in each. *Counterexample:* fewer.
- **HB9 (traffic between regions):** (a) at `far` = 4 and 8 in every condition,
  `far_messages` of `readers-serializable` is below both batching arms' in every
  pair; (b) at `far` = 4, unbatched follower reads send fewer far messages than
  unbatched reads at the leader in at least 90 of 100 pairs at jitter 0 and in
  at least 85 of 100 at jitter 1 without loss; (c) at `far` = 8 in each
  condition, `readers-read-index-batchreads` sends fewer far messages than
  `readers-follower` in at least 90 of 100 pairs. *Counterexample:* (a) one
  pair; (b), (c) fewer pairs.
- **HB10 (serializable staleness):** `stale_reads` > 0 in at least 20 of 100
  `readers-serializable` runs in each far latency and condition.
  *Counterexample:* fewer in any group.

**Not hypotheses (reported as found):** values under loss; how many follower
reads are answered by the horizon at `far` = 8; `busiest_messages`;
`first_leader_tick`; how staleness changes with the far latency; HB5's pairs in
which a run had more than one leader term; batched follower reads against a
batching leader in far messages.

**Known before registration:**
- EXP-0026's and EXP-0031's committed results, which HA1 reproduces by
  construction and HB3 and HB4 extend: at far 2 their values are EXP-0026's 288,
  336, 600, and 496. A jar built at `6ba504f` (EXP-0031's revision, whose source
  digest is the one in EXP-0031's committed provenance line) gives EXP-0031's
  tables on seeds 1–100 identical to those of the v1.24 planning base and of
  v1.23's build: nothing since v1.16 changed this scenario there.
- The hand derivations above and the unit tests: `RegionsScenarioTest` on seeds
  0–2 (48f + 192 and 64f + 208 at f = 2, 4, 6, 8; 92f + 416 and 92f + 312 at
  f = 2, 4, 6; 144 at f = 2, 4, 8; the far-8 give-up at t=67, in the tick the
  grant arrives), the fixtures at seed 0 (`readers serializable`: 144 read
  ticks, 12 stale; `readers follower regions=abbaa far=8`: 1740 read ticks, 18
  give-ups), and the fixture plan `experiment-regions.plan` on seeds 1–2.
- Development runs of both plans on seeds 1–100, by the planner, the plan's
  auditor, and the builder, which set the thresholds: 0 violations, 0 duplicate
  executions, and 0 stale reads in the linearizable arms in 6000 runs; the
  control's first 1201 and 13 lines equal EXP-0031's plan on the same seeds;
  1500 of 1500 far-2 rows equal on the 28 shared columns; serializable
  `read_ticks` 144 in every jitter-0 run and 169–192 at jitter 1; qualifying
  runs 100, 94, and 85 at far 2, 4, and 8, each on its formula (read-index at
  far 2, 4, 8; follower at far 2 and 4); HB5 in 100 of 100 loss-free pairs in
  all 12 groups (lossy: 96, 98, 98 unbatched, 96, 100, 99 batched); HB6 in 100
  of 100 loss-free pairs; HB7 in 79 of 79 (smallest margin 484 ticks); first
  leader in `a` in 61, 70, 88 runs at jitter 0 and 59, 69, 87 at jitter 1 (far
  2, 4, 8); HB9 (a) in 100 of 100 pairs in all 12 comparisons, (b) 99, 100, and 93
  (the last lossy) at far 4, (c) 100, 100, 100 at far 8; runs with a stale
  serializable read 35 to 80 per group; `readers-follower` answered all 36
  reads in 176 of 200 loss-free runs at far 8 (batched: 170).
- Batched follower reads against a batching leader in far messages, pairs of
  100 with strictly fewer (jitter 0 / jitter 1 / at 50‰): 68, 47, 35 at far 4
  and 0, 0, 2 at far 8; unbatched follower reads: 1, 8, 15 at far 4 and 0, 0, 0
  at far 8.
- Why the read-index arm's far messages fall from far 4 to far 8 even with a
  leader in `a`: at seed 0, from 620 to 490, entirely in `AppendEntries` and
  `AppendReply` between n1 and n2 or n3 (replication traffic, not client
  messages: client messages and votes are equal), extra sends in ticks where
  rounds and replies meet.
- A sweep of every catalog demo on placed clusters (seeds 1–5, far 2, 4, 8, and
  12): far 2 gave the demos' own traces in all 4160 pairs; violations only in
  the drift-lease demo's designed stale lease reads; the two membership demos
  whose first four members `abbaa` splits 2–2 ended in their explicit "no
  leader" failure in 23 runs at far 8 and 12. The plan's auditor also ran a
  search of 16 000 random fault stories on placed clusters with serializable
  readers (0 bad).
- Neighbouring timings and far latencies (the auditor's development runs, seeds
  1–100, jitter 0, qualifying runs): `readers-follower` runs with a leader in
  `a` match HB4's formula at far 7 (77 of 77) and at far 8 with a minimum
  timeout of 21 (77 of 77), 22 (74 of 74), and 24 (63 of 63), so HB7 depends on
  the give-up tie at exactly 20; with a leader in `b` the formula fails from
  far 5 (0 of 22). HB5 had two counterexamples in 5400 unbatched pairs, at
  timeouts 18–38 and 19–39 (seed 39, far 8, jitter 1), both with 3 or 4 leader
  terms, hence its restriction to pairs with one term. HB9(b) at jitter 1 gave
  89 at 18–38 (otherwise 96 to 100) and 78 and 74 at far 5, hence 85 at jitter 1.

None of these used seeds 101–200.

## Method and controls

- **Plans:** [exp-0039-control.plan](data/exp-0039-control.plan) and
  [exp-0039-regions.plan](data/exp-0039-regions.plan), seeds 101–200.
- **Commands,** from a clean worktree at the pre-registration commit:

  ```sh
  java tools/Chronos.java build
  for p in control regions; do
      java -jar build/chronos.jar report docs/06-experiments/data/exp-0039-$p.plan OUT
  done
  ```
  The CSVs are copied into `docs/06-experiments/data/` and committed separately;
  the charts are not committed.
- **HA1's check, before any hypothesis is read** (D = `docs/06-experiments/data`):

  ```sh
  for T in runs summary; do
      N=$(tail -n +2 D/exp-0031-readers-$T.csv | wc -l)
      diff <(tail -n +2 D/exp-0031-readers-$T.csv) <(tail -n +2 OUT/exp-0039-control-$T.csv | head -n "$N")
  done
  ```
  N is 1201 and 13; both diffs must be empty.
- **HB1's check:** join the regions table's `far` = 2 rows with the control's on
  (scenario, seed, jitter, loss) and compare the other 24 columns both tables
  have.
- **The run:** the plans and these hypotheses are committed and pushed before the
  first held-out run.

## Results

Run on 2026-11-03 from a clean worktree at the pre-registration commit
`068e1f0` (pushed before the run), with Eclipse Temurin `25.0.4.1+1-LTS` on Linux
6.18, source digest `b7f4bf90…`. 6000 runs; datasets committed as `8263832`
(each plan's run and summary tables: [the control's runs](data/exp-0039-control-runs.csv)
and [the regions plan's runs](data/exp-0039-regions-runs.csv)). HA1's two diffs
were run first and were empty. The hypotheses were then read with a scratch
script that applies each one as written.

| Hypothesis | Verdict | What the data show |
|---|---|---|
| HA0 | Supported | 0 violations and 0 duplicate executions in 1500 runs; 0 stale reads in the four linearizable arms |
| HA1 | Supported | Both diffs empty: the control's run table (1200 rows) and summary (12 rows) begin with EXP-0031's |
| HA2 | Supported | `readers-serializable`: `read_ticks` = 144 in all 100 runs at jitter 0; 171 to 195, with 36 reads, in all 100 at jitter 1 |
| HA3 | Supported | Runs with a stale serializable read: 66, 49, and 52 of 100 (jitter 0, jitter 1, 50‰) |
| HB0 | Supported | 0 violations and 0 duplicate executions in 4500 runs; 0 stale reads in the linearizable arms |
| HB1 | Supported | All 1500 rows at far 2 equal the control's on the 28 shared columns, with no far message |
| HB2 | Supported | `read_ticks` = 144 in every jitter-0 run at far 2, 4, and 8; equal across the three far latencies for all 200 loss-free seeds |
| HB3 | Supported | Qualifying `readers-read-index` runs at jitter 0: 100, 94, and 85 at far 2, 4, and 8 (at least 95, 80, 70), every one on its leader's formula |
| HB4 | Supported | Every qualifying `readers-follower` run at jitter 0 on its leader's formula at far 2 (100 runs) and far 4 (94) |
| HB5 | Supported | Follower reads slower per read in every loss-free pair with one leader term: 100 of 100 at far 2 and 4, 100 and 98 of 98 at far 8 (jitter 0, jitter 1), unbatched and batched alike |
| HB6 | Supported | Serializable reads faster per read than all four other arms in every loss-free pair (600) |
| HB7 | Supported | All 73 qualifying far-8 follower runs with a first leader in `a` above HB4's formula (smallest margin 484 ticks) |
| HB8 | Supported | First leader in `a` at far 8: 85 runs at jitter 0 and 85 at jitter 1 (at least 70), against 61 and 62 at far 2 |
| HB9 | Supported | (a) 100 of 100 pairs at far 4 and 8 in every condition; (b) 100 and 100 at far 4 (at least 90 and 85); (c) 100, 100, and 100 at far 8 (at least 90) |
| HB10 | Supported | Runs with a stale serializable read: 66, 49, 52 at far 2; 61, 39, 41 at far 4; 73, 58, 54 at far 8 (at least 20) |

**Reported as found, with no prediction:**
- **Follower reads answered by the horizon at far 8:** all 36 reads in 169 of
  the 200 loss-free `readers-follower` runs and 163 of `readers-follower-batchreads`
  (every run at far 2 and 4, and every run of the other arms).
- **Mean `read_ticks` at jitter 0** (far 2, 4, 8): reads at the leader 325.44,
  481.60, 763.12; batched 369.44, 560.96, 856.96; follower reads 539.68,
  780.48, 1717.91; batched 578.64, 942.20, 1792.36; serializable 144 at every
  far latency.
- **Staleness with the far latency:** stale serializable reads, summed over
  the 100 seeds, 624, 612, and 908 at jitter 0; 219, 125, and 341 at jitter 1;
  169, 122, and 252 under 50‰ (far 2, 4, 8).
- **`busiest_messages`** (means at jitter 0, far 2, 4, 8): reads at the leader
  986.50, 949.67, 899.10; serializable 352.42, 375.99, 388.30.
- **`first_leader_tick`** (means): 26.90, 30.13, and 34.43 at jitter 0, 28.34,
  32.16, and 36.43 at jitter 1.
- **HB5's pairs with more than one leader term:** none without loss at far 2
  and 4, two at far 8 (jitter 1), all slower; under 50‰, 4 to 11 per group,
  with one pair in two groups where the follower arm was not slower.
- **Batched follower reads against a batching leader in far messages** (pairs
  of 100 with strictly fewer, jitter 0 / jitter 1 / 50‰): 67, 37, 38 at far 4;
  0, 0, 1 at far 8.
- **Under 50‰**, serializable reads were faster than every other arm in 99 of
  100 pairs at far 2 and all 100 at far 4 and 8.

**What this does not show.** Two latency levels in one placement (`abbaa`);
symmetric links; no client region of its own; read times at a fixed timing
(20–40, heartbeat 8), where far 8 sits on the follower's give-up boundary;
staleness counted in reads, not in how old a value was; finite seeded runs,
not a proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-28 | — | Planned; hypotheses committed before the first run |
| 2026-11-03 | `a592202` | Pre-registered: the record with the build audit's one wording fix, and the two plans, pushed before any run on seeds 101–200 |
| 2026-11-03 | `068e1f0` | Run on seeds 101–200 from the pre-registration commit (datasets `8263832`): HA0–HA3 and HB0–HB10 supported |

[EXP-0026](EXP-0026-pipelining-and-follower-reads.md) ·
[EXP-0031](EXP-0031-one-round-for-many-reads.md) ·
[ADR-0035](../05-decisions/0035-servers-in-regions.md) ·
[Experiments](index.md)
