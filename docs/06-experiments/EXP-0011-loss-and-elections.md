---
title: "EXP-0011 — Message loss and Raft elections"
type: experiment
status: planned
created: 2026-10-20
updated: 2026-10-20
tags: [chronos]
---

# EXP-0011 — Message loss and Raft elections

## Question and hypothesis

How does seeded message loss change Raft elections in a five-node cluster with
no crashes and no partitions? Hypotheses, fixed and committed before any run:

- **H1 (safety):** `violations` is 0 in every run, at every loss level.
- **H2 (a leader appears):** every run observes a leader before the horizon
  (`first_leader_tick` present), at every loss level up to 300‰.
- **H3 (slower first election):** the mean `first_leader_tick` at 300‰ is
  greater than at 0‰.
- **H4 (loss causes churn):** without loss, every run has exactly one leader
  term (`leader_terms` = 1), because heartbeats (every 8 ticks) arrive before
  any election timeout (at least 20). The mean `leader_terms` at 300‰ is
  greater than 1: lost heartbeats make followers time out and depose a
  working leader.

Counterexamples: any violation (H1); any run with no leader (H2); a mean
`first_leader_tick` at 300‰ that is not greater than at 0‰ (H3); any run at 0‰
with `leader_terms` other than 1, or a mean at 300‰ of 1 (H4).

## Method and controls

- Scenario `script:elections-only.script`
  ([script](data/elections-only.script)): five nodes, full mesh, latency 2,
  election timeout [20, 40], heartbeat 8, no actions, horizon t=400.
- Independent variable: loss 0, 50, 100, 200, 300‰ (jitter 0).
- Seeds 1–30 for every level: 150 runs. Each run is a fresh cluster; the seed
  drives both the election timeouts and the loss decisions (separate SplitMix64
  keyed streams, ADR-0007).
- Dependent metrics: `first_leader_tick`, `leader_terms`, `final_term`,
  `violations`; also reported: `dropped`, `converged`.
- Plan: [exp-0011.plan](data/exp-0011.plan). Command:

  ```sh
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0011.plan docs/06-experiments/data
  ```

- Stop rule: one run of the whole plan at a clean revision; no seeds are
  added or removed after seeing results.

## Reproducibility record

Not executed.

## Observations

Not executed.

## Analysis and limitations

Not executed. Known limits in advance: ticks are not seconds; one cluster size,
one timing configuration, and one horizon; loss is independent per message,
not bursty; 30 seeds per level are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-20 | — | Planned; hypotheses committed before the first run |

[Methodology](methodology.md) · [ADR-0011](../05-decisions/0011-experiment-runner.md) ·
[EXP-0008](EXP-0008-raft-elections.md)
