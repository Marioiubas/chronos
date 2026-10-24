---
title: "EXP-0031 — One probe round for many reads"
type: experiment
status: verified
created: 2026-10-24
updated: 2026-10-24
tags: [chronos]
---

# EXP-0031 — One probe round for many reads

## Question and hypothesis

[ADR-0027](../05-decisions/0027-one-probe-round-for-many-reads.md) lets a leader
keep one probe round outstanding and start the next one for every read that
waited (Ongaro 2014, §6.4: "a single round of heartbeats for any number of
read-only queries"). Three questions, in
[EXP-0026](EXP-0026-pipelining-and-follower-reads.md)'s readers demo:
1. **The load.** How many rounds and messages does it spare the leader?
2. **The price.** How much longer does a read take?
3. **Against follower reads.** EXP-0026 found follower reads lighter at the
   busiest server but slower. Is a batching leader lighter still?

**Scenario:** the `readers` demo (ADR-0022), unchanged: five servers, latency 2,
timeouts 20–40, heartbeat 8, to t=300; a writer n6 writes `x=1` to `x=4` from
t=40, one at a time; readers n7–n9 each read `x` twelve times from t=45 with
four reads in flight, at the leader (`read-index`) or at their homes n2, n3,
n4 (`follower`). The arms are the scenario names without and with
`-batchreads`.

### Mechanisms at jitter 0, derived before registration

As in EXP-0026, these hold when the first leader L is elected before t=40 and
keeps leading ("qualifying" seeds). Every message takes 2 ticks. A round
started at tick s is confirmed at s+4, when the second follower's echo arrives,
and an answer sent at u reaches its reader at u+2. Within a tick, whether a read
arrives before or after the echoes that confirm the outstanding round does not
change the tick at which the next round starts: either way it starts in that
tick.

**`read-index` mode.** Let a be the tick the first window reaches L: 47 when n1
leads, else 51 (n1 refuses each first read with a hint, 4 ticks more).

| Tick | With batching |
|---|---|
| a | 12 queries arrive (n7's four, then n8's, then n9's). n7's first starts round 1; 11 wait |
| a+4 | Round 1 confirmed: n7's first answered; round 2 starts for the 11 |
| a+8 | n7's fifth arrives (sent at a+6); round 2 confirmed: 11 answered; round 3 for n7's fifth |
| a+12 | 11 queries arrive (sent at a+10); round 3 confirmed; round 4 for the 11 |
| a+16 | n7's ninth arrives; round 4 confirmed; round 5 for it |
| a+20 | 11 queries arrive; round 5 confirmed; round 6 for them |
| a+24 | Round 6 confirmed: the last 11 answered (they reach the readers at a+26) |

- **Rounds: 6**, against one per query, 36, without batching.
- **Read ticks: off + 44.** Without batching every read is answered 4 ticks after
  it reaches L. With batching, the first window's 11 waiting reads are answered at
  a+8 instead of a+4; every later read is answered 4 ticks after it arrives,
  because the outstanding round is confirmed in the tick its window arrives.
  11 × 4 = 44, so 332 when n1 leads (288 + 44) and 380 otherwise (336 + 44).
- **Busiest server: off − 504.** L is the busiest server in both arms. The writer
  appends one write every 8 ticks, at a+3, a+11, and a+19 (n1 leading: x=2 at
  t=50, x=3 at 58, x=4 at 66; otherwise each 4 ticks later, like the readers),
  the same in both arms. So every echo of a round that arrives at a+4, a+12, or
  a+20 finds its follower one entry behind, and L sends that follower the entry
  again; the resend's reply 4 ticks later finds it caught up. Per window w,
  arriving at a_w = a, a+8, a+16:
  - without batching: 12 rounds at a_w, 48 `AppendEntries`; their 48 echoes at
    a_w+4, each with a resend (48 more); 48 replies at a_w+8;
  - with batching: 1 round at a_w (4), its 4 echoes at a_w+4 with 4 resends, and
    the next round for the 11 at a_w+4 (4), whose 4 echoes and the 4 resends'
    replies arrive at a_w+8 caught up. Inside `onAppendReply` the next round goes
    out before the reply's own resend (ADR-0027's drain runs in `confirmReads`);
  - so 84 fewer `AppendEntries` sent and 84 fewer replies received per window,
    168 per window, 504 in three. Queries, answers, heartbeats, and the
    writer's messages are the same in both arms, at other ticks.
- The golden master at seed 0 (n1 leads) shows it: `read-ticks=332`,
  `busiest=n1:472` against 976, 192 `AppendEntries` from n1 against 444, the last
  answers at t=73.

**`follower` mode, no home leads (n1 or n5 leads).** Each home follower gets its
reader's first query at t=47 and asks L at once; the requests arrive at t=49 in
the order n2, n3, n4.
- n2's starts round 1; n3's and n4's wait, and get round 2 at t=53, 4 ticks
  late. From then on each of n2's requests arrives in the tick the pair's round
  is confirmed, and the pair's in the tick n2's is: no further wait.
- **Rounds: 12** (n2's six alone, the pair's six together), against 18, one per
  request.
- **Read ticks: 600 + 32 = 632.** The late grant delays n8's and n9's first four
  reads (the first, and the three that queued behind it at the follower) by 4
  ticks each: 2 × 4 × 4 = 32. Their later reads start 4 ticks later and take as
  long as before.

**`follower` mode, a home leads (n2, n3, or n4; 496 without batching).** Its
reader reads at L directly; the other two homes send requests.
- t=47: the direct reader's four queries arrive; its first starts round 1, three
  wait. t=49: both requests arrive and wait.
- t=51: round 2 for the three queries and both requests (the requests 2 ticks
  late, the queries 4). From then on the direct reader's windows and the
  followers' requests arrive in the ticks the outstanding round is confirmed
  (rounds 3–6 at t=55, 59, 63, 67), until the direct reader's last answer at
  t=71.
- t=75: both followers' fourth requests arrive together; the first starts round
  7, the other waits until t=79 (round 8). From then on the two alternate
  without waiting (rounds 9–12).
- **Rounds: 12**, against 24 (twelve queries and twelve requests).
- **Read ticks: 496 + 44 = 540:** the direct reader's three waiting first-window
  queries, 4 ticks each (12); each follower reader's first four reads, 2 ticks
  each (16); the late follower's three reads behind its fourth request and the
  read after them, 4 ticks each (16). Which follower is late does not change the
  sum.

**Not derived:** the busiest server's saving in `follower` mode. It depends on
which writes the rounds' echoes find unacknowledged, which depends on the leader;
development runs gave 24 (n5 leading), 72 (n2–n4) and 96 (n1) fewer messages.

**With jitter or loss** nothing above is exact. Every round serves at least one
read, so batching needs no more rounds than one per read that reaches the leader;
a read that waits pays the time until the outstanding round is confirmed. Loss
can change how many reads reach the leader (retries), so these are directions,
not counts.

### Hypotheses, committed before any run

- **H0 (safety):** `violations` = 0, `stale_reads` = 0, and `client_duplicates`
  = 0 in all 1200 runs.
- **H1 (control):** the 600 runs without batching reproduce EXP-0026's
  `exp-0026-readers-runs.csv` row for row, and its summary's six groups, by the
  procedure below.
- **H2 (rounds at jitter 0):** at least 90 of the 100 seeds qualify
  (`first_leader_tick` < 40 and `leader_terms` = 1 in all four runs at jitter
  0). In each qualifying seed: `read-index` has `probe_rounds` 36 without and 6
  with batching; `follower` has 12 with batching, and without it 18 where its
  `read_ticks` is 600 and 24 where it is 496.
- **H3 (load at jitter 0):** in each qualifying seed, `read-index`'s
  `busiest_messages` with batching equals the value without, minus 504. In all
  100 `follower` pairs, it is lower with batching.
- **H4 (the price at jitter 0):** in each qualifying seed, `read-index`'s
  `read_ticks` with batching equals the value without, plus 44; `follower`'s is
  632 where it was 600 and 540 where it was 496.
- **H5 (jitter 1, no loss):** in both modes, `probe_rounds` is lower with
  batching and `read_ticks` at least as high, in all 100 pairs. In `read-index`
  mode `busiest_messages` is lower with batching in all 100 pairs, and
  `probe_rounds` with batching is at most 10 in every run. In `follower` mode
  `busiest_messages` is lower in at least 90 of 100 pairs, and its mean is
  lower.
- **H6 (all reads answered):** `client_reads` = 36 in all 800 loss-free runs.
- **H7 (a batching leader against follower reads):** at jitter 0, and at jitter
  1 without loss, `readers-read-index-batchreads` has lower `busiest_messages`
  and lower `read_ticks` than `readers-follower` (without batching) in all 100
  pairs of each condition.
- **H8 (rounds under loss):** at jitter 1 with 50‰, `read-index`'s
  `probe_rounds` is lower with batching in all 100 pairs.

**Exploratory, with no prediction:** the lossy condition's load and read ticks
in both modes, and its `follower` rounds; the followers' read-index requests and
the ones they gave up (ADR-0027's `readindex` limit; counted from traced seeds,
as EXP-0026 did); leader churn; rounds per read.

**Known before registration:**
- **EXP-0026's published rows on seeds 101–200.** With H1, H3, and H4 the
  jitter-0 values of every qualifying held-out run follow from them. At jitter 0
  this experiment tests the mechanism (the exact differences) and the control,
  not new values. H7 at jitter 0 follows from them too: `read-index` with
  batching is at most 1010 − 504 = 506 messages against `follower`'s at least
  504, and the rows give a margin of at least 36 in every pair; its read ticks
  are at most 380 against at least 496. H5, H7 at jitter 1, and H8 are not
  implied by any published row.
- The unit tests, among them the golden masters at seed 0 and the mechanism on
  development seeds 1–5.
- **Development runs on seeds 1–100** (the planning prototype; 1200 runs, and
  again, row for row the same, with the build that will run the experiment):
  - 0 violations, 0 stale reads, 0 duplicates; 36 reads answered in all 1200
    runs.
  - Jitter 0: all 100 seeds qualified. `read-index`: rounds 36 → 6, read ticks
    +44, busiest −504 in all 100 (pairs (288, 332) in 24 seeds, (336, 380) in 76).
    `follower`: rounds 18 → 12 in 39 seeds and 24 → 12 in 61; read ticks 600 →
    632 and 496 → 540 in the same seeds; busiest lower in all 100, by 24 (15
    seeds), 72 (61), or 96 (24).
  - Jitter 1: rounds lower in all 100 pairs of both modes (`read-index` 6–8 with
    batching); read ticks higher in all 100 (by 42–134 and 36–172); busiest
    lower in all 100 `read-index` pairs (by 208–500) and 97 `follower` pairs
    (means 618.06 → 521.53).
  - Jitter 1, 50‰: `read-index` rounds 36–43 → 8–22, lower in all 100; busiest
    lower in all 100; read ticks higher in all 100. `follower`: rounds lower in
    99, busiest in 98, read ticks higher in only 83.
  - H7's comparison: lighter in 100, 100, and 98 of 100 pairs (jitter 0, jitter
    1, 50‰); faster in 100, 100, and 85.
  - None of these used seeds 101–200.

