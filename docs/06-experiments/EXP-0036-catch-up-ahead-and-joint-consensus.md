---
title: "EXP-0036 — A server caught up ahead, and two servers replaced in one joint change"
type: experiment
status: verified
created: 2026-10-24
updated: 2026-10-27
tags: [chronos]
---

# EXP-0036 — A server caught up ahead, and two servers replaced in one joint change

## Question and hypothesis

Two questions about [ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md)
(Ongaro 2014, §4.2.1 and §4.3):
1. **Catching a server up ahead.** [EXP-0025](EXP-0025-membership-changes.md)
   measured additions whose catch-up starts with the change: 4×latency ticks up to
   latency 9, and never at 10 or 12. What changes when the leader has been
   replicating to the new server for 100 ticks before it is asked to add it?
2. **Joint consensus.** Replacing two of three members by two spares takes four
   single-server changes (additions first, §4.4) or one joint change. How long
   does each take, and does either cost availability?

The dissertation gives the mechanisms; it gives no numbers for settings like
these.

### Part A: catching up ahead

**Scenarios:** EXP-0025's `membership-add` (the control) and
`membership-add-ahead`:
- Five servers: n1–n4 members, n5 a spare. A writer on n6 is handed `x=1` …
  `x=30`, one every 10 ticks from t=40, with a 20-tick timeout.
- At t=60, or the first tick after with a leader (r), the leader is asked to
  catch n5 up (`add-ahead`) or to add it (`add`).
- `add-ahead`: 100 ticks later (q = r + 100), or the first tick after with a
  leader, the leader of that tick is asked to add n5. Each run ends 300 ticks
  after the addition was asked for.
- EXP-0025's ten clusters: latency L = 2, 6, 9, 10, 12, each without snapshots and
  with a threshold of 2; election timeout 20–60, heartbeat 8. Jitter 0 and 1, no
  loss. Seeds 101–200: 4000 runs.

**Mechanism, derived from the rules before registration:**
- **What the learner holds at q.** From r the leader sends n5 every entry with its
  other followers: when it appends it (`replicateToAll`) and with each heartbeat.
  At jitter 0 n5 acknowledges an entry appended at tick a at a + 2L, as the
  members do. So at q the leader has heard n5 hold every entry except those
  appended after q − 2L.
- **The request.** If the leader at q is the one that started the catch-up, in the
  same term, round 1's target is its last index and n5 holds it at q + w, with
  w = max(0, a + 2L − q) for the last entry appended at a ≤ q (w = 0 if n5
  already holds it). If w is below the minimum election timeout (20), round 1
  ends within it and the change is ready then; an entry of the term committed
  long ago, so the configuration entry goes out at q + w and commits one round
  trip later: **membership_ticks = 2L + w**. If w ≥ 20, the `catchup` timer,
  started at q, fires first (at q + 20, before an acknowledgement arriving at the
  same tick, which was scheduled later), and the addition aborts, unless an
  acknowledgement of an earlier entry arrives after q, less than 20 ticks before
  the last one: that progress restarts the timer, round 1 ends late, round 2
  starts and usually ends at once, so the addition commits after 2L + w ≥ 2L + 20
  ticks instead. At jitter 0 the writer's appends at L ≥ 10 are about 20 ticks
  apart (retries after its 20-tick timeout) and a tie lets the timer fire first,
  so this path needs jitter; no hypothesis depends on it (H3 is a lower bound,
  and H5 compares commits).
- **Otherwise** (leadership changed between r and q) the leader at q never heard
  of the learner: the addition is EXP-0025's plain addition (4L up to L = 9; at
  L ≥ 10 its first reply comes after 2L ≥ 20 ticks, and it aborts).
- **Consequences:**
  - L ≤ 9: w ≤ 2L < 20, so in a run with one leader term every ahead addition
    commits, in 2L to 4L ticks (4L only if an entry was appended at q itself,
    before the request).
  - L = 2: the writer's entries reach the leader 2 ticks after each multiple of
    10, and r = 60 unless no server leads then, so q = 160 and the last entry is
    8 ticks old: w = 0 and the addition takes exactly 2L = 4.
  - L = 10: w ≥ 20 only for an entry appended at q itself. The writer's 20-tick
    timeout is shorter than its writes' round trip there, so it appends rarely;
    most ahead additions in a one-term run commit, where every plain one aborts.
  - L = 12: w ≥ 20 for an entry appended at q − 4 or later; fewer commit.
  - Leader changes before q are more frequent at L ≥ 10 (EXP-0025: 16–46 runs of
    100 had a second term); each makes the addition plain, so it aborts.
