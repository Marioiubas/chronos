---
title: "EXP-0014 — PreVote under message loss"
type: experiment
status: planned
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0014 — PreVote under message loss

## Question and hypothesis

[EXP-0011](EXP-0011-loss-and-elections.md) found that lost heartbeats alone depose
working leaders: with no faults, the mean leader terms rose from 1 to 3.93 at
300‰ loss. Does PreVote's voter rule (no pre-vote while a leader was heard within
the minimum timeout) stop that churn, and what does its extra round trip cost?
Hypotheses, committed before any run:

- **H0 (control):** the rows of `script:elections-only.script` (PreVote off)
  equal the EXP-0011 dataset's rows exactly.
- **H1 (safety):** `violations` is 0 in all 300 runs.
- **H2 (a leader appears):** `first_leader_tick` is present in every run with
  PreVote, at every loss level.
- **H3 (cost):** at 0‰ the mean `first_leader_tick` with PreVote is at least
  4 ticks later than without (27.10): one extra round trip of two 2-tick
  messages.
- **H4 (less churn):**
  - at 300‰ the mean `leader_terms` with PreVote is at most 1.5 (3.93
    without);
  - at no loss level is the PreVote mean higher than the mean without
    PreVote.

**Known before registration:**
- the EXP-0011 results, which are this experiment's control arm;
- the default-seed golden master, where PreVote moved the first leader from
  t=27 to t=31 in another scenario. That motivated H3's 4 ticks.

Counterexamples: any differing control row (H0); any violation (H1); a run with
no leader (H2); a difference below 4 ticks (H3); a 300‰ mean above 1.5, or any
level where PreVote has more leader terms on average (H4).

## Method and controls

- Plan: [exp-0014.plan](data/exp-0014.plan). Two scenarios differ only in
  their header's `prevote` field:
  - [elections-only.script](data/elections-only.script) (EXP-0011's);
  - [elections-only-prevote.script](data/elections-only-prevote.script).

  Both use five nodes, latency 2, timeouts [20, 40], heartbeat 8, no actions,
  and a horizon of t=400.
- Loss 0, 50, 100, 200, and 300‰ (jitter 0); seeds 1–30: 300 runs.
- Command:

  ```sh
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0014.plan docs/06-experiments/data
  ```

- Stop rule: one run of the plan at a clean revision.

## Reproducibility record

Not executed.

## Observations

Not executed.

## Analysis and limitations

Not executed. Known limits in advance:
- loss is independent per message, with no jitter;
- one cluster size and one timing configuration;
- `converged` is a snapshot at the horizon (EXP-0011);
- 30 seeds per group are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |

[EXP-0011](EXP-0011-loss-and-elections.md) · [EXP-0013](EXP-0013-prevote-partition.md) ·
[ADR-0012](../05-decisions/0012-prevote.md) · [Methodology](methodology.md)
