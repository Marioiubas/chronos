---
title: "Scientific experiment methodology"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Scientific experiment methodology

## Record before executing

State the question, falsifiable hypothesis, model assumptions, independent variable,
dependent metric, fixed controls, seed list, stop rule, and rejection criteria.
Separate semantic simulated ticks from wall-clock benchmark time. Describe the
baseline and what would disprove the expected behavior.

## Reproducibility envelope

Record source commit, working-tree state, JDK vendor/version, OS/architecture, full scenario
configuration, node ordering, algorithm stage, RNG identity and seeds if applicable,
event-schema version, command, and raw artifact path. A single seed without the
revision/configuration does not define a replayable experiment.

## Execute and report

Preserve failures and unexpected observations. Distinguish input parameters from
measured outcomes. For future stochastic experiments, predeclare repetitions and
seed sets; report dispersion and unsuccessful/no-election runs rather than dropping
them. Do not draw statistical conclusions from the three-line v0.1 demo.

A repeated trace can establish identity for the tested runs. An invariant monitor can
find a counterexample. Neither proves the implementation correct for all executions.

Large raw runs stay under ignored `experiments/runs/` unless deliberately curated.
Small verified fixtures or result summaries can be committed under docs, with
checksums and commands. Do not commit credentials or machine-identifying paths.

Use statuses `planned`, `blocked`, `executed`, or `verified` with a precise claim.
Keep an append-only run table when repeating an experiment after code changes.

[Experiment register](index.md) · [Testing strategy](../02-architecture/testing-strategy.md)
