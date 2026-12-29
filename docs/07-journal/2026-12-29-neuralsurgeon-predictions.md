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
- N3: 59 scenarios that nobody has tried, 118 predictions, and two campaign files. An AI agent reviewed them: ten predictions were wrong ([AI review](../06-experiments/ai-review-neuralsurgeon-predictions.md)).
- The corrected version: 163 scenarios, 222 predictions, 2,220 runs planned ([EXP-0103](../06-experiments/EXP-0103-neuralsurgeon-predictions.md)). None has run on the real program.
- In `chronos-campaign/2` a check that has gone silent is a gap ([ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md#added-2026-12-29-a-silent-check)).

## Learned

- **Two programs can share a mistake.** The rule about findings of a part is written in Rust and in Python. Both excused the same two cases too many, because one was written from the other. The real program and a reviewer showed it.
- **A clean result needs a second commit.** At `afa2700` nothing should fail. A blind check would say that too. So the same scenarios also run at the commit before the repairs, where 32 of 59 should fail.
- **A pass and a silence looked the same.** 590 observations in which no check had anything to judge agreed with the predictions. Only somebody who tried it saw that.
- **A model that is published with an error can still be used,** if a rule keeps the scenarios away from the error, and the record says so.
- **A fault in the right place can still test nothing.** In 12 of 19 pauses nobody else worked on the paused run. All predictions were right, and that is why nobody noticed.
- **Scenarios for two versions cannot test what only one of them has.** The repaired steps needed scenarios of their own.

## Next

N4, the runs, on the owner's word.

## AI assistance

Claude Code wrote the scenarios' rule, the predictions and the records. The reviews were made by other AI agents. No person has reviewed this.
