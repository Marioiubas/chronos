---
title: "2026-12-28 — NeuralSurgeon's T17 to T19, tested"
type: journal
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# 2026-12-28 — NeuralSurgeon's T17 to T19, tested

## Done

- `afa2700` tested on Linux ([EXP-0101](../06-experiments/EXP-0101-neuralsurgeon-last-steps-linux.md)). All three repairs hold.
- A model of that commit ([EXP-0102](../06-experiments/EXP-0102-neuralsurgeon-kept-model.md)), reviewed by an AI agent and corrected. It found T20.
- Campaign files and the regression corpus take commits with 64 digits, as second versions of their formats ([ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md)).

## Learned

- **A repair can be complete and still leave a moment.** Without a heartbeat an analysis cannot know that a run is still there. NeuralSurgeon wrote down that moment instead of hiding it, and every order that still goes wrong is within it.
- **`exit 0` and "no problems" are two answers.** The command now says that it saw only a part, but its exit status says nothing of that.

- **A check can excuse the fault it was written for.** The first version forgot the last heartbeat when a run took it away, and so found nothing wrong with T17.
- **"Every order that still goes wrong" was about the orders that were tried.** They began after the last step. T20 begins before the end of the run.

## Next

N3: scenarios that nobody has tried, with predictions committed before any run.

## AI assistance

Claude Code made the trials and the records. Another session wrote the repair.
