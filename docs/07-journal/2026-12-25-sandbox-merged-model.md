---
title: "2026-12-25 — A model of Sandbox's merged version"
type: journal
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# 2026-12-25 — A model of Sandbox's merged version

## Done

- The third model for [ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md), of Sandbox's `main` at `4ede5de`: seven new checks, 29 scenarios of its own, a wider search.
- An [AI review](../06-experiments/ai-review-sandbox-merged-model.md) by an agent that wrote neither side, and an answer to each finding.
- Three new faults, T19 to T21, all shown on the real program ([EXP-0085](../06-experiments/EXP-0085-sandbox-merged-model.md)). They are private.
- One [request](../06-experiments/sandbox-authority-eighth-request.md) for the Sandbox session.

## Learned

- **"Not seen" is not "impossible".** I tried T19, did not see it, changed the model to forbid it, and told the owner that it never happens. My client greeted its server first, and that hides the fault. Before a trial counts against
  a suspicion, it has to be shown that it could have confirmed it.
- **A model that is wrong in the order of steps finds nothing, quietly.** The search ran 4.5 million schedules without a failure because the model announced a revocation too early.
- **Then it paid off.** With the right order the search found a revocation that stops an attempt requested after it had run out. Nobody had thought of that. The real program did it on the first trial that delayed the right file.
- A known fault hides others. The search now runs each schedule twice, with and without the proposed repairs.

## Checks

`cargo test --release`, clippy, fmt, `corpus-check`, 400 unchanged runs of the older models, four million drawn schedules, `java tools/Chronos.java verify`. Linux container, Rust 1.97.0, JDK 25.

## Next

The owner decides about T19 to T21. S2, the harness in Sandbox, comes after that.

## AI assistance

Claude did this work and wrote this entry; another AI agent did the review. No person has reviewed it.
