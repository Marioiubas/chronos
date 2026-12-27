---
title: "2026-12-27 — NeuralSurgeon's repair for several optimizers tested"
type: journal
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# 2026-12-27 — NeuralSurgeon's repair for several optimizers tested

## Done

- NeuralSurgeon's `4ca0d92` was tested on Linux ([EXP-0094](../06-experiments/EXP-0094-neuralsurgeon-two-optimizers-linux.md)). T10 is repaired, and the earlier repairs still hold.
- A [third request](../06-experiments/neuralsurgeon-third-request.md) for the owner to paste: T11 and T12, both about gradients that are left over, and two sentences for the documentation.

## Learned

- **Random loops find what chosen loops miss.** NeuralSurgeon's tests have twelve kinds of loop and pass. A script that makes loops at random found the thirteenth within minutes.
- **A test must fail for the right reason.** My first test for T12 failed because there was no snapshot yet after the first iteration, not because of the fault. I saw it only when I printed each result.
- **A failure in a merge can belong to the other branch.** One test failed on the trial merge. Running it on that branch alone showed where it came from.

## Next

NeuralSurgeon repairs T11 and T12, the owner merges, and then N1, the model, is built.

## AI assistance

Claude Code ran the tests and wrote the records. NeuralSurgeon's repair was also written by an AI session. No separate agent has reviewed either.
