---
title: "EXP-0051 — ComputeMesh differential campaign (D1–D5): triage of every discrepancy and a confirmation run"
type: experiment
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# EXP-0051 — ComputeMesh differential campaign (D1–D5): triage of every discrepancy and a confirmation run

This is milestone D5 of
[ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md), and
it closes the campaign. It does three things:

1. It sorts every discrepancy recorded in D2–D4 into exactly one of §7's four
   kinds, with its evidence.
2. It reruns every scenario at the final harness revision, so that the
   summary rests on one harness.
3. It summarises what the campaign showed and what it did not.

The evidence has two sides, and they are kept apart:

- **The observations are implementation tests on one Linux container.** They
  are not production observations, and their counts are not performance
  figures.
- **The predictions are simulated results** (20 seeds each).

## Question and hypothesis

1. **Is any discrepancy a real ComputeMesh defect (§7 kind 4)?** *Hypothesis:*
   none is. Every one traces to the harness. *Counterexample:* a discrepancy
   that persists at the corrected harness, or one whose cause lies in
   ComputeMesh.
2. **Do the D2–D3 results, made while workers still joined in a race, hold
   once they join in order?** *Counterexample:* any `discrepancy` in the
   confirmation run.

## Method and controls

- **Triage.** I read every `*-differential.json` file committed for EXP-0048,
  EXP-0049 and EXP-0050, and listed each verdict that reads `discrepancy`. I
  also listed the one harness error found in D2's exploratory run, which was
  never recorded as data. Each item has its own row in
  [`data/exp-0051/triage.csv`](data/exp-0051/triage.csv), with its kind, cause,
  evidence and action.
- **Confirmation run.** Harness `3114ac3`, the head of the draft pull request
  Marioiubas/computemesh#16, ran the four scenarios not yet run at that
  revision, ten times each:

  ```sh
  CHRONOS_RUNS=10 cargo test --release --test differential -- --ignored --test-threads 1 \
      cancel_running worker_kill worker_stop publish_restart
  ```

  It took 1330.86 s (22 min). Stale-partition's ten runs at `3114ac3` are EXP-0050's
  control, and they are not repeated here.
- **Chronos.** The binary is built from `cc05ca5` with a clean tree. For each
  scenario it ran `predict` with 20 seeds and then `compare`. `verify-evidence`
  verified every bundle.

## Reproducibility record

- **Sources.**
  - Chronos: branch `claude/blissful-gates-63nq3i` at `cc05ca5` for the
    binary.
  - Harness: ComputeMesh `3114ac3`, with `src/` unchanged from `v1.2.1`
    (`4108eea`).
- **Toolchain and host.** Rust 1.97.0 on Linux 6.18.44 x86_64, executed
  2026-12-20. Every process ran as one OS user.
- **Data.** [`data/exp-0051/`](data/exp-0051/) holds the triage table and, for
  each of the four scenarios, the prediction, the observation with 10 runs,
  the differential report (JSON and CSV), and both manifests.
- **Not bit-reproducible.** A real run has no seed that replays it.

## Triage (ADR-0052 §7)

Every discrepancy and harness error, in one table:

| Id | Where | Runs | Properties | Predicted → observed | Kind | Cause | Evidence |
|---|---|---|---|---|---|---|---|
| T1 | D2, exploratory run (not data) | 1 of 1 | i3 (proxy) | holds → fail | **2, harness error** | The i3 proxy compared the recorded attempt with `TaskView.attempts`, which counts only completed attempts. | ComputeMesh assigns attempt = attempts + losses + 1. After the fix, the proxy passed in every recorded run that exercised it. |
| T2 | D2, EXP-0048 | 1 of 1 | runs_started, reruns, overlapping_tasks | 6, 2, 2 → 5, 1, 1 | **2, harness error** | Workers were started at once, so their join order was a race. The cut-off worker held one task, not two. | Same symptom as T3. Join order was not recorded at `ecc1350`, so the cause is inferred from T3. |
| T3 | D4, EXP-0050 campaign | 7 of 10 | the same three | 6, 2, 2 → 5, 1, 1 | **2, harness error** | As T2. | Both schedulers break ties by the lowest worker id. EXP-0050's control, with ordered joins, agreed in 10 of 10 runs on every count. |

**Totals.**

| Kind | Items | Discrepancy verdicts |
|---|---|---|
| 1. model error | 0 | 0 |
| 2. harness error | 3 | 24 (T2: 3, T3: 21) |
| 3. under-specified prediction | 0 | 0 |
| 4. real defect or documentation gap | 0 | 0 |

The 24 verdicts are all of the discrepancies in the committed data. T1
predates the recorded data.

**Changes to earlier readings.**

- EXP-0048 read T2 as kind 3, an under-specified prediction. EXP-0050 showed
  that the nondeterminism came from the harness, not from ComputeMesh, so the
  sweep is not widened.
- No prediction was edited in D2–D5.

**No regression contract is drafted.** §7 drafts a contract only for kind 4,
and there is none. So owner question Q4, about who reviews contracts, does not
yet arise.

## Facts that are not discrepancies

The model predicted these, or ComputeMesh documents them. They are listed so
the owner can decide whether any deserves attention. None is a §7 item.

1. **H4, orphans after a worker crash.** Reproduced in every worker-kill run:
   D2 1 of 1, D3 10 of 10, and 10 of 10 here. On Unix, the task processes of
   a `SIGKILL`ed worker outlive it.
   - `docs/failure-semantics.md` documents this ("on Unix nothing kills them").
   - §7 says a reproduced prediction is not a defect by itself, and changing
     the behaviour is the owner's decision.
