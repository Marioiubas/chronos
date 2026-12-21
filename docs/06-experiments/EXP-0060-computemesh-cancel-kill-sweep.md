---
title: "EXP-0060 — A declared fault-timing sweep for the cancel/kill race (E6-1)"
type: experiment
status: verified
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# EXP-0060 — A declared fault-timing sweep for the cancel/kill race (E6-1)

This note validates
[ADR-0055](../05-decisions/0055-computemesh-cancel-kill-sweep.md), the widening
for E6-1 of [EXP-0058](EXP-0058-computemesh-1.3-triage.md).

**Three kinds of evidence appear here, kept apart:**

- **Simulated results:** the predictions. They are not measurements.
- **Comparisons with observations E5 already recorded**
  ([EXP-0057](EXP-0057-computemesh-1.3-campaign.md)). No process ran for these
  comparisons.
- **New implementation tests:**
  - 10 local runs of the guard scenario;
  - 10 CI runs of the guard scenario;
  - 10 CI runs of the race scenario, from the same campaign.

  All of them ran real `cmesh` processes on one host at a time. They are not
  production observations and not benchmarks.

Nothing here is acceptance or operational evidence.

## Question

1. Does a reviewed sweep file that moves the kill of `cancel-then-worker-kill` by
   0 or +1 tick give the prediction the draft expected?
2. Do the 30 E5 observations then compare with no discrepancy, with only E6-1's
   rows changing?
3. Does the guard scenario `cancel-then-late-worker-kill` hold h4 strictly
   against real runs?

## Setup

- **Chronos:** `395645d`, with a clean tree for every committed prediction and
  comparison.
- **Toolchain:** Rust 1.97.0, std only. OpenJDK 25.0.5.1 for `check-docs` and
  `verify`.
- **Host:** Linux 6.18.44 x86_64, the cloud container.
- **ComputeMesh:** `src/` at the 1.3.0-rc.3 pin `101532e`.
- **Harness:** `9be5d75` on draft PR #17.
- **Model:** `computemesh-1.3.0-rc.3+m2` for every new prediction (ADR-0054). Its
  behaviour outside s1 is m1's.
- **CI:** run 50861313839 (`Differential-Runs: 10`, `Differential-Milestone:
  true`). Its artifacts expire on 2027-03-21.

```sh
B=rust/target/release/chronos
M=computemesh-1.3.0-rc.3+m2
D=docs/06-experiments/data/exp-0060
# the swept prediction, the guard's prediction, and the unswept m2 prediction for the diff
$B predict rust/differential/1.3.0-rc.3/cancel-then-worker-kill.json $D/predictions model=$M \
   sweep=rust/differential/1.3.0-rc.3/sweeps/cancel-then-worker-kill.json
$B predict rust/differential/1.3.0-rc.3/cancel-then-late-worker-kill.json $D/predictions model=$M
$B predict rust/differential/1.3.0-rc.3/cancel-then-worker-kill.json $D/unswept-m2 model=$M
# D4: each E5 observation set, unchanged, against the swept prediction
$B compare $D/predictions/cancel-then-worker-kill-swept-prediction.json \
   docs/06-experiments/data/exp-0057/HOST/observations/cancel-then-worker-kill-observed.json $D/differentials/HOST
# the guard, in ComputeMesh at 9be5d75 (the same run in CI, 10 runs per scenario)
CHRONOS_OBSERVATION_DIR=$O CHRONOS_RUNS=10 cargo test --release --test differential -- \
   --ignored --test-threads 1 --exact cancel_then_late_worker_kill
$B compare $D/predictions/cancel-then-late-worker-kill-prediction.json $O/cancel-then-late-worker-kill-observed.json DIR
```

## Results

### 1. The swept prediction

Data: `predictions/cancel-then-worker-kill-swept-prediction.json` and
`prediction-diff.txt`.

The prediction has 40 runs: seeds 1 to 20, each at offsets 0 and +1.

| Property | Offset 0 (kill at 61) | Offset +1 (kill at 62) | Swept |
|---|---|---|---|
| h4-no-orphans | fails 20 of 20 | holds 20 of 20 | **varies** (20 pass, 20 fail) |
| `orphaned_runs` | 2 to 2 | 0 to 0 | 0 to 2 |
| i7-no-requeue-after-cancel | holds 20 of 20 | holds 20 of 20 | holds 40 of 40 |
| Outcome | `1:CCCCCC` 20 of 20 | `1:CCCCCC` 20 of 20 | `1:CCCCCC` 40 of 40 |

- **Nothing else differs.** No other property differs between the offsets.
- **The diff against the unswept m2 prediction** has only these changes:
  - the name;
  - the run count;
  - `varied`;
  - the swept record;
  - h4;
  - the `orphaned_runs` range;
  - the counts doubling from 20 to 40;
  - the one changed limitation line.
- **Committed predictions are unchanged.** The m1 prediction E5 compared against,
  `data/exp-0054/predictions/cancel-then-worker-kill-prediction.json`, is
  reproduced byte for byte by `predict` at `395645d`.

### 2. Re-judging E5's observations (D4)

Data: `differentials/{local,ci,macos}/` and `verdict-changes.csv`.

| Host (harness) | Verdicts | Agree | Discrepancy | Not observable | Not exercised |
|---|---|---|---|---|---|
| local (`9b1ad88`) | 230 | 110 | **0** (was 20) | 100 | 20 |
| CI (`9b1ad88`) | 230 | 110 | **0** (was 20) | 100 | 20 |
| macOS (`ab4f82b`) | 230 | 110 | **0** (was 20) | 100 | 20 |

