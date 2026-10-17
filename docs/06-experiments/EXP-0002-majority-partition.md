---
title: "EXP-0002 — Majority partition and commit safety"
type: experiment
status: planned
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# EXP-0002 — Majority partition and commit safety

## Question and hypothesis

Under a five-member fixed-membership Raft model, a two-node minority cannot newly
commit commands without majority replication. A connected majority may progress
under the stated eventual-delivery/timer assumptions.

## Prerequisites

v0.4 replication, modeled durable state, directed link faults, client commands,
commit/apply observations, and invariant monitors. None exists in v0.1.

## Planned method

Start five nodes; wait for a leader under a fixed recorded seed/configuration.
Partition into sets of three and two, explicitly controlling both directions.
Submit distinguishable commands on both sides, heal the partition, and inspect
terms, replicated logs, commit indexes, and applied commands. Repeat with the old
leader on each side. Predeclare a finite event budget and simulated-time horizon.

Independent variables: partition membership and fault timing. Controls: cluster
membership, command schedule, latency model, seeds, protocol revision. Metrics:
commit/apply observations by side, safety violations, convergence, and no-progress runs.
Reject the hypothesis if a fresh minority-only entry becomes committed without the
required majority or if different commands are applied at one index.

## Observations

Not executed. No results, timings, charts, or success claim.

## Limitations

This is a virtual crash-fault model, not a real network deployment. Election-only
code cannot run this experiment. A different-term leader in each partition does
not alone violate election safety.

[Raft roadmap](../04-distributed-systems/raft-roadmap.md) ·
[Invariants](../04-distributed-systems/raft-invariants.md)
