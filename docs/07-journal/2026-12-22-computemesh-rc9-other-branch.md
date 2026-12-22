---
title: "2026-12-22 — The rc.9 campaign goes to a branch of its own"
type: journal
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# 2026-12-22 — The rc.9 campaign goes to a branch of its own

## Decision

G2 of [ADR-0059](../05-decisions/0059-computemesh-1.3.0-rc.9-campaign.md) stopped because
the two lines each have their own services model. The owner chose "Branch from other
line". The rc.9 work is on `claude/computemesh-1.3.0-rc.9-campaign`, and this branch
stays the rc.3 record.

## Done

- On that branch: ADR-0062 (the model), EXP-0063 (the Linux campaign), and their journal
  entry with the commands.
- In ComputeMesh: draft PR Marioiubas/computemesh#32 (the harness), and #17's description
  updated as ADR-0059 §8 asks.
- Here: documentation only. No code or prediction changed, so no Rust or Java test was
  run for this entry; `check-docs` passed.

## Still open

The macOS runs, an independent review, an ADR to unify the two models, and the Windows
concern (EXP-0061).

## AI assistance

Written by Claude Code. The student should be able to explain why two models of the same
system cannot simply be merged when each has recorded predictions.