- **Snapshots.** At jitter 0 a learner caught up ahead acknowledges each entry
  when the members do, so the leader never compacts past it once it is caught
  up; a snapshot it needed came during the 100 ticks before q. Neither w nor the
  leader changes depend on the threshold, so whether and when an ahead addition
  commits do not either, when the request reaches the leader that started the
  catch-up. A request that reaches another leader is EXP-0025's plain addition,
  whose time can depend on the threshold (at q the leader has compacted, so the
  new server needs a snapshot first); H4 leaves those runs out. One rare path
  remains: an entry the leader appends in the tick the acknowledgements arrive,
  between the one that commits and the learner's acknowledgement, makes a leader
  with a threshold send the learner a snapshot instead, and w grows by 2L (the
  plan's risk R4; development: 0 of 4692 one-term runs at L ≤ 9 in neighbouring
  timings, and no one-term pair differing).
- **Jitter 1** adds up to a tick to each message; the plain addition's catch-up
  round trip is gone from the change, so ahead additions should still be faster
  and commit at least as often.
- **Why H5's commit clause holds at L ≤ 9 by mechanism, not by margin.** At L ≤ 9
  an ahead addition aborts only after a leader change that comes after q, and
  leader changes cluster right after the first election, long before
  q = r + 100. A leader change near r aborts the plain addition; in the ahead
  variant it only turns the request at q into a plain addition, which commits at
  L ≤ 9. So a leader change can only help H5's comparison. (Development: a
  margin of one run at L = 6, ahead 100 and add 99.)

### Part B: two servers replaced

**Scenarios:** `membership-replace` and `membership-replace-joint`:
- Five servers: n1–n3 members, n4 and n5 spares; the writer on n6 as above.
- At r the leader L keeps its place, and the other two members are replaced by
  n4 and n5. `replace`: four single-server changes, the additions first, each
  handed to the leader of the moment on the tick the one before has committed.
  `replace-joint`: one joint change to L, n4, n5. A change aborted, or refused and
  unresolved for 40 ticks, is handed again. A removed server is shut down the tick
  after its removal commits (§4.1), so it cannot disrupt (EXP-0025).
- Latency 2 and 6, election timeout 20–40, heartbeat 8. Jitter 0 and 1 without
  loss, and jitter 1 at 100‰. Seeds 101–200: 1200 runs.

**Mechanism, derived before registration (jitter 0):**
- An addition: n4's log (at most 16 entries at r) fits one message, so its round
  1 ends after one round trip, 2L < 20; the entry goes out then and commits one
  round trip later: 4L. A removal is ready at once: 2L. The next step is handed
  over on the tick the previous one commits. So `replace` takes 4L + 4L + 2L +
  2L = **12L**: 24 and 72 ticks, four changes.
- The joint change catches n4 and n5 up in one round (2L), appends C_old,new,
  which commits when a majority of each half has it (2L), and C_new (2L):
  **6L**, 12 and 36 ticks, one change.
- **Jitter 1** lengthens each round trip by 0 to 2 ticks: the joint change takes
  at most 6L + 6, the steps at least 12L; 6L + 6 < 12L for L ≥ 2, so the joint
  change is faster in every pair.
- **Availability:** L stays leader and in both configurations, every server is
  up until its removal commits, and without loss no server misses a heartbeat
  long enough to stand; during the joint phase L's side holds a majority of each
  half. So no tick is unavailable.
- **Writes:** at L = 2 a write's round trip (8 ticks) is well within the client's
  20-tick timeout, so all 30 complete in both variants without loss. At L = 6 it
  is not (4L = 24 > 20), so the client's writes are slow in both; not a
  hypothesis.

### Hypotheses, committed before any run

- **H0 (safety):** `violations` is 0 in all 5200 runs.
- **H1 (the control):** the first 2000 rows of `exp-0036-ahead-runs.csv` and the
  first 20 of its summary equal EXP-0025's committed
  `exp-0025-addition-runs.csv` and `exp-0025-addition-summary.csv`, below the
  provenance line.
