---
title: "2026-12-22 — A baseline before the merge"
type: journal
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# 2026-12-22 — A baseline before the merge

## Done

- The owner accepted [ADR-0063](../05-decisions/0063-one-computemesh-services-model.md).
- U1: `rust/tests/baseline.rs`, its 710 rows and 35 probe scenarios
  ([EXP-0065](../06-experiments/EXP-0065-baseline-before-the-merge.md)). No model code
  changed.

## Learned

- A check that passes says little until something has been broken on purpose. Two of the
  first ten breaks went unnoticed, and closing that gap found a real difference between
  the two models.

## Next

U2: merge the two lines and build the rule table.

## AI assistance

Written by Claude Code. The student should be able to explain why the baseline is taken
before the merge, and why a failing row must not be re-recorded.