2. **A coordinator restart reruns the running tasks under the same attempt
   number.** In every publish-restart run, the three tasks running at the kill
   died with their workers' connections and reran with `CMESH_ATTEMPT=1`
   again. The documentation implies this but does not say it:
   - `docs/failure-semantics.md` says that a restart turns running tasks into
     pending ones and is "not counted as a loss";
   - it also says that `$CMESH_ATTEMPT` counts "failures and losses".

   Fencing does not depend on it, because results are fenced by lease, and
   leases are never reused across restarts. A task that keys output on
   `$CMESH_ATTEMPT` could still see the same number twice. An owner may want
   one sentence added to the documentation. I make no claim of a defect, and
   no contract is drafted.
3. **Cut-off and frozen workers kill their tasks late.**
   - A worker cut off by a half-open link kills its tasks only when its 20 s
     idle limit fires. In D2 and D4 that was about 8 s after the coordinator
     had started their reruns, so each such task briefly ran twice.
   - A frozen worker's tasks keep running, and finish, while it is frozen.

   Both match the documented design ("it kills its running tasks as soon as it
   notices"). The model predicts the overlap counts, and the documented result
   fencing makes the overlap harmless to recorded outcomes.

## Confirmation run

**Verdicts** (`compare`, over 10 runs each, harness `3114ac3`):

| Scenario | Outcomes | agree | reproduced | discrepancy | not_observable | not_exercised |
|---|---|---|---|---|---|---|
| cancel-running | `1:CCCCCC` ×10 | 100 | 0 | 0 | 90 | 30 |
| worker-kill | `1:SSSSSSSSSSSS` ×10 | 110 | 10 (H4) | 0 | 80 | 20 |
| worker-stop | `1:SSSSSS` ×10 | 110 | 0 | 0 | 80 | 30 |
| publish-restart | `1:SSSSSS` ×10 | 120 | 0 | 0 | 80 | 20 |

Workers joined in the scenario's order in all 40 runs: `n2, n3` for
cancel-running, and `n2, n3, n4` for the others.

**Counts.** Each count took one value in all ten runs, inside the predicted
range in brackets:

| Scenario | runs_started | reruns | overlapping_tasks | orphaned_runs | restarts |
|---|---|---|---|---|---|
| cancel-running | 4 [4] | 0 [0] | 0 [0] | 0 [0] | 0 [0] |
| worker-kill | 14 [13–14] | 2 [1–2] | 2 [0–2] | 2 [1–2] | 0 [0] |
| worker-stop | 8 [8] | 2 [2] | 2 [0–2] | 0 [0] | 0 [0] |
| publish-restart | 9 [7–12] | 3 [1–6] | 0 [0] | 0 [0] | 1 [1] |

These are the same values D3 and D4 observed. The ordered joins changed no
verdict in these four scenarios. In publish-restart, all three rerun tasks ran
twice as attempt 1, in all 10 runs (fact 2 above).

## Campaign summary (D2–D5)

Every real run of the campaign, by harness revision. The harness is the
draft pull request; ComputeMesh's `src/` is `v1.2.1` throughout.

| Record | Harness | Scenarios × runs | agree | reproduced | discrepancy |
|---|---|---|---|---|---|
| EXP-0048 (D2) | `ecc1350` | 4 × 1 | 41 | 1 | 3 (T2) |
| EXP-0049 (D3) | `d32a620` | 3 × 10 | 320 | 10 | 0 |
| EXP-0050 campaign (D4) | `d32a620` | 2 × 10 | 209 | 0 | 21 (T3) |
| EXP-0050 control (D4) | `3114ac3` | 1 × 10 | 110 | 0 | 0 |
| this note (D5) | `3114ac3` | 4 × 10 | 440 | 10 | 0 |

**At the final harness, `3114ac3`,** all five scenarios have ten runs each:

- 550 `agree` and 10 `reproduced` verdicts;
- **0 discrepancies**.

## Analysis and limitations

- **Question 1: supported. No discrepancy is a ComputeMesh defect.**
  - All three items are harness errors (kind 2).
  - There are no model errors and no under-specified predictions.
  - With nothing in kind 4, no regression contract is drafted, and no failing
    test is proposed to ComputeMesh.
- **Question 2: supported.** At the corrected harness, all 40 runs of the four
  other scenarios agreed. So D2's and D3's results do not depend on the join
  race.
- **What this means.** The Chronos model `computemesh-1.2.1` and ComputeMesh
  `v1.2.1` agree on every property the harness can see, in these five
  scenarios, on these runs:
  - every invariant that could be observed;
  - the placement counts;
  - the reruns and overlaps;
  - the orphans after a worker crash;
  - what survives a coordinator restart.

  This is agreement on finite runs on one host. It is not proof of
  correctness, and not a guarantee for other hosts, loads or timings.
- **What the campaign could not see.**
  - i1, i2, i5, i8, i9, i10, i11 and H1 are `not_observable` from outside.
  - i3 is a proxy, and i4 and i6 are partial.
  - `results_lost_to_restarts` is not measured.

  Seeing more would need instrumentation inside ComputeMesh, which ADR-0052 §5
  rules out for this campaign.
- **What it found.** It found three errors in its own harness and one
  documentation nuance (fact 2), and it reproduced one documented behaviour
  (H4). The harness errors show why every discrepancy is triaged before it is
  attributed.
- **Limits.**
  - One Linux host, one OS user, loopback TCP, a relay in user space.
  - Ten runs per scenario at each revision.
  - Default timings only, and five scenarios.
  - ComputeMesh `v1.2.1` only.

## Run history

- **2026-12-20, triage.** Read every committed differential report of
  EXP-0048–0050, and wrote `triage.csv`.
- **2026-12-20, confirmation run.** Harness `3114ac3`, four scenarios ten times
  each, in one command.
