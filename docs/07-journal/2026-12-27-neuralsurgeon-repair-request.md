---
title: "2026-12-27 — A repair request for NeuralSurgeon"
type: journal
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# 2026-12-27 — A repair request for NeuralSurgeon

## Done

- The owner accepted [ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md) with the recommended answers.
- A [repair request](../06-experiments/neuralsurgeon-repair-request.md) for the owner to paste, with 11 tests. All of them fail on NeuralSurgeon's `main`, `6f4e202`.
- The cause of the wrong learning rate was tested: with one change in a scratch copy, all four schedulers resume exactly.

## Learned

- **An explanation is worth testing before it is sent.** "Put the rate back" repaired three schedulers and not the fourth, which also changes the momentum.
- **A test of a race can pass by luck.** The request says which one that is.

## Next

NeuralSurgeon repairs. Then its commit is tested on Linux, and N1, the model, is built.

## AI assistance

Claude Code wrote the request and the tests. No other agent has reviewed them.
