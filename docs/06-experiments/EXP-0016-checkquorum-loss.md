---
title: "EXP-0016 — CheckQuorum under message loss"
type: experiment
status: verified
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

- 2026-10-21, Claude Code cloud session, Linux 6.18 x86_64, Eclipse Temurin
  25.0.4.1+1.
- **The run:** the same clean revision and JAR as EXP-0015: `1b2c29b`, JAR
  SHA-256 `90156d90…fd03`.
- Datasets, each starting with its provenance line:
  - [exp-0016-runs.csv](data/exp-0016-runs.csv) (600 rows, SHA-256 `3a5b6375…205ced8f`);
  - [exp-0016-summary.csv](data/exp-0016-summary.csv) (20 groups, `8d5fd291…117df7a1`).
- **Charts** are not committed; `report` draws them (ADR-0011). Draw them at
  `f026b65` or later, where the tables are byte-identical below the provenance
  line.
  - **Why that revision:** at `1b2c29b`, the 20-bar charts cut every label to
    `script: electi…`, so the arms could not be told apart. `f026b65` widens
    charts beyond ten bars and changes no simulation code.

## Observations

Mean `leader_terms` over 30 seeds; "≥ 2" counts PreVote-and-CheckQuorum runs in
which a leader gave way.

| Loss | Plain | PreVote | CheckQuorum | PreVote + CheckQuorum | ≥ 2 |
|---|---|---|---|---|---|
| 0‰ | 1.00 | 1.00 | 1.00 | 1.00 | 0/30 |
| 50‰ | 1.03 | 1.00 | 1.03 | 1.00 | 0/30 |
| 100‰ | 1.37 | 1.00 | 1.37 | 1.00 | 0/30 |
| 200‰ | 2.50 | 1.00 | 2.57 | **1.07** | 2/30 |
| 300‰ | 3.93 | 1.00 | 4.23 | **1.40** | 12/30 |

- **Paired runs that differ outside `events`**, with CheckQuorum against its
  twin:
  - 0, 50, and 100‰: none in either arm, so not one leader stepped down;
  - 200‰: 2 pairs in each arm;
  - 300‰: 9 pairs without PreVote and 12 with it.
- **Final terms at 300‰:**
  - plain 6.80, CheckQuorum alone 6.97;
  - PreVote 1.67, PreVote and CheckQuorum 2.43.
- **Converged at the horizon, at 300‰:**
  - 22 of 30 runs without PreVote, in both arms;
  - 30 of 30 with PreVote alone, and 29 of 30 with PreVote and CheckQuorum.
- **Pairs at 300‰ without PreVote:** CheckQuorum gave more leader terms in 5
  pairs and fewer in 2. Runs diverge after their first difference, so a pair
  can go either way.

## Analysis and limitations

- **H0 supported:** 300 of 300 control rows equal EXP-0014's.
- **H1 supported:** no violation in 600 runs.
- **H2 supported:** `first_leader_tick` is identical in all 300 pairs.
- **H3 supported:** at 0‰, the 60 CheckQuorum rows equal their twins except for
  `events`.
- **H4 supported:**
  - with PreVote and CheckQuorum, one leader term in all 90 runs at 0–100‰;
  - at 300‰, 12 of 30 runs had a leader step down, with a mean of 1.40
    (≤ 1.5).
- **H5 supported:** 4.23 against 3.93 at 300‰.
- **The estimate was too low.** It predicted about one run in four at 300‰,
  and 12 of 30 (40%) were observed. At 200‰ it predicted about 2%, and 2 of 30
  (7%) were observed.
  - **Why:** a 20-tick window holds about two complete round trips, not 2.5. A
    heartbeat sent late in a window is answered after the check, as the
    EXP-0015 seed-1 trace shows.
- **What this means:**
  - CheckQuorum is free up to 100‰ in this configuration, and costly at 200‰
    and above;
  - with PreVote, it reintroduces some of the churn PreVote had removed
    (EXP-0014: 1.00 at every level). Every extra term is a leader giving way,
    not a node forcing an election.
  - The trade is between a stale leader that silently swallows commands
    (EXP-0015) and an occasional unnecessary election under heavy loss.
- **Limits:**
  - loss is independent per message, with no jitter;
  - one cluster size and one timing configuration (window 20, heartbeat 8). A
    longer window, or more heartbeats per window, would lower the cost; plans
    cannot vary timing yet;
  - `leader_terms` counts terms with a leader, so it cannot tell a step-down
    from a deposition. The paired comparison does that here;
  - 30 seeds per group are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |
| 2026-10-21 | `1b2c29b` | 600 runs: H0–H5 supported. No step-down at 0–100‰; with PreVote and CheckQuorum, 2/30 runs at 200‰ and 12/30 at 300‰ had a leader give way |

[EXP-0014](EXP-0014-prevote-loss.md) · [EXP-0015](EXP-0015-checkquorum-stale-leader.md) ·
[ADR-0013](../05-decisions/0013-checkquorum.md) · [Methodology](methodology.md)
