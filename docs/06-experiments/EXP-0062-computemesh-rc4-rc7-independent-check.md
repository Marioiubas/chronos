---
title: "EXP-0062 — An independent check of the earlier sessions' rc.4–rc.7 models (ADR-0059 G1)"
type: experiment
status: verified
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# EXP-0062 — An independent check of the earlier sessions' rc.4–rc.7 models (ADR-0059 G1)

## Question

Other sessions built the rc.4–rc.7 models and compared them with real macOS
runs. Can their recorded results be re-derived from their committed inputs?

- **Predictions.** Is each recorded prediction exactly what the committed
  scenario file gives?
- **Differentials.** Is each recorded differential exactly what `compare` gives
  on the recorded observations?

A counterexample is any prediction, or any data line of a differential, that
differs.

## Method

- **Where it ran.** The script
  [`data/exp-0062/g1.sh`](data/exp-0062/g1.sh), run by this session on the
  owner's Mac:
  - macOS 26.5.2, arm64;
  - rustc 1.100.1;
  - the Chronos checkout `~/computemesh/e5-chronos`.
- **Which comparisons.** For each candidate, the latest recorded comparison
  directory in `~/intelligenceos/differential-observations/1.3.0-rc.N/`:

  | Candidate | Comparison directory |
  |---|---|
  | rc.4 | `_chronos-compare-2b9afec` |
  | rc.5 | `_chronos-compare-606b8cb` |
  | rc.6 | `_chronos-compare-b056b64` |
  | rc.7 | `_chronos-compare-07cab50` |

- **Steps, per candidate.**
  1. Build `chronos` at the commit the directory names, in a clean worktree.
  2. For each scenario the directory holds, take the scenario file from that
     commit.
  3. Run `predict … runs=20` and compare the output with `cmp` against the
     recorded prediction.
  4. Run `compare` with the recorded prediction and every `run-*/observation.json`.
  5. Compare the differential JSON and CSV with `cmp`.
- **Inputs not copied.** The observations, worker logs and binaries stay on
  the owner's Mac. Only the per-scenario results are committed:
  [`data/exp-0062/g1-summary.tsv`](data/exp-0062/g1-summary.tsv) and
  [`data/exp-0062/csv-header-check.txt`](data/exp-0062/csv-header-check.txt).

## Observations

| Candidate | Scenarios | Prediction | Differential JSON | Differential CSV |
|---|---|---|---|---|
| rc.4 | 11 | 11 same | 11 same | 11 differ in line 1 only |
| rc.5 | 15 | 15 same | 15 same | 15 differ in line 1 only |
| rc.6 | 15 | 15 same | 15 same | 15 same |
| rc.7 | 16 | 16 same | 16 same | 16 same |

**All 57 predictions and 57 differential JSONs are reproduced byte for byte.**
The 57 CSVs match in every data line. The only differences are the 26 rc.4 and
rc.5 CSVs' provenance headers:

- **What they say.** The recorded headers name `revision=a572fb4 tree=dirty`
  (rc.4) and `revision=26f4e74 tree=dirty` (rc.5).
- **What the directories say.** The directory names say `2b9afec` and `606b8cb`.
- **Why it does not change a result.** The `sources=` hash of the Rust sources
  is the same in both headers. So the binary that wrote them was built from
  the same source as those commits, just before they were committed.
- **What it is.** A provenance-recording slip in the earlier sessions' runs,
  not a result change. It is recorded here and left as they wrote it.

## Analysis and limitations

- **What this establishes.**
  - The earlier sessions' committed scenario files determine their recorded
    predictions.
  - Their recorded observations determine their recorded verdicts.
- **What it does not establish.**
  - It does not show that the observations are faithful to the real rc.4–rc.7
    binaries. No ComputeMesh process was run here.
  - It does not show that their harness is correct.
  - These stay as the previous agents reported them, on one macOS host, with
    no Linux runs.
- **The rc.4 directory checked.** Only the later comparison directory was
  checked (`_chronos-compare-2b9afec`, not `-f5eb426`).

## What this found for G2

The integration step (ADR-0059 G2) was tried as a merge on a scratch branch and
then aborted, so nothing was committed. It conflicts in 12 Rust files, about
75 hunks. The reason is structural:

- **Two services models.** Both lines started from `f50c973` and each built
  its own model of ComputeMesh services:
  - this branch, for rc.3 (E4, `service_check.rs`, s1–s8, health checks): 3,066
    lines added under `rust/src/computemesh`;
  - the other line, for rc.4–rc.7 (F2, `s3`/`s3b`, held dispatch, `started`):
    1,384 lines added under `rust/src/computemesh`.
- **Different shapes.** The two use different scenario keys (`exit` and `kill`
  workloads, `health`) and different check names. Each has predictions checked
  against real runs.
- **Why this is not a routine conflict fix.** Keeping both sides' predictions
  byte-identical means keeping both behaviours. ADR-0059 assumed an ordinary
  conflict resolution. It needs a decision on how two independently built
  models live together, so G2 stops here for the owner.

## Run history

- 2026-12-21: G1, as above (this session, on the owner's Mac).
