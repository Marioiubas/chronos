---
title: "2026-12-29 — Predictions for the NeuralSurgeon campaign"
type: journal
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# 2026-12-29 — Predictions for the NeuralSurgeon campaign

## Done

- The harness runs `afa2700` too, in the draft [pull request 16](https://github.com/Marioiubas/NeuralSurgeon/pull/16). An AI agent reviewed it twice; sixteen findings, all answered ([review](../06-experiments/ai-review-neuralsurgeon-harness.md#the-harness-for-afa2700)).
- 477 runs of known scenarios at four commits, and all of them are as the models say ([EXP-0102](../06-experiments/EXP-0102-neuralsurgeon-kept-model.md)).
- N3: 59 scenarios that nobody has tried, 118 predictions, and two campaign files ([EXP-0103](../06-experiments/EXP-0103-neuralsurgeon-predictions.md)). None of the 59 has run on the real program.

## Learned

- **Two programs can share a mistake.** The rule about findings of a part is written in Rust and in Python. Both excused the same two cases too many, because one was written from the other. The real program and a reviewer showed it.
- **A clean result needs a second commit.** At `afa2700` nothing should fail. A blind check would say that too. So the same scenarios also run at the commit before the repairs, where 37 should fail.

## Next

N4, the runs, on the owner's word.

## AI assistance

Claude Code wrote the scenarios' rule, the predictions and the records. The reviews were made by other AI agents. No person has reviewed this.
