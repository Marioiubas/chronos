---
title: "EXP-0066 — One ComputeMesh model gives the outputs of the two it replaced (ADR-0063 U2 and U4)"
type: experiment
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# EXP-0066 — One ComputeMesh model gives the outputs of the two it replaced (ADR-0063 U2 and U4)

## Question

1. Does the merged model reproduce every output of the baseline
   ([EXP-0065](EXP-0065-baseline-before-the-merge.md))?
2. Would the baseline fail if a rule of the version table were wrong?
3. Do scenarios nobody recorded also give the same files?

## Method

- **Builds.** The merged tree, against the two builds kept from U1: this line's (`b194177`,
  whose model is `ea814a0`'s) and the other line's (`f49c0d6`). Rust 1.97.0, release, Linux
  container. No ComputeMesh process was run.
- **The baseline.** `cargo test --release --test baseline`. No row was re-recorded.
- **Deliberate breaks.** In a scratch copy, one rule at a time was changed for the versions
  that use it, and the baseline had to fail.
- **Random scenarios.** A scratch script (not committed) wrote random scenarios for all
  eight model names: workers, slots, latency, commit time, failed commits, failed starts,
  services with and without health checks, batch jobs, cancels, replica exits, crashes,
  power losses, partitions, jitter and loss. Each went through `scenario` and `predict`
  (20 seeds) on the old and the merged build. The exit status and every output file had to
  match, except the evidence manifest, which names the build.

## Observations

**The baseline: 718 of 718 outputs match**, traces included. 710 matched on the first full
run of the merged tree. Eight were added in U2 (below).

**Random scenarios: one difference found and removed, then none.**

- The first run (seed 1) found one differing rc.6 scenario in about 750. The trace was the
  same; the measurement `replica_starts` was 8 in the old build and 3 in the merged one.
- *Cause.* A power loss erased a service before a checkpoint, and the next batch job got the
  same job number. The rc.4 to rc.9 checker goes on counting that number's starts as replica
  starts. The merged checker counted replicas only.
- *Decision.* The old count is a flaw in the checker, but a recorded name's outputs may not
  change (ADR-0063 §2). The merged checker keeps it, with a comment.
- *After the fix.* Seeds 1 and 2 again, then 3 and 4: no difference. Seeds 3 and 4 alone are
  801 `scenario` and 801 `predict` comparisons.

**Deliberate breaks: 19 of 19 caught.** The unchanged copy passes.

| Rule changed | Outputs that differed |
|---|---|
| rc.4 and later do not count losses in `restarts` | 53 |
| rc.3 counts them | 14 |
| rc.4 and later do not store a dispatched replica as running | 80 |
| rc.5 and later do not hold `Assign` | 76 |
| rc.4 holds it | 11 |
| rc.6 and later count a dispatch that was never sent | 6 |
| rc.5 does not count it | 2 |
| rc.7 and rc.9 count a failed start | 4 |
| rc.6 does not count it | **0**, then 1 with the new probes |
| rc.3 times a run at dispatch | 6 |
| rc.4 and later time it at the worker | 10 |
| rc.3+m2 loses its `s1` rule | 7 |
| rc.3 gains it | 12 |
| `s3`, `s3b` or `s3c` replaced by another contract | 26, 33, 27 |
| No `exit-code` from rc.4 on | 109 |
| `exit-code` under rc.3 | 26 |
| The reused job number is not counted | 5 (with the new probes) |

**The eight new rows.** Two gaps had been shown, so two probe scenarios were added:
failed starts for rc.4 to rc.6 (three rows), and a reused job number for rc.4 to rc.9 (five
rows). Their hashes come from the other line's old build, not from the merged one.

## The 14 pairs as tests (U4)

[EXP-0064](EXP-0064-two-services-models-compared.md) compared the two models by hand on 14
scenarios, each written once for rc.3 and once for rc.4. `rust/tests/model_pairs.rs` repeats
that comparison on the merged model, over the same 20 seeds, from the recorded inputs:

- **The inputs.** The two files of a pair ask for the same run: only the model name and the
  spelling of a replica's exit differ.
- **The same run.** In each of the 280 runs per version, the same replicas start at the same
  tick, on the same node, with the same lease. Outcomes, the 9 shared measurements and the
  15 shared checks are equal. EXP-0064 compared the number of starts, not each start.
- **The one difference.** In every run, rc.4's `restarts` is rc.3's plus the replicas lost
  with a worker or stopped by a coordinator restart. The exception is
  `service-coordinator-kill-before-commit`, where the start was not on disk (CM13-04). All
  14 recorded rows are reproduced.

**Would they notice?** The 19 breaks above were repeated against these tests. Four are
caught: `restarts` counting losses under either version, a dispatched replica not stored as
running, and rc.4 holding `Assign`. These are the ones that separate rc.3 from rc.4 in these
scenarios. The other 15 change later versions, a check only one version has, or a run length
or job number no pair reaches; the baseline catches them. The baseline caught these four
too, so the pairs add no coverage of single rules. They add a statement the hashes cannot
make: what the versions share, and the one way they differ.

## Analysis and limitations

- **What it establishes.** On the recorded files and on these random scenarios, the merged
  model is the same function as the two old ones, and each rule in the table is needed.
- **What it does not.** It is not a proof of equality, and it does not show that the
  predictions are right. It says nothing about ComputeMesh.
- **What stays wrong on purpose**, for a later `+m2` revision of rc.4 to rc.9:
  - the reused job number above;
  - a run timed from its dispatch, not at the worker (EXP-0065).
- **Traces did not change.** ADR-0063's question 2 allowed new wording for rc.4 to rc.9
  service traces. It could not be used: every invariant report holds its trace's SHA-256,
  and the reports may not change. Both wordings are kept.
- **One difference outside the files.** For a `chronos-observation/1` file that declares a
  harness-only property which then fails, `compare` prints one more line than the other line
  did. Its output files are the same.

## Reproduce

From `rust/`: `cargo test --release --test baseline --test model_pairs`.