- **H2 (one round trip at short distance):** at jitter 0, L = 2, 6, and 9, both
  thresholds: (a) every ahead addition in a run with `leader_terms` = 1 commits,
  with 2L ≤ `membership_ticks` ≤ 4L; and (b) at L = 2 at least 90 of each 100
  take exactly 4 ticks.
- **H3 (beyond the bound):** in each of the eight groups at L = 10 and 12 (both
  thresholds, both jitters), at least **45** (L = 10) and **20** (L = 12) of the
  100 ahead additions commit. (EXP-0025 committed none there.)
- **H4 (snapshots decide nothing):** at jitter 0, for every latency and seed where
  both runs have `leader_terms` = 1, an ahead addition's `membership_committed`
  and `membership_ticks` are equal with a threshold of 2 and without (development:
  about 430 of the 500 pairs, 100, 100, 96, 79, and 53 by latency).
- **H5 (never worse, with jitter):** at jitter 1, in each latency and threshold
  group, ahead commits at least as many additions as add, and where both commit
  some, the mean `membership_ticks` of the committed ahead additions is lower.
- **H6 (four steps or one joint change):** at jitter 0, in all 100 runs at each
  latency: `replace` commits 4 changes, aborts none, and `membership_ticks` =
  12L (24, 72); `replace-joint` commits 1, aborts none, and `membership_ticks` =
  6L (12, 36).
- **H7 (jitter, no loss):** at jitter 1 without loss, at least 90 of the 100
  runs of each variant and latency have `leader_terms` = 1; every such run
  commits all its changes (4 or 1) and aborts none; `replace-joint`'s
  `membership_ticks` is at most 6L + 6 and `replace`'s at least 12L, so for every
  seed where both runs have one leader term, the joint change is faster.
- **H8 (no unavailability):** in each of the eight loss-free groups (two variants,
  two latencies, two jitters) at least 90 of the 100 runs have `leader_terms` =
  1, and `unavailable_ticks` is 0 in every such run.
- **H9 (writes at latency 2):** at L = 2 without loss, `client_completed` is 30 in
  every run of both variants.

**Counterexamples:** H0: a violation. H1: any differing line. H2: a one-term
ahead run at L ≤ 9 that does not commit or takes outside [2L, 4L]; fewer than 90
at 4 ticks. H3: fewer commits in a group. H4: a differing one-term pair. H5: fewer commits
than add, or a mean not lower. H6: a run otherwise. H7: a group with fewer than
90 one-term runs, or a one-term run otherwise. H8: a group with fewer than 90
one-term runs, or an unavailable tick in a one-term run. H9: a run with fewer
than 30.

**Exploratory, with no prediction:**
- Part A, traced: which aborted ahead additions at L = 10 and 12 came from a
  leader change and which from an entry appended near q; what snapshots cost at
  jitter 1; the ahead additions at L = 9, jitter 1, that abort (development: 4
  per threshold, 8 in all).
- Part B at 100‰: how often the target is reached within the run (the changes
  committed; a joint change finished by a later leader shows as aborted), how
  many changes were handed again, unavailable ticks, and writes; the writes at
  L = 6.
- What a joint change costs in messages against four steps.

**Known before registration:**
- The unit tests, among them the demos at seed 0 (golden masters checked by
  hand), a property test (1056 joint changes under faults, every configuration),
  one cut schedule in three configurations (the lease, ReadIndex, and CheckQuorum
  across a joint change), and the fixture plan `experiment-joint.plan` (seeds
  1–2).
- EXP-0025's committed rows, which H1 reproduces by construction.
- Development sweeps on seeds 1–100 (67 200 joint changes under faults, 0
  violations, every target reached), the plan audit's adversarial search on
  seeds 1–100 (4 456 800 runs, 0 violations), and the build audit's property
  harness on seeds 1–100 (98 800 runs, ten checks, 0 violations), whose
  fourteen surviving mutants led to seven more unit tests.
