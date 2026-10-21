---
title: "EXP-0016 — CheckQuorum under message loss"
type: experiment
status: planned
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0016 — CheckQuorum under message loss

## Question and hypothesis

CheckQuorum ([ADR-0013](../05-decisions/0013-checkquorum.md)) makes a leader
step down when it hears no majority within 20 ticks. Under message loss, a
working leader can miss enough replies to do that although nothing failed. How
often does that happen? Does PreVote, which stopped all leader churn in
[EXP-0014](EXP-0014-prevote-loss.md), still keep one leader per run?

**A rough estimate**, made before registration. Assume independent loss `p` on
each message and about 2.5 heartbeat round trips per window. A peer then stays
silent for a whole window with probability about `(1 − (1 − p)²)^2.5`. The
leader needs 2 of its 4 peers, so a check fails when 3 or 4 of them are silent.
- At 300‰, a check fails about 2% of the time, roughly 18 windows per run, so
  about one run in four should have a step-down.
- At 100‰ and below, the estimate is well under one step-down per 30 runs.

Hypotheses, committed before any run:

- **H0 (control):** the rows of the two scripts without CheckQuorum equal the
  EXP-0014 dataset's rows exactly.
- **H1 (safety):** `violations` is 0 in all 600 runs.
- **H2 (no effect before the first leader):** in every paired run,
  `first_leader_tick` is identical with and without CheckQuorum (240 pairs).
  The quorum timer starts only when a node becomes leader.
- **H3 (no effect without loss):** at 0‰, every CheckQuorum row equals its twin
  without CheckQuorum in every column except `events`.
- **H4 (the cost with PreVote):**
  - with PreVote and CheckQuorum, `leader_terms` is 1 in every run at 0, 50,
    and 100‰;
  - at 300‰, at least one of the 30 runs has `leader_terms` ≥ 2, a leader that
    stepped down although nothing failed;
  - the 300‰ mean is at most 1.5.
- **H5 (without PreVote):** at 300‰, the mean `leader_terms` with CheckQuorum
  alone is at least the mean without it (3.93 in EXP-0014). Stepping down only
  adds elections. Per-seed pairs diverge after the first difference, so only
  the mean is predicted.

**Known before registration:**
- the EXP-0014 results, which are this experiment's control arms;
- the CheckQuorum unit and cluster tests, none of which use loss above 200‰.
  `RaftClusterTest`'s safety tests ran all four combinations at 150‰ and 200‰
  loss with crashes and partitions, and found no violation.

Counterexamples:
- H0: any differing control row.
- H1: any violation.
- H2: any differing `first_leader_tick`.
- H3: any difference outside `events` at 0‰.
- H4: a PreVote-and-CheckQuorum run with two or more leader terms at 100‰ or
  below, none at 300‰, or a 300‰ mean above 1.5.
- H5: a lower mean at 300‰.

## Method and controls

- Plan: [exp-0016.plan](data/exp-0016.plan). Four scenarios differ only in
  their headers' `prevote` and `checkquorum` fields:
  - [elections-only.script](data/elections-only.script) (EXP-0011's);
  - [elections-only-prevote.script](data/elections-only-prevote.script)
    (EXP-0014's);
  - [elections-only-checkquorum.script](data/elections-only-checkquorum.script);
  - [elections-only-prevote-checkquorum.script](data/elections-only-prevote-checkquorum.script).

  All four use five nodes, latency 2, timeouts [20, 40], heartbeat 8, no
  actions, and a horizon of t=400.
- Loss 0, 50, 100, 200, and 300‰ (jitter 0); seeds 1–30: 600 runs.
- Command:

  ```sh
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0016.plan docs/06-experiments/data
  ```

- Stop rule: one run of the plan at a clean revision.

## Reproducibility record

Not executed.

## Observations

Not executed.

## Analysis and limitations

Not executed. Known limits in advance:
- loss is independent per message, with no jitter;
- one cluster size and one timing configuration (window 20, heartbeat 8);
- `leader_terms` counts terms with a leader, so it cannot tell a step-down
  from a deposition;
- 30 seeds per group are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |

[EXP-0014](EXP-0014-prevote-loss.md) · [EXP-0015](EXP-0015-checkquorum-stale-leader.md) ·
[ADR-0013](../05-decisions/0013-checkquorum.md) · [Methodology](methodology.md)
