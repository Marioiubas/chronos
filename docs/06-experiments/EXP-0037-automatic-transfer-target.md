---
title: "EXP-0037 — Transfers to a target the leader chooses"
type: experiment
status: planned
created: 2026-10-27
updated: 2026-10-27
tags: [chronos]
---

# EXP-0037 — Transfers to a target the leader chooses

## Question and hypothesis

[EXP-0023](EXP-0023-leadership-transfer.md) measured transfers to a named target,
the server after the leader. [ADR-0033](../05-decisions/0033-automatic-transfer-target.md)
lets the leader choose: among the members it heard from within the minimum
election timeout, the one whose log it knows to be the longest, ties to the
first after it. Three questions:
1. **In EXP-0023's scenario,** what does the leader's choice change against the
   named target?
2. **With a server down,** what does naming it cost against letting the leader
   choose?
3. **Under the vote lease** (§4.2.3, opt-in since v1.10), does a transfer, named
   or chosen, still run as without it? EXP-0023 had no vote-lease arm.

The dissertation describes the motive (Ongaro 2014, §3.10) but gives no rule for
choosing and no numbers.

**Scenarios:** EXP-0023's `handover` demo: five servers, a writer on n6 handed
`x=1` … `x=20` every 10 ticks from t=40 with a 20-tick timeout, latency 2,
election timeout 20–40, heartbeat 8. At t=120, or the first tick after with a
leader (M), the leader L faces maintenance. After a transfer ends, or after the
leader refuses an automatic request (possible only under loss), the leader asked
is crashed one tick later; crashed servers recover 80 ticks after that crash, and
the run ends 280 ticks after it.
- EXP-0023's arms: `transfer` (L named the server after it), `crash`,
  `lost-target` (that server crashed at M and named).
- **`auto`:** L is asked at M to choose.
- **`down-target`:** the server after L crashes at M; at M + 40 (two minimum
  election timeouts; or the first tick after with a leader) the leader of that
  tick is asked to transfer to it.
- **`down-auto`:** the same, but asked to choose.

Twelve arms are EXP-0023's (the control) and twenty are new; jitter 0 and 1
without loss, and jitter 1 at 100‰; seeds 101–200: four plans, 9600 runs.

### Mechanisms, derived from the rules before registration

- **Without loss at jitter 0 every follower holds the whole log at M and was
  heard from within the window** (EXP-0023's mechanism: the write handed at M−10
  reaches L at M−8 and is acknowledged by M−4; heartbeats every 8 ticks). So the
  choice is a tie broken to the server after L, the named target, and the `auto`
  run is the `transfer` run but for its input line.