**Counterexamples:**
- H0: any violation, stale read, or duplicate.
- H1: any differing control line.
- H2–H4: fewer than 90 qualifying seeds, or a qualifying seed with another
  value; a `follower` pair at jitter 0 that is not lighter with batching.
- H5: a pair against its rule, a `read-index` batching run with more than 10
  rounds, fewer than 90 lighter `follower` pairs, or a mean that is not lower.
- H6: a loss-free run with fewer than 36 reads.
- H7: a pair where the batching leader is not lighter, or not faster.
- H8: a lossy `read-index` pair whose rounds are not lower with batching.

## Method and controls

- **Plan:** [exp-0031-readers.plan](data/exp-0031-readers.plan): four scenarios,
  jitter 0 and 1 without loss and jitter 1 at 50‰, seeds 101–200, 1200 runs,
  measuring clients, reads, load, and rounds.
- **Pairing** uses the run table's identity columns: the seed, jitter, and loss,
  across the arms (H2–H5, H8) or the modes (H7).
- **The control (H1).** The runs file lists scenario, then condition, then seed
  (`ExperimentPlan`); `probe_rounds` is its 28th and last column, and the
  summary's last four columns are `probe_rounds`'s. From the repository root:

  ```sh
  D=docs/06-experiments/data; T=$(mktemp -d)
  grep -v '^#' $D/exp-0026-readers-runs.csv > $T/old-runs.csv
  { grep -v '^#' $D/exp-0031-readers-runs.csv | head -n 1 | cut -d, -f1-27
    grep -E '^readers-(read-index|follower),' $D/exp-0031-readers-runs.csv | cut -d, -f1-27; } > $T/new-runs.csv
  cmp $T/old-runs.csv $T/new-runs.csv      # 601 lines: the header and 600 rows
  grep -v '^#' $D/exp-0031-readers-runs.csv | head -n 1 | cut -d, -f28   # probe_rounds
  grep -v '^#' $D/exp-0026-readers-summary.csv > $T/old-summary.csv
  { grep -v '^#' $D/exp-0031-readers-summary.csv | head -n 1 | cut -d, -f1-96
    grep -E '^readers-(read-index|follower),' $D/exp-0031-readers-summary.csv | cut -d, -f1-96; } > $T/new-summary.csv
  cmp $T/old-summary.csv $T/new-summary.csv   # 7 lines: the header and 6 groups
  ```

  The pattern keeps the rows without batching (`readers-read-index,` does not
  match `readers-read-index-batchreads,`) in their order. Any difference stops
  the analysis until it is explained.
