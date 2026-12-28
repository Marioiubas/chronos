---
title: "2026-12-28 — A model of NeuralSurgeon's repaired main"
type: journal
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# 2026-12-28 — A model of NeuralSurgeon's repaired main

## Done

- A third model, `neuralsurgeon-run-1c74c4f` ([EXP-0099](../06-experiments/EXP-0099-neuralsurgeon-settled-model.md)), with an [AI review](../06-experiments/ai-review-neuralsurgeon-settled-model.md) and its answers.
- [EXP-0098](../06-experiments/EXP-0098-neuralsurgeon-findings-file-linux.md#correction) corrected.
- A [sixth request](../06-experiments/neuralsurgeon-sixth-request.md), T17 to T19.

## Learned

- **The model found a mistake in my trial.** The two did not agree about runs with a heartbeat. The trial was wrong: its script wrote `meta.json` where it should have written the heartbeat. I had already told the owner the wrong sentence.
- **A million random schedules can miss what one systematic search finds.** None of them had the kill in the right place. A kill at each step found three places at once.
- **A model can only show what it can say.** It had three ways to leave a loop, and the fault was in the fourth and fifth. The reviewer found them by reading the source and asking what the program can see.
- **An excuse in a check must be narrow.** After the warning about the learning rate, the check looked at nothing any more.
- **Try a suggestion on the other side's own tests.** My first idea for T18 broke two of them, which want silence for loops that step once per epoch.

## Next

N2, on the owner's word.

## AI assistance

Claude Code wrote the model, the trials and the records. Another agent made the review, and another session wrote NeuralSurgeon's repair.
