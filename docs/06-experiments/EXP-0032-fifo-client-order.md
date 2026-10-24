---
title: "EXP-0032 — FIFO client order: holding a write until the one before it"
type: experiment
status: verified
created: 2026-10-24
updated: 2026-10-24
tags: [chronos]
---

# EXP-0032 — FIFO client order: holding a write until the one before it

## Question and hypothesis

[ADR-0028](../05-decisions/0028-fifo-client-order.md) lets a client ask for
FIFO client order (Ongaro 2014, §11.1.2): each write names the one before it
while that has no success, and a leader holds a write back until it has the one
it names. [EXP-0026](EXP-0026-pipelining-and-follower-reads.md) found that with
jitter every run with four or more writes in flight executed some out of order.
Three questions:
1. **Order.** Does any FIFO run execute a write before an earlier one, with
   jitter, loss, and the leader changes loss brings?
2. **The mechanism.** Does a leader hold a write exactly where, without FIFO
   order, the same run would have reordered?
3. **The price.** What does holding cost a pipelined client in finish time and
   requests?

**Scenario:** the `pipeline` demo (ADR-0022), unchanged: five servers, latency
2, timeouts 20–40, heartbeat 8, to t=400; an exactly-once client on n6 writes
`x=1` … `x=16` from t=40 with a window of 1, 2, 4, or 8 and a retry timeout of
20; its first guess at the leader is n1. The arms are `pipeline-W` and
`pipeline-W-fifo` (twins: same window, seed, and condition).

### The mechanism, derived before registration

Take a run without loss in which one leader leads throughout (`leader_terms` =
1), and its twin without FIFO order.
- **Until the leader first receives a write whose immediate predecessor is
  outstanding at the client and not in its log, the two are the same run,**
  event for event, but for the `after=` fields. Before that moment every FIFO
  write either names nothing or names a write already in the leader's log, and
  both are appended at once, as without FIFO order. (The demo takes no
  snapshots, so a write the state machine ran is in the log.)
- **If that moment comes, the twin reorders.** The twin appends that write
  before its predecessor, which is appended later: without loss and with one
  leader every write executes (every loss-free run of EXP-0026 finished). So a
  write executes before an earlier one: `reordered_writes` > 0. The FIFO run
  holds it: `held_writes` > 0.
