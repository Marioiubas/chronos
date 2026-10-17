---
title: "EXP-0001 — Scheduler trace repeatability"
type: experiment
status: verified
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# EXP-0001 — Scheduler trace repeatability

This record describes the original, now-superseded toolchain. Current pure-Java
verification is recorded in [EXP-0003](EXP-0003-jdk-only-foundation.md).

## Question and hypothesis

For fixed insertion order and deterministic callbacks, does the scheduler produce
identical traces, ordering by time then insertion sequence? The expected console
trace is tick 2, then two tick-10 events in insertion order.

## Method and controls

Fixed workload: enqueue `first-at-ten` at tick 10, `earlier` at tick 2, then
`second-at-ten` at tick 10. Run the headless application twice; compare both outputs
and the predefined expected trace. Independently run the JUnit repeat-scenario test
with nested same-tick scheduling. Any trace difference or unexpected order is a
counterexample. No RNG/seed applies in v0.1. Demo event budget: 100.

## Reproducibility record

Execution date: 2026-10-17. Source revision `aeb94730c44bc9d8b99fb0a45f4ab806eda47178`, clean committed checkout.
Environment: Ubuntu 24.04.5 x64, Temurin 25.0.4+1, Gradle 9.1.0, JUnit 5.13.4.
[Hosted run and logs](https://github.com/Marioiubas/chronos/actions/runs/39067839236); commands and exact trace in
[verification](../01-project/verification.md). Expected fixture and comparison
commands are in the [workflow](../../.github/workflows/ci.yml).

## Observations

Both headless executions matched byte for byte and matched the expected three-line
trace: tick 2 `earlier`, tick 10 `first-at-ten`, tick 10 `second-at-ten`.
The nested deterministic-scenario test passed. All 13 foundation tests passed.
Local Java execution did not succeed; these observations came from hosted CI.

## Analysis and limits

The tested runs support trace repeatability and expected ordering for this small
workload. They are not a statistical study, persisted replay test, Raft proof, or
performance benchmark. Arbitrary nondeterministic callbacks are outside the guarantee.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-17 | `aeb9473` | Hosted expected-trace and repeated-trace comparisons passed |

[Engine contract](../02-architecture/deterministic-engine.md) ·
[Methodology](methodology.md)