- **The run:** the plan and these hypotheses are committed and pushed before the
  first run on seeds 101–200. The run is from a clean worktree at that commit:
  `java -jar build/chronos.jar report docs/06-experiments/data/exp-0031-readers.plan OUT`,
  and the datasets are committed separately. All three charts are looked at.

## Results

Run at `6ba504f` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18: 1200
runs. Datasets in [data](data/), committed at `b57ab2d`:
`exp-0031-readers-runs.csv` and `exp-0031-readers-summary.csv`. The control
ran first, by the commands above with the new tables read from the report's
output directory.

| Hypothesis | Result |
|---|---|
| H0 safety | **Supported:** 0 violations, 0 stale reads, 0 duplicates in all 1200 runs |
| H1 control | **Supported:** the 600 runs without batching equal `exp-0026-readers-runs.csv` (601 lines) and their summary its six groups (7 lines); the 28th column is `probe_rounds` |
| H2 rounds at jitter 0 | **Supported:** all 100 seeds qualified; `read-index` 36 → 6 in each; `follower` 18 (42 seeds, read ticks 600) or 24 (58 seeds, read ticks 496) → 12 |
| H3 load at jitter 0 | **Supported:** `read-index` busiest messages exactly 504 lower in all 100 seeds; `follower` lower in all 100 pairs (by 72 in 58, 96 in 22, 24 in 20) |
| H4 the price at jitter 0 | **Supported:** `read-index` read ticks exactly 44 higher in all 100 (288 → 332 in 22 seeds, 336 → 380 in 78); `follower` 600 → 632 and 496 → 540 in every seed |
| H5 jitter 1, no loss | **Supported:** in both modes rounds lower, read ticks higher, and busiest messages lower in all 100 pairs; `read-index` rounds with batching 6 to 8; `follower` busiest mean 612.52 → 520.97 |
| H6 all reads answered | **Supported:** 36 reads in all 800 loss-free runs |
| H7 batching leader against follower reads | **Supported:** lighter and faster in all 100 pairs at jitter 0 and all 100 at jitter 1 |
| H8 rounds under loss | **Supported:** `read-index` rounds lower with batching in all 100 lossy pairs |

