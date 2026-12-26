---
title: "2026-12-26 — A model of the repair of T19 to T21"
type: journal
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# 2026-12-26 — A model of the repair of T19 to T21

## Done

- The fourth Sandbox model, of `169912a` on the draft Sandbox pull request 33 ([EXP-0087](../06-experiments/EXP-0087-sandbox-row-on-model.md)). T19 to T21 are gone, and four million drawn schedules break nothing.
- An [AI review](../06-experiments/ai-review-sandbox-row-on-model.md) by a separate agent: stands with corrections, all made.
- Rust: 949 tests pass, 1 is ignored. The older models give the same bytes. The Java project did not change.

## Learned

- **A new check needs an attack, not only a control.** Each new check failed on the trace made to break it, and still two kinds of failure got past them. The reviewer changed the model instead of the trace, and that showed it.
- **Repeat what a reviewer reports.** The report said the command never ran in the moment before the launch. In 2 of 7 repeats it had begun.
- **A scenario can start to pass for no good reason.** One old race disappeared because of one more step.

## Next

The owner decides about merging Sandbox pull request 33. Then S2, the harness, which needs write access to Sandbox.

## AI assistance

Claude did this work and wrote this entry. The review was made by an AI agent too. No person has reviewed it.