- **Development runs of both plans on seeds 1–100**, which shaped H2's and H3's
  numbers:
  - Part A at jitter 0: ahead commits 100, 100, 100, 83, 38 of 100 at L = 2, 6, 9,
    10, 12 (add: 100, 100, 98, 0, 0); ticks exactly 4 at L = 2, 12–23 at L = 6
    (add 24), 18–36 at L = 9 (add 36), 20–39 at L = 10, 24–41 at L = 12. The
    mechanism above predicted every one of the 1000 runs' outcome and ticks. At
    jitter 1, without snapshots: 100, 100, 96, 68, 42 commits, mean ticks 5.95,
    14.74, 21.43 against add's 9.78, 25.79, 37.53 (with a threshold of 2: 5.97,
    14.99, 22.03 against 13.63, 25.82, 37.54). Snapshots: 0 of 500 jitter-0 pairs
    differ (add: 94 differ in ticks); only two of them are plain additions after a
    leader change, too few to show the case H4 now leaves out (the build audit
    found 22 of 54 such pairs differing in neighbouring timings).
  - Part B: at jitter 0, 12L and 6L in all 400 runs; at jitter 1, 26–32 against
    13–16 (L = 2) and 75–81 against 37–41 (L = 6); every loss-free run had one
    leader term (800 of 800); no unavailable tick without loss; 30 of 30 writes
    at L = 2.
  - Thresholds, each with its chance of a false failure under a beta-binomial
    with a Jeffreys prior on the development counts: H3's 45 (L = 10;
    development 83 and 68) at most 0.04% per group, and 20 (L = 12; development
    38 and 42) at most 0.18%; H2's 90 of 100 at 4 ticks (development 100 of 100)
    8·10⁻⁵; H7's and H8's 90 one-term runs of 100 (development 100 of 100 in
    every group) 8·10⁻⁵ per group. Claims about every run (H0, H2(a), H4, H6,
    H7's and H8's one-term runs, H9) rest on the mechanism, not on these
    counts.

None of these used seeds 101–200.

## Method and controls

- **Plans:** [exp-0036-ahead.plan](data/exp-0036-ahead.plan) (4000 runs) and
  [exp-0036-replace.plan](data/exp-0036-replace.plan) (1200 runs, with the
  `available` series for `unavailable_ticks`), seeds 101–200.
- **Commands**, from a clean worktree at the pre-registration commit:

  ```sh
  java tools/Chronos.java build
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0036-ahead.plan OUT
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0036-replace.plan OUT
  ```
  The CSVs are copied into `docs/06-experiments/data/` and committed separately;
  the charts are not committed.
