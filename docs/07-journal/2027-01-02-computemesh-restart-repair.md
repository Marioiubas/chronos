---
title: "2027-01-02 — ComputeMesh's repair of the lost stop holds"
type: journal
status: verified
created: 2027-01-02
updated: 2027-01-02
tags: [chronos]
---

# 2027-01-02 — ComputeMesh's repair of the lost stop holds

## Done

- [ADR-0078](../05-decisions/0078-computemesh-1.7.0-restart-repair.md): a model of ComputeMesh 1.7.0, 31 predictions, a campaign file, then 310 runs on the released program ([EXP-0123](../06-experiments/EXP-0123-computemesh-1.7.0-campaign.md)). 309 are as predicted, and one could not be judged. 90 runs of the old release 1.3.0 were the control.
- An AI agent that wrote neither side [reviewed it](../06-experiments/ai-review-computemesh-1.7.0.md). It found one way to lose a service that no scenario tried. I repeated that.
- `C1-1` has a fixed side in the regression corpus.
- A [report](../06-experiments/computemesh-1.7.0-report.md) for ComputeMesh is ready.

## Checked

On the tree of this commit, Linux x86_64: `cargo fmt --check` and `cargo clippy -D warnings` clean; `cargo test --release` 1,203 passed, 0 failed, 10 ignored (they write files or take long); `corpus-check` 38 of 38;
`java tools/Chronos.java verify` passed with 788 tests. In an earlier run that day the new test of EXP-0123 failed: it counted the run without a verdict as judged. The test was corrected, not the data.

## Learned

- **Ask what else can touch the thing that was promised.** A stop, a crash and a restart were in the model. The clean-up that deletes finished jobs was not, and it breaks the same promise.
- **Count the scenarios that showed the fault, not the ones written for it.** Nine were written for it, and three showed it in runs that count.
- **A fault must be able to fail a run.** Where the harness waits for a service that never comes back, it calls the run inconclusive, and the fault hides in a gap.

## Next

The owner pastes the report. After an answer from ComputeMesh, the clean-up gets a model.

## AI assistance

Claude Code wrote the model, the harness and this record. Another AI agent wrote the review. The owner decided to start the test.
