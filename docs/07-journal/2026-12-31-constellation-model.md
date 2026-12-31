---
title: "2026-12-31 — A model of Constellation's executor"
type: journal
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# 2026-12-31 — A model of Constellation's executor

## Done

- K1 of [ADR-0075](../05-decisions/0075-constellation-executor-campaign.md): a model of Constellation's executor and of its task's files at two commits, ten checks, 19 scenarios ([EXP-0108](../06-experiments/EXP-0108-constellation-executor-model.md)).
- A comparison with the real executor, call by call: no difference.
- An [AI review](../06-experiments/ai-review-constellation-model.md), and the corrections it asked for.

## Learned

- **A model can be right and its checks wrong.** The reviewer found nothing in the model and ten errors in the checks and the reader. A check that is silent looks just like a check that passes.
- **Compare every call, not only the result.** Two executors can return the same value and use memory in another order. The gap T7 shows only in the calls.
- **A rule of the real program has a consequence nobody looked for.** T3, the ignored error of `free`, also lets a run use a device that it should leave alone.
- **A corrected check can be wrong too.** The rule for work that is done also counted a run that had not begun. Only the comparison with the real program showed it.
- **Several full builds at once need more memory than this machine has.** A small crate with only the new module takes seconds.

## Next

The owner decides about K2 and gives write access to Constellation for it.

## AI assistance

Claude Code wrote the model, its tests and this record. Another AI agent reviewed it. The owner decided to build it.