- **Exactly 60 verdicts change:** h4 and `orphaned_runs`, from `discrepancy` to
  `agree`, in each of the 10 runs on each host. No other verdict changes.
- **Every compare exits 0.**

### 3. The guard, and 10 new runs of the race

Data: `guard/{local,ci}/` and `race-ci-9be5d75/`, with `summary.csv`.

| Set | Runs | h4 | `orphaned_runs` | i7 | Outcome | Live before the cancel / the kill | Compare |
|---|---|---|---|---|---|---|---|
| Guard, local (`9be5d75`) | 10 | pass, agree 10 of 10 | 0, agree | pass, agree | `1:CCCCCC` | 4 / 0 in 10 of 10 | 0 discrepancies, exit 0 |
| Guard, CI run 50861313839 | 10 | pass, agree 10 of 10 | 0, agree | pass, agree | `1:CCCCCC` | 4 / 0 in 10 of 10 | 0 discrepancies, exit 0 |
| Race, CI run 50861313839 | 10 | pass, agree with `varies` | 0, in 0 to 2 | pass, agree | `1:CCCCCC` | 4 / 0 in 10 of 10 | 0 discrepancies, exit 0 |

- **What the guard predicts.** The guard's own prediction is h4 holds in 20 of 20
  with `orphaned_runs` 0. So a real run that left an orphan would be a
  discrepancy.
- **What the bundles keep.** Each CI bundle keeps its `environment.json` and its
  `SHA256SUMS`, and every entry verified.
- **Logs are left out.** The coordinator and worker logs are not committed,
  because they print tokens. They remain in the CI artifacts until 2027-03-21.

### CI on the PR

- **On `9be5d75`, `windows-build` failed** in ComputeMesh's own
  `tests/windows.rs::health_check_processes_do_not_outlive_their_check`.
  - It was not this change: that file was unchanged since the pin, and the same
    test failed on the pin `101532e`.
  - It passed on the seven earlier harness commits.
- **`b5794ea` ports** the test-only fixes of `rc/1.3` (`317c510`, `0ed3df1`).
  The test still failed there: the grandchild survived 2 s past the check's
  exit.
- **The test is intermittent across commits, whatever the harness change:**

  | Commit | Version of the test | `windows-build` |
  |---|---|---|
  | `101532e` (the pin) | old | fail |
  | 7 harness commits before `9be5d75` | old | pass |
  | `317c510` and `98e8036` on `rc/1.3` | | fail |
  | `9be5d75` | old | fail |
  | `0ed3df1` on `rc/1.3` | fixed | pass |
  | `b5794ea` | fixed | fail |

- **Not diagnosed, and left for the owner.** This needs a Windows reproduction.
  It may be a timing problem in the test, or a health-check child that escapes
  the process-tree kill on Windows (CM13-01). This campaign keeps ComputeMesh
  `src/` at the pin and fixes nothing there.
- **Two comments on PR #17** say this. `windows-build` was re-run once on
  `b5794ea`, and it passed. The test failed once and passed once on the same
  commit, so it is intermittent.
- **The PR's head `b5794ea` is green: 23 of 23 checks.** That includes all 15
  differential jobs, at one run each.
- **The 10-run campaign on `9be5d75`** (run 50861313839) is recorded in
  [the journal](../07-journal/2026-12-21-computemesh-cancel-kill-sweep.md), job
  by job.

## Limitations

- **The widening is narrow.** It covers one tick and one fault, because the
  model's resolution is one tick. It is not a finer model. If more races of this
  kind appear, ADR-0055's alternative 2 is the answer.
- **h4 on the race scenario no longer tests the abort's speed.** The guard does,
  but only at a gap of 2.5 s. Between 250 ms and 2.5 s, nothing is tested.
- **The local guard run timing.** The run started before the harness commit
  `9be5d75` was made, and the commit changed no file during the run. The
  observation names `9be5d75`, which is the tree that ran.
- **Counts, not estimates.** The runs are finite: 10 per set, on one Linux
  container and one CI runner type. No new macOS run was made. macOS appears
  only through E5's recorded observations.
- **Nothing here is a ComputeMesh claim.** h4 is a hypothesis of the model, not
  a documented ComputeMesh guarantee.

## Conclusion

1. **E6-1 is closed as kind 3**, an under-specified prediction. The widening is a
   reviewed file that names its scenario, fault, offsets, decision and reason.
2. **All 30 E5 observations of the race now agree.** Exactly 60 verdicts
   changed, all of them E6-1's.
3. **The guard keeps h4 strict** where the model can resolve it, and 20 of 20
   real runs agree with it.
4. **No ComputeMesh `src/`, acceptance pin, CodeProof record or IntelligenceOS
   contract changed.**

## Relationships

- Decision: [ADR-0055](../05-decisions/0055-computemesh-cancel-kill-sweep.md),
  under [ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md)
  §7 and [ADR-0053](../05-decisions/0053-computemesh-1.3-differential-campaign.md)
  §4.1.
- Triage: [EXP-0058](EXP-0058-computemesh-1.3-triage.md) E6-1. Observations:
  [EXP-0057](EXP-0057-computemesh-1.3-campaign.md). Model revision:
  [EXP-0059](EXP-0059-computemesh-rc3-m2.md).
- Data: `docs/06-experiments/data/exp-0060/`.
