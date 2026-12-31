---
title: "2026-12-31 — A harness for Constellation's executor"
type: journal
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# 2026-12-31 — A harness for Constellation's executor

## Done

- K2 of [ADR-0075](../05-decisions/0075-constellation-executor-campaign.md): a harness that puts faults at named calls of the real executor, as the draft pull request [Marioiubas/constellation-phase0#3](https://github.com/Marioiubas/constellation-phase0/pull/3) ([EXP-0109](../06-experiments/EXP-0109-constellation-harness.md)).
- 1,720 runs at two commits, all as the model says. The files of a task are compared for the first time.
- An [AI review](../06-experiments/ai-review-constellation-harness.md) in two rounds, and the corrections. No code of Chronos changed.

## Learned

- **Two parts that hold the same wrong belief agree with each other.** The part that places a fault and the part that checks the place had the same wrong rule, so neither complained. A third rule, written for another purpose, showed it.
- **A program starts programs.** The runtime asks `hostname` for a name. The kill landed there.
- **"Says nothing" can hide the most important run.** A run in which the executor used a forbidden device was thrown away, because it had left the schedule.
- **A correction needs a review as well.** The first correction refused correct runs.
- **`git archive` in a subfolder takes only that subfolder,** and ends without an error.

## Next

The owner decides about K3: schedules that nobody has tried, with predictions committed before any run.

## AI assistance

Claude Code wrote the harness and this record. Another AI agent reviewed it. The owner gave the access and decided to build it.
