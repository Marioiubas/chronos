---
title: "2026-12-22 — A proposal for one ComputeMesh services model"
type: journal
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# 2026-12-22 — A proposal for one ComputeMesh services model

## Done

- Compared the two services models by running both builds on the same scenarios
  ([EXP-0064](../06-experiments/EXP-0064-two-services-models-compared.md)).
- Drafted [ADR-0063](../05-decisions/0063-one-computemesh-services-model.md),
  **proposed, not accepted**. No code changed, so no Rust or Java test was run;
  `check-docs` passed.

## Learned

- The two models agree in all 14 service scenarios both can express, apart from what
  `restarts` counts.
- Two checks nearly misled: two identical error messages looked like identical
  traces, and a file order looked like changed verdicts. In both cases a control
  showed the mistake.

## AI assistance

Written by Claude Code. The student should be able to explain why a scenario file's
description cannot be edited once a prediction records the file's hash.
