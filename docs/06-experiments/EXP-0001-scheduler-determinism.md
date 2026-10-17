---
title: "EXP-0001 — Scheduler trace repeatability"
type: experiment
status: planned
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# EXP-0001 — Scheduler trace repeatability

## Question and hypothesis

For fixed insertion order and deterministic callbacks, does the scheduler produce
identical traces, ordering by time then insertion sequence? The expected console
trace is tick 2, then two tick-10 events in insertion order.

## Method and controls

Fixed workload: enqueue `first-at-ten` at tick 10, `earlier` at tick 2, then
`second-at-ten` at tick 10. Run the headless application twice and compare both
outputs and the predefined expected trace. Independently run the JUnit repeat-scenario
test with nested same-tick scheduling. Any trace difference or unexpected order is
a counterexample. No RNG/seed is applicable in v0.1. Budget: 100 events for the demo.

## Reproducibility record

Source revision, hosted environment, run URL, commands, and outcome will be recorded
in [verification](../01-project/verification.md) after execution. Current local Java
prerequisite failed; tests and demo have not been executed locally.

## Observations

Not executed yet. Expected output is a prediction, not measured evidence.

## Analysis and limits

This checks a tiny deterministic workload and repeat-scenario regression. It is
not a statistical experiment, persisted replay test, Raft proof, or performance
benchmark. Arbitrary nondeterministic callbacks remain outside the guarantee.

[Engine contract](../02-architecture/deterministic-engine.md) ·
[Methodology](methodology.md)