- **At jitter 1 without loss** at most one entry is unacknowledged at M: the
  writer has one write in flight, consecutive appends are at least 8 ticks apart,
  and an acknowledgement takes at most 6. So every follower's match index is the
  last index or one less. The choice differs from the named target only when the
  named target is one behind and another member is not; then that member holds
  the whole log, `TimeoutNow` leaves at M, and it leads within 3 + 3 + 3 = 9 ticks
  (no other server stands: they hear L's heartbeats). Otherwise the run is the
  `transfer` run.
- **A server down for two windows is never chosen by a leader that has heard
  from its live members since its election:** its last reply arrived by M + 3,
  so at M + 40 it has been silent for at least 37 ticks (> 20), and it has
  missed the writes appended since M. A live member is chosen, and without loss
  the transfer completes in 4–6 unavailable ticks. A leader asked within a
  round trip of its election (only after a leader change, so only under loss;
  development seed 38: elected at t=159, asked at t=160) may have heard from
  nobody yet, and then takes the first member after it. Named, the transfer
  goes to the down server, which missed the writes since M, so `TimeoutNow` is
  never sent and the leader's entries to it are dropped; the leader aborts 20
  ticks later and is crashed, and the three servers left must all vote alike
  (EXP-0023's lost target: at least 18 unavailable ticks).
- **Under the vote lease without loss,** the only real election in a transfer run
  after the first is the target's, and its `RequestVote` carries the transfer's
  flag, which the lease does not refuse. The first election has no leader to hear
  from. So a transfer run with the vote lease is the run without it.
- **Loss** loses `TimeoutNow` (sent once), votes, and replies; it can make the
  named target lag or make a member look silent, and then the choice differs, and
  with it every later draw on the links involved.

### Hypotheses, committed before any run

- **H0 (safety):** `violations` is 0 in all 9600 runs.
- **H1 (the control):** in `exp-0037-base` and `exp-0037-checkquorum`, the first
  1800 rows of the run table and of the timeline table, the first 18 rows of the
  summary and of the timeline summary, and the first 756 rows of the series table
  equal EXP-0023's committed tables of the same plan, below the provenance line.
- **H2 (ties go to the named target):** at jitter 0 without loss, in all four
  configurations, every `auto` run's row equals the `transfer` row of the same
  seed in every column but `scenario`, in the run table and in the timeline table
  (400 pairs).
- **H3 (a different choice holds the whole log):** at jitter 1 without loss, in
  each of the four configurations: (a) every `auto` transfer completes; (b) every
  `auto` run either equals its `transfer` pair as in H2, or has
  `transfer_ticks` ≤ 9; (c) between 1 and 30 of the 100 `auto` runs differ from
  their pair.
- **H4 (a server down):** without loss (jitter 0 and 1), in all four
  configurations, every `down-target` run has `transfers_aborted` = 1 and
  `transfers_completed` = 0, every `down-auto` run has `transfers_completed` = 1,
  and in every pair of the same seed `down-auto` has fewer `unavailable_ticks`
  (800 pairs).
- **H5 (a server down, under loss):** at 100‰, in each configuration, at least 65
  of the 100 `down-auto` transfers complete, and `down-auto` has fewer
  `unavailable_ticks` than `down-target` in at least 70 of the 100 pairs.
- **H6 (the transfer's flag under the vote lease):** without loss (jitter 0 and
  1), every `transfer-leasevote`, `auto-leasevote`, `transfer-prevote-leasevote`,
  and `auto-prevote-leasevote` row equals the row of the same variant, seed, and
  condition without the vote lease (EXP-0023's committed `transfer` rows; this
  experiment's `auto` rows) in every column but `scenario`, in the run and the
  timeline tables, and every one of those transfers completes (800 pairs).

**Counterexamples:** H0: a violation. H1: a differing line. H2: a differing pair.
H3: an incomplete loss-free `auto` transfer; a differing run with
`transfer_ticks` above 9; a configuration with 0 or more than 30 differing runs.
H4: a `down-target` run that does not abort, a `down-auto` run that does not
complete, or a pair where `down-auto` is as long or longer unavailable. H5: a
configuration with fewer than 65 completions or fewer than 70 better pairs. H6: a
differing pair, or an incomplete transfer.

**Exploratory, with no prediction:**
- `auto` against `transfer` at 100‰: completions, unavailable ticks, how many
  runs differ.
- `crash` and `lost-target` under the vote lease, with and without loss: what the
  rule costs an ordinary election here.
- `down-auto` at 100‰: how its transfers end when they do not complete.
- The client's requests in each arm.

**Known before registration:**
- EXP-0023's committed results, which H1 reproduces by construction, and which
  H2 and H6 predict for the new arms: those two test the mechanism, not a new
  quantity.
- A v1.8 unit test re-runs seed 116 of EXP-0023's `handover-transfer` at
  jitter 1 and 100‰ (a published row of the control arm), in every `test` and
  `verify`.
- The unit tests: scripted-peer cases with hand-derived ticks, a cluster case
  that pins the window to the minimum election timeout, a property test of
  automatic transfers under faults (64 runs in sixteen configurations), the
  demos at seed 0 (golden masters checked by hand: `auto` repeats `transfer`;
  `down-auto` hands over to n3 in 4 unavailable ticks, `down-target` aborts with
  24), the scenario tests on seeds 1–12 and on development seed 38 at 100‰
  (where the leader asked in `down-auto` is the leader of the asking tick, n4,
  not L), and the fixture plan `experiment-auto-transfers.plan` (seeds 1–2).
- A development fuzz on seeds 1–100: 11 200 runs, 61 210 choices recomputed from
  the traces, 0 disagreements, 0 violations.
- The build audit, on seeds 1–100: a property harness of 16 800 stories with an
  oracle of its own (0 bad); its mutants led to three more test parts. It found
  that a refused automatic request left the demo waiting as long as the leader
  led; the scenario sentence above is the fix. At 200–400‰, 7 of 2 387 automatic
  runs were refused `NO_TARGET`; none of the 3 000 development runs of this
  record's automatic arms (at most 100‰) was.
- **Development runs of the four plans on seeds 1–100**, which shaped the
  thresholds:
  - the control's five tables equal EXP-0023's development tables on seeds 1–100;
  - H2: 400 of 400 pairs equal;
  - H3: 100 of 100 transfers completed in each configuration; 8, 9, 8, and 9 runs
    differed (plain, PreVote, CheckQuorum, both), each with `TimeoutNow` at M and
    `transfer_ticks` 6–9 (the named targets took 8–10 there; 1–1.4 ticks more on
    average);
  - H4: 800 of 800 (`down-target` aborted every time and was unavailable for
    20–114 ticks; `down-auto` completed every time, unavailable for 4–6);
  - H5: 82, 89, 82, and 89 of 100 completed; `down-auto` was less unavailable in
    91, 95, 89, and 91 pairs;
  - H6: 800 of 800 pairs equal;
  - exploratory: at 100‰, `auto` completed 82, 88, 82, 88 of 100 against
    `transfer`'s 83, 90, 83, 90, with 8 to 12 runs differing per configuration;
    under the vote lease `crash` differed from the plain arm in 2 of 100 loss-free
    runs at jitter 1 and none at jitter 0, and `lost-target` in none; at 100‰ the
    arms with the vote lease alone differed from their plain arms in 11–16 of 100
    runs, those with PreVote too in none.

None of these used seeds 101–200, except the v1.8 unit test named above.

## Method and controls

- **Plans:** [exp-0037-base.plan](data/exp-0037-base.plan),
  [exp-0037-checkquorum.plan](data/exp-0037-checkquorum.plan),
  [exp-0037-down.plan](data/exp-0037-down.plan), and
  [exp-0037-leasevote.plan](data/exp-0037-leasevote.plan); 2400 runs each, seeds
  101–200, with `metrics clients`, `metrics transfers`, and the `available` series
  (so the timeline tables carry `unavailable_ticks`).
- **Commands,** from a clean worktree at the pre-registration commit:

  ```sh
  java tools/Chronos.java build
  for p in base checkquorum down leasevote; do
      java -jar build/chronos.jar report docs/06-experiments/data/exp-0037-$p.plan OUT
  done
  ```
  The CSVs are copied into `docs/06-experiments/data/` and committed separately;
  the charts are not committed.
- **H1's check, before any hypothesis is read** (D = `docs/06-experiments/data`,
  for P in `base` and `checkquorum`, and each table T in `runs`, `timeline`,
  `summary`, `timeline-summary`, and `series`):

  ```sh
  N=$(tail -n +2 D/exp-0023-P-T.csv | wc -l)
  diff <(tail -n +2 D/exp-0023-P-T.csv) <(tail -n +2 OUT/exp-0037-P-T.csv | head -n "$N")
  ```
  Every diff empty.
- **Pairing** uses the identity columns (scenario base and configuration, seed,
  jitter, loss) of the run and timeline tables; "equal in every column but
  `scenario`" compares the rest of the line.
- **The run:** the plans and these hypotheses are committed and pushed before the
  first held-out run.

## Results

Not run yet.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-27 | — | Planned; hypotheses committed before the first run |

[EXP-0023](EXP-0023-leadership-transfer.md) ·
[ADR-0033](../05-decisions/0033-automatic-transfer-target.md) ·
[Experiments](index.md)
