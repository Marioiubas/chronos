---
title: "2026-12-26 — A revocation is told of once"
type: journal
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# 2026-12-26 — A revocation is told of once

## Done

- The fifth Sandbox model, of its `main` at `5cf2305` ([EXP-0092](../06-experiments/EXP-0092-sandbox-once-model.md)). An attempt that comes in as a revocation runs out is no longer ended for it. Nothing else was found.
- 60 runs of the real program, on that commit and on the one before the change. All agree with the predictions.
- An [AI review](../06-experiments/ai-review-sandbox-once-model.md) by a separate agent, and its corrections.
- Rust: 972 tests pass, 2 are ignored. The older models give the same bytes. The Java project did not change.

## Learned

- **Two lines of source are two steps** if anything outside the lock can come between them.
- **A check has to know what the daemon can know.** Judged from the row on, a correct daemon looked guilty for one step.
- **Look whether a mutation was really made.** One round of mutation tests found nothing because the changed files had never been copied. Its results were thrown away.

## Next

On the owner's word: the next campaign of Phase 3.

## AI assistance

Claude did this work and wrote this entry. The review was made by an AI agent too. No person has reviewed it.
