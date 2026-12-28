---
title: "2026-12-28 — NeuralSurgeon's T15 and T16, tested"
type: journal
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# 2026-12-28 — NeuralSurgeon's T15 and T16, tested

## Done

- `1c74c4f` tested on Linux ([EXP-0098](../06-experiments/EXP-0098-neuralsurgeon-findings-file-linux.md)). Both repairs hold.

## Learned

- **Try every order instead of waiting for a rare one.** Two real processes met the gap in 9 of 379 runs. A gate before each look and each change let every order be tried in a few minutes, and it says exactly which one fails.
- **The first version of that search was blind.** The run had written its last steps before the search began, so the analysis never saw only a part, and all orders looked right. Running it on the older commit, where the fault is known, showed whether it can see anything.
- **My suggestion was too simple.** A killed run says `running` too, and its findings must still be saved. NeuralSurgeon's session saw that.

## Next

A model of the repaired commit.

## AI assistance

Claude Code made the trials and the records. Another session wrote the repair.
