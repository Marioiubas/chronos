---
title: "2026-12-27 — NeuralSurgeon's repair for leftover gradients tested"
type: journal
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# 2026-12-27 — NeuralSurgeon's repair for leftover gradients tested

## Done

- NeuralSurgeon's `6264cbb` was tested on Linux ([EXP-0095](../06-experiments/EXP-0095-neuralsurgeon-leftover-gradients-linux.md)). T11 warns now, and T12 is exact. The earlier repairs still hold. No new fault was found.

## Learned

- **Seeds make a repair easy to judge.** The random loops that were wrong before could be made again exactly, and compared one by one: 185 silent cases became 18.
- **Extend the test to what the repair touches.** This change also went into gradient scalers and closures, which my loops did not have. With them added, the previous version shows 153 silent cases, so the test can see.
- **Suspect the test first.** The first run of the extended script showed wrong snapshots. The script had written down steps that it then left out.

## Next

The owner merges NeuralSurgeon's pull request 12. Then N1 of [ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md), the model, of the merged commit.

## AI assistance

Claude Code ran the tests and wrote the records. NeuralSurgeon's repair was also written by an AI session. No separate agent has reviewed either.