- **H1's check, before any hypothesis is read** (D = `docs/06-experiments/data`):

  ```sh
  for T in runs summary; do
    N=$(tail -n +2 D/exp-0025-addition-$T.csv | wc -l)
    diff <(tail -n +2 D/exp-0025-addition-$T.csv) <(tail -n +2 OUT/exp-0036-ahead-$T.csv | head -n "$N")
  done
  ```
  N is 2001 and 21 (the header and EXP-0025's rows); both diffs must be empty.
- **Pairing** uses the run table's identity columns: H4 latency and seed at jitter
  0, among the seeds where both runs have `leader_terms` = 1; H5 groups by
  latency, threshold, and jitter; H7 latency and seed, among the seeds where both
  variants' runs have `leader_terms` = 1. The
  timeline table pairs with the run table by scenario, latency, seed, jitter, and
  loss.
- **The run:** the plans and these hypotheses are committed and pushed before the
  first held-out run.

## Results

Run on 2026-10-27 from a clean worktree at the pre-registration commit
`9d0eb4b` (pushed before the run), with Eclipse Temurin `25.0.4.1+1-LTS` on Linux
6.18, source digest `0717cd25…`. 5200 runs; datasets committed as `47cc092`
([ahead runs](data/exp-0036-ahead-runs.csv),
[ahead summary](data/exp-0036-ahead-summary.csv),
[replace runs](data/exp-0036-replace-runs.csv),
[replace summary](data/exp-0036-replace-summary.csv), and the replace plan's
[timeline](data/exp-0036-replace-timeline.csv),
[timeline summary](data/exp-0036-replace-timeline-summary.csv), and
[series](data/exp-0036-replace-series.csv) tables). H1's two diffs were run
first and were empty. The hypotheses were then read with a scratch script that
applies each one as written.

| Hypothesis | Verdict | What the data show |
|---|---|---|
| H0 | Supported | 0 violations in 5200 runs |
| H1 | Supported | Both diffs empty: the first 2000 rows and 20 summary rows equal EXP-0025's |
| H2 | Supported | At jitter 0 every one-term ahead addition at L = 2, 6, 9 committed within [2L, 4L] (596 runs; 2 runs at L = 9 per threshold had a second term). At L = 2, 99 of 100 took exactly 4 ticks with each threshold |
| H3 | Supported | Ahead additions committed: at L = 10, 85 and 73 of 100 (jitter 0 and 1, both thresholds); at L = 12, 52 and 49. Add committed none in any of the eight groups |
| H4 | Supported | 440 jitter-0 pairs with one leader term each (100, 100, 98, 84, 58 by latency); none differed in commit or ticks between the thresholds |
| H5 | Supported | At jitter 1 ahead committed at least as many as add in every group (100/100, 100/100, 98/71, 73/0, 49/0 by latency) and, where both committed, in fewer ticks on average: 6.41 against 9.80 (L = 2), 15.13 against 25.86 (L = 6), 21.27 against 37.45 (L = 9) without snapshots; with a threshold of 2, 6.29 against 14.20, 15.14 against 25.95, 21.31 against 37.45 |
| H6 | Supported | At jitter 0 all 100 runs at each latency: `replace` committed 4 changes, aborted none, in 12L (24, 72) ticks; `replace-joint` committed 1 in 6L (12, 36) |
| H7 | Supported | At jitter 1 without loss, 100 and 99 one-term runs per variant (L = 2, 6); every one committed all its changes and aborted none; `replace` took 27–32 and 74–80 ticks, `replace-joint` 13–17 and 36–42; the joint change was faster in all 199 seed pairs |
| H8 | Supported | Every loss-free group had at least 99 one-term runs; none of them had an unavailable tick |
| H9 | **Not supported** | 399 of 400 runs completed 30 writes. `membership-replace` at seed 157, jitter 1, completed 29 |

**Why H9 failed.** The prediction reasoned only about the client's timeout. It
missed the run's end (t = 360) and the client's queue. At seed 157 the first
leader was elected at t = 59. The client's first write, handed at t = 40, tried
every server in turn and completed at t = 82 after seven attempts. The writes
handed every 10 ticks after it queued up behind it. At jitter 1 a write took 8
to 11 ticks, so the backlog never drained. `x=30` was applied at t = 360, and
the leader's answer was still in flight when the run ended. The write ran once:
`client_executed` and `applied` are 30. The joint variant at the same seed
completed 30. No safety
property is involved. The counterexample is a measurement horizon, and H9 as
stated is not supported.

**Exploratory, with no prediction:**
- **Aborted ahead additions at L ≥ 10.** At jitter 0, all 15 at L = 10 and 41 of
  48 at L = 12 came from a leader change before the request, which turns it into
  EXP-0025's plain addition. The other 7 at L = 12 had one leader term: an entry
  appended near q left the learner more than 20 ticks behind. At jitter 1 the
  counts were 25 of 27 and 46 of 51.
- **At L = 9, jitter 1**, 2 ahead additions per threshold did not commit (4 in
  all; development: 8). Both came after a leader change.
- **Snapshots at jitter 1.** The two thresholds gave a different commit or tick
  count in 36 ahead pairs at L = 2, and in 2 to 5 at the other latencies. The
  mean ticks moved by at most 0.12. The plain addition at L = 2 took 14.20 ticks
  with a threshold of 2, against 9.80 without.
- **Part B at 100‰:** every run reached its target. `replace` aborted 1 change
  at L = 2 and 17 at L = 6; `replace-joint` aborted 1 and 13, each handed again.
  Unavailable ticks averaged 1.28 and 1.69 a run (`replace`) and 0.42 and 2.20
  (`replace-joint`). Writes completed averaged 16.28 and 7.85 of 30 against
  16.19 and 7.75.
- **Writes at L = 6** without loss: 12.17 of 30 at jitter 0 in both variants
  (11.46 and 11.45 at jitter 1). The client's 20-tick timeout is below a write's
  round trip there, as predicted.
- **Messages:** at jitter 0 the joint change sent 492.9 messages a run against
  519.9 (L = 2), and 415.7 against 544.0 (L = 6).

**What this does not show.** Finite seeded runs on one cluster shape and one
writer; no loss in Part A; one replacement pattern (two of three members) in
Part B. A joint change that cannot commit, durable learners, and changes under a
partition are not measured.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-24 | — | Planned; hypotheses committed before the first run |
| 2026-10-27 | `9d0eb4b` | Pre-registered and pushed; run on seeds 101–200 (datasets `47cc092`): H0–H8 supported, H9 not supported |

[EXP-0025](EXP-0025-membership-changes.md) ·
[ADR-0032](../05-decisions/0032-joint-consensus-and-catch-up-ahead.md) ·
[Experiments](index.md)