- **If the twin reorders, that moment comes.** Take the first time the twin
  appends a write while an earlier one is not in the log. Its immediate
  predecessor is not in the log either (else that predecessor's own append was
  an earlier such time), and it is outstanding at the client (a success needs an
  entry in the one leader's log). So the FIFO client named it, and the FIFO run,
  the same until then, holds the write.
- **So `held_writes` > 0 exactly when the twin's `reordered_writes` > 0,** and a
  twin without reordering is the same run: equal in every column but the
  scenario's name, with `held_writes` = 0.
- **At jitter 0 nothing reorders** (EXP-0026, H1), so every FIFO run equals its
  twin. **A window of 1 never names a predecessor** (the client sends a write
  only after the previous one's success), so `pipeline-1-fifo` equals
  `pipeline-1` in every condition, loss included.
- **Under loss** a lost predecessor holds its successors until its retry, and
  leaders can change; ADR-0028's argument still says that no FIFO run reorders.

**Known before registration, and what that leaves to test:**
- **EXP-0026's published rows on seeds 101–200.** With H1 below, the counts of
  runs with `held_writes` > 0 at jitter 2 without loss are those of runs that
  reordered there: **0, 62, 100, and 100** for windows 1, 2, 4, and 8 (EXP-0026's
  H3 result), and nothing reorders at jitter 0. This experiment does not test
  new counts: it tests the pairwise equivalence run by run (H3, H4) and the
  control (H1).
- Not implied by any published row: that no FIFO run reorders under loss and
  leader changes (H2), and the price (H5, H6).
- The unit tests, among them the golden masters (`pipeline 4 fifo=on` at seed 0;
  at seed 1 with jitter 2) and the contrast with the plain run at seed 1.
- **Development runs on seeds 1–100** (the planning prototype; 2400 runs):
  - 0 violations, 0 duplicates; `reordered_writes` = 0 in all 1200 FIFO runs.
  - Without loss every run had one leader term, and the equivalence held in all
    800 pairs. At jitter 2 the runs that held were 0, 61, 97, and 100 (exactly
    the twins that reordered); `held_writes` means 0, 1.04, 3.24, and 7.28 (at
    most 12).
  - Jitter 0: every FIFO run equal to its twin, `held_writes` = 0 (400 pairs);
    `pipeline-1-fifo` equal to `pipeline-1` in all 300 pairs.
  - The price at jitter 2 without loss: `client_finish` differences −3 to +6
    ticks, means 0.71, 1.20, and 1.18 for windows 2, 4, and 8; `client_requests`
    equal in all 300 pairs; a wider window finished strictly sooner in all 300
    FIFO comparisons.
  - Under loss: the equivalence also held in all 358 pairs with one leader term
    (not registered); FIFO finished later by 6.34, 8.63, and 9.11 ticks on
    average for windows 2, 4, and 8 (up to 84), with 1.01, 3.08, and 7.43 more
    requests; a wider window finished sooner in 98, 98, and 88 of 100.
  - FIFO runs sent fewer messages at jitter 2 (window 8: 787 → 598 on average):
    a release appends several entries with one broadcast.
  - Re-run with the code to be measured (that of `d80d32e`): identical to the
    prototype's, byte for byte; the control procedure below, on these seeds
    against a build without FIFO order, gave 1201 equal run lines and 13 equal
    summary lines.
  - None of these used seeds 101–200.

### Hypotheses, committed before any run

- **H0 (safety):** `violations` = 0 and `client_duplicates` = 0 in all 2400
  runs.
- **H1 (control):** the 1200 runs without FIFO order reproduce
  `exp-0026-pipeline-runs.csv` row for row, and its summary's twelve groups, by
  the procedure below.
- **H2 (FIFO order):** `reordered_writes` = 0 in all 1200 FIFO runs.
- **H3 (held exactly when the twin reorders):** in both conditions without loss
  (jitter 0 and jitter 2), in every pair whose two runs have `leader_terms` = 1:
  `held_writes` > 0 if and only if the twin's `reordered_writes` > 0; and where
  the twin's `reordered_writes` = 0, the two runs are equal in the 25 columns
  after the scenario's name (`seed` to `session_size`), with `held_writes` = 0.
  (800 pairs if every run has one leader term, as in development.)
- **H4 (free without reordering):** at jitter 0, every FIFO run equals its twin
  in the same 25 columns, with `held_writes` = 0; and `pipeline-1-fifo` equals
  `pipeline-1` the same way in all three conditions.
- **H5 (a wider window still finishes sooner without loss):** in all 200
  loss-free seed–condition pairs, the FIFO arm's `client_finish` strictly falls
  from window 1 to 2, from 2 to 4, and from 4 to 8 (600 comparisons).
- **H6 (the price without loss is small):** at jitter 2 without loss, for
  windows 2, 4, and 8: `client_finish` with FIFO order minus its twin's is
  between −10 and +10 ticks in every pair, and its mean is at most 3 ticks per
  window; `client_requests` are equal in at least 95 of the 100 pairs of each
  window.

**Exploratory, with no prediction:** the lossy condition (finish and request
differences, `held_writes`, unfinished runs, and the equivalence in its pairs
with one leader term); session sizes; leader terms; messages sent.

**Counterexamples:**
- H0: any violation or duplicate execution.
- H1: any differing control line.
- H2: a FIFO run with a reordered write.
- H3: a qualifying pair with holds and no reordering, or reordering and no
  holds, or a pair without reordering that differs in one of the 25 columns.
- H4: a pair that differs in one of the 25 columns, or a hold.
- H5: a comparison where the wider window does not finish sooner.
- H6: a pair outside ±10 ticks, a mean above 3 ticks, or more than five pairs of
  a window with different request counts.

## Method and controls

- **Plan:** [exp-0032-pipeline.plan](data/exp-0032-pipeline.plan): eight
  scenarios, jitter 0 and 2 without loss and jitter 2 at 50‰, seeds 101–200,
  2400 runs, measuring clients, sessions, and FIFO order.
- **Pairing** uses the run table's identity columns: the seed, jitter, and loss,
  across the arms (H3, H4, H6) or the windows (H5).
- **The control (H1).** The runs file lists scenario, then condition, then seed;
  `held_writes` is its 27th and last column, and the summary's last four columns
  are `held_writes`'s. From the repository root:

  ```sh
  D=docs/06-experiments/data; T=$(mktemp -d)
  grep -v '^#' $D/exp-0026-pipeline-runs.csv > $T/old-runs.csv
  { grep -v '^#' $D/exp-0032-pipeline-runs.csv | head -n 1 | cut -d, -f1-26
    grep -E '^pipeline-[0-9]+,' $D/exp-0032-pipeline-runs.csv | cut -d, -f1-26; } > $T/new-runs.csv
  cmp $T/old-runs.csv $T/new-runs.csv      # 1201 lines: the header and 1200 rows
  grep -v '^#' $D/exp-0032-pipeline-runs.csv | head -n 1 | cut -d, -f27   # held_writes
  grep -v '^#' $D/exp-0026-pipeline-summary.csv > $T/old-summary.csv
  { grep -v '^#' $D/exp-0032-pipeline-summary.csv | head -n 1 | cut -d, -f1-92
    grep -E '^pipeline-[0-9]+,' $D/exp-0032-pipeline-summary.csv | cut -d, -f1-92; } > $T/new-summary.csv
  cmp $T/old-summary.csv $T/new-summary.csv   # 13 lines: the header and 12 groups
  ```

  The pattern keeps the rows without FIFO order (`pipeline-4,` does not match
  `pipeline-4-fifo,`) in their order. Any difference stops the analysis until it
  is explained.
- **The run:** the plan and these hypotheses are committed and pushed before the
  first run on seeds 101–200. The run is from a clean worktree at that commit:
  `java -jar build/chronos.jar report docs/06-experiments/data/exp-0032-pipeline.plan OUT`,
  and the datasets are committed separately. All three charts are looked at.

## Results

Run at `5c82599` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18: 2400
runs. Datasets in [data](data/), committed at `93e4970`:
`exp-0032-pipeline-runs.csv` and `exp-0032-pipeline-summary.csv`. The control
ran first, by the commands above.

| Hypothesis | Result |
|---|---|
| H0 safety | **Supported:** 0 violations and 0 duplicate executions in all 2400 runs |
| H1 control | **Supported:** the 1200 runs without FIFO order equal `exp-0026-pipeline-runs.csv` (1201 lines) and their summary its twelve groups (13 lines); the 27th column is `held_writes` |
| H2 FIFO order | **Supported:** `reordered_writes` = 0 in all 1200 FIFO runs |
| H3 held exactly when the twin reorders | **Supported:** all 800 loss-free pairs had one leader term; a FIFO run held a write in exactly the pairs whose twin reordered (at jitter 2: 0, 62, 100, and 100 for windows 1, 2, 4, and 8, EXP-0026's counts), and every other pair was equal in the 25 columns with `held_writes` = 0 |
| H4 free without reordering | **Supported:** at jitter 0 all 400 pairs equal, no hold; `pipeline-1-fifo` equal to `pipeline-1` in all 300 pairs, loss included |
| H5 a wider window still finishes sooner | **Supported:** 600 of 600 comparisons |
| H6 the price without loss | **Supported:** finish differences from −5 to +8 ticks, means 0.85, 1.32, and 1.24 for windows 2, 4, and 8; `client_requests` equal in 100 of 100 pairs of each window |

**Means per condition** (100 runs each; finish tick without and with FIFO
order, reordered writes without it, held copies with it):

| Window | jitter 2 | jitter 2, 50‰ |
|---|---|---|
| 2 | 138.25, 139.10; 0.88; 0.99 | 165.15, 173.45; 1.39; 1.57 |
| 4 | 92.81, 94.13; 3.01; 3.45 | 113.78, 125.55; 3.16; 4.91 |
| 8 | 70.48, 71.72; 6.90; 7.27 | 94.24, 103.26; 6.51; 9.68 |

At jitter 0 both arms finished at 171.12, 107.12, 75.12, and 59.12 for
windows 1 to 8, with nothing reordered or held; window 1 finished at 230.28
and 275.09 in the other two conditions, in both arms.

**Exploratory** (no prediction):
- **Under loss** every run finished. FIFO order finished later in 63, 82, and
  71 of 100 pairs for windows 2, 4, and 8 (equal in 22, 11, and 12), by 8.30,
  11.77, and 9.02 ticks on average, at most 94, and up to 22 sooner; it sent
  1.37, 3.87, and 8.03 more requests on average. A wider window still
  finished sooner in 99, 98, and 91 of 100 seeds.
- **The equivalence under loss:** it held in all 343 lossy pairs with one
  leader term each; holds were in 84, 99, and 100 runs, exactly where the
  twin reordered.
- **Leader terms under loss:** runs with more than one term were 5 and 5,
  11 and 12, 8 and 13, 11 and 11 for windows 1 to 8, without and with FIFO
  order.
- **Sessions:** FIFO order kept fewer numbers in the session under loss
  (window 8: 7.40 against 9.50 on average); without loss both kept about the
  window's size.
- **Messages:** at jitter 2 without loss FIFO runs sent fewer (window 8:
  793.29 against 597.94 on average), because a release appends several
  entries and replicates once.

## Analysis and limitations

- **The mechanism held exactly.** Every loss-free pair matched the
  equivalence derived before registration: FIFO order changed a run only
  where the run without it would have reordered, and then it held a write
  instead. With H1, the counts of runs that held were EXP-0026's counts of
  runs that reordered, as registered; the experiment tested the pairing, not
  new counts.
- **No FIFO run reordered**, under jitter, loss, and the leader changes loss
  brought (H2); the crash, partition, and expiry cases rest on property tests.
- **The price is small without loss and larger under it.** Without loss a
  held write waits about one jitter's worth for its predecessor (at most 8
  ticks here); under loss a lost write holds its successors until its retry,
  which costs about 8 to 12 ticks on average and up to 94.
- **Limits:** one demo, one cluster and timing, three conditions; holding is
  measured in copies, not in time held; reads are not ordered with writes;
  with a session timeout near a request's round trip a FIFO client may lose
  session after session (ADR-0028, found by the build audit, not measured
  here); finite seeded runs are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-24 | `5c82599` | 2400 runs on seeds 101–200; H0–H6 supported |

[EXP-0026](EXP-0026-pipelining-and-follower-reads.md) ·
[ADR-0028](../05-decisions/0028-fifo-client-order.md) ·
[Experiments](index.md)
