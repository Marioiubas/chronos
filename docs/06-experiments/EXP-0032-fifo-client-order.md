---
title: "EXP-0032 — FIFO client order: holding a write until the one before it"
type: experiment
status: planned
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

Not run yet.

## Run history

| Date | Revision | Outcome |
|---|---|---|

[EXP-0026](EXP-0026-pipelining-and-follower-reads.md) ·
[ADR-0028](../05-decisions/0028-fifo-client-order.md) ·
[Experiments](index.md)
