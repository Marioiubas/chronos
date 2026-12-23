---
title: "2026-12-23 — A control for every check"
type: journal
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# 2026-12-23 — A control for every check

## Done

- The owner accepted [ADR-0066](../05-decisions/0066-shared-reliability-infrastructure.md) with its four recommended answers.
- P1: a negative control for each of the 85 places that report a violation
  ([EXP-0070](../06-experiments/EXP-0070-negative-controls.md)). Before, 28 could go silent without a library
  test noticing. Now none can.

## Found

- `i7` forgets cancels at a coordinator restart. A job restored as cancelled and assigned again is not reported.
  No recorded output depends on it, and the real harnesses do not share the gap.
- It was found while writing the control, by asking what else would break the rule. Silencing alone would
  not have shown it.

## Checks

- Rust: 837 passed, 1 ignored (the sweep that is always run by hand); clippy with warnings denied; format.
- Java: `verify` passed, on unchanged Java code.

## Next

The owner approved correcting `i7` in a new model version. Built as `computemesh-1.3.0+m2`
([ADR-0067](../05-decisions/0067-i7-across-restarts.md)): EXP-0069's 460 runs give the same verdicts. P2 is next.

## Student explain-back

Not assessed.

## AI assistance

Written by Claude Code. The student should be able to explain the difference between a check that
passes and a check that is known to be able to fail.
