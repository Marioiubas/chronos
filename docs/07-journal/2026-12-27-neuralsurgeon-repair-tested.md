---
title: "2026-12-27 — NeuralSurgeon's repair tested"
type: journal
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# 2026-12-27 — NeuralSurgeon's repair tested

## Done

- NeuralSurgeon's `563ab3f` and `55b9143` were tested on Linux ([EXP-0093](../06-experiments/EXP-0093-neuralsurgeon-repair-linux.md)). All seven repairs hold, and its suites pass.
- A [second request](../06-experiments/neuralsurgeon-second-request.md) for the owner to paste: one new fault, T10, and two sentences for the documentation.

## Learned

- **Testing a repair with more than the reported cases finds what the report missed.** I had tried only one optimizer. With two, the snapshot is half a step.
- **Count cases by what they do, not by their names.** Two of my schedules were the same one, so the count was one too high before I corrected it.
- **Do not measure beside a full test suite.** A few trials hit their time limit and had to be run again.

## Next

The owner merges, NeuralSurgeon repairs T10, and then N1, the model, is built.

## AI assistance

Claude Code ran the tests and wrote the records. NeuralSurgeon's repair was also written by an AI session. No separate agent has reviewed either.
