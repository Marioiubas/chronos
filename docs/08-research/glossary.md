---
title: "Working glossary"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Working glossary

| Term | Meaning in Chronos |
|---|---|
| Logical tick | Unit of simulated time; no physical duration in v0.1 |
| Discrete event | Action scheduled at a logical time with deterministic tie order |
| Insertion sequence | Monotonic scheduler-local tie breaker |
| Determinism | Same ordered inputs and deterministic behavior yield the same trace |
| Seed | Initial RNG input; insufficient alone without generator/code/draw order |
| Scenario | Initial state, configuration, commands, faults, randomness, and stop rule |
| Trace | Ordered observations; console demo output is a small trace, not persisted replay |
| Replay | Reconstructing a run from recorded deterministic inputs; future work |
| Time travel | Restoring an earlier state or reconstructing it; future work beyond basic replay |
| Term | Raft's logical election epoch, distinct from simulation time |
| Quorum | Majority of fixed cluster membership in the initial Raft model |
| Safety | Something invalid never happens under the model |
| Liveness | Useful progress eventually occurs under explicitly stated assumptions |
| Partition | Loss of selected directed communication paths |
| Durable state | State retained by the modeled crash/recovery boundary |

[Engine contract](../02-architecture/deterministic-engine.md) ·
[System model](../04-distributed-systems/system-model.md)
