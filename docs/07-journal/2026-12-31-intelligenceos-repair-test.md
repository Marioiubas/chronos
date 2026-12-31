---
title: "2026-12-31 — IntelligenceOS's repair tested on Linux"
type: journal
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# 2026-12-31 — IntelligenceOS's repair tested on Linux

## Done

- IntelligenceOS's repair of T1 to T10 tested at `763883e` ([EXP-0113](../06-experiments/EXP-0113-intelligenceos-repair-on-linux.md)). It holds for the faults as reported and leaves two gaps.
- A second request with four tests, outside this repository until the repair is merged.
- The next commit, `297a85b`, tested the same way: both gaps are closed, and a third place that IntelligenceOS found itself. Nothing is left open.
- No code of Chronos changed.

## Learned

- **Tests written for a fault do not prove its repair complete.** Both gaps came from asking what the new code does in cases that my tests had left out.
- **A real failure can show what a simulated one hides.** Trials with the real cause are worth their trouble.

## Next

The owner decides about the merge. After it, the findings go into ADR-0076, and W1 can start.

## AI assistance

Claude Code ran the tests and wrote this record. Another agent wrote the repair. No third one has reviewed it.