**Means per condition** (100 runs each; rounds, busiest server's messages,
read ticks):

| Condition | `read-index` | with batching | `follower` | with batching |
|---|---|---|---|---|
| jitter 0 | 36.00, 986.50, 325.44 | 6.00, 482.50, 369.44 | 21.48, 569.14, 539.68 | 12.00, 501.46, 578.64 |
| jitter 1 | 36.00, 849.88, 389.02 | 7.44, 500.06, 477.58 | 21.42, 612.52, 653.36 | 13.27, 520.97, 750.63 |
| jitter 1, 50‰ | 38.06, 784.26, 641.23 | 13.47, 523.32, 726.02 | 28.04, 634.35, 911.95 | 18.17, 539.42, 994.12 |

**Exploratory** (no prediction):
- **Under loss,** batching still needed fewer rounds in all 100 `read-index`
  pairs and 100 `follower` pairs, and lighter busiest servers in 100 and 97;
  read ticks were higher in 100 and 79 pairs (equal in one). The batching
  leader beat follower reads in 98 pairs on messages and 90 on time.
- **Leader churn under loss:** runs with more than one leader term were 2
  without and 6 with batching in `read-index` mode, 7 and 7 in `follower` mode.
  Not explained here; it may be chance, and no run lost a read.
- **Tails:** the lossy `read-index` read ticks ranged from 380 to 1465 without
  and from 471 to 1533 with batching; the charts show both tails.
- **Rounds per read** at jitter 0: 1 without batching and 1/6 with it in
  `read-index` mode.

## Analysis and limitations

- **The mechanism held exactly.** At jitter 0 every held-out seed gave the
  values derived by hand before the run: one round per window instead of one
  per read, 504 fewer messages at the leader, and 44 read ticks more, paid by
  the first window's eleven waiting reads. Most of these values followed from
  EXP-0026's published rows once the control held; the experiment tested the
  mechanism, not new values at jitter 0.
- **Batching makes the leader the lighter choice.** A batching leader carried
  fewer messages than follower reads did in every loss-free pair, and answered
  sooner: follower reads' advantage in load (EXP-0026) came from the leader's
  one round per read.
- **The price is latency.** A read that arrives during a round waits up to one
  more round trip: +44 read ticks at jitter 0 in `read-index` mode, and about
  +89 on average at jitter 1.
- **Limits:** one demo, one cluster and timing, three conditions; load is
  counted in messages, not in what they cost; no experiment here can expose an
  unsafe join, whose evidence is a unit test (ADR-0027); finite seeded runs are
  evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-24 | `6ba504f` | 1200 runs on seeds 101–200; H0–H8 supported |

[EXP-0026](EXP-0026-pipelining-and-follower-reads.md) ·
[ADR-0027](../05-decisions/0027-one-probe-round-for-many-reads.md) ·
[Experiments](index.md)
