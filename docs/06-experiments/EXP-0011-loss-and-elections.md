---
title: "EXP-0011 — Message loss and Raft elections"
type: experiment
status: verified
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

- 2026-10-20, Claude Code cloud session, Ubuntu 24.04.5 LTS, Linux 6.18 x86_64,
  Eclipse Temurin 25.0.4.1+1.
- Clean revision `1c19591` (the commit that pre-registered this record), source
  digest `f50b41ae…d044`; JAR SHA-256 `cd785872…ce75`, built by `verify`
  (176 tests) at that revision. The plan ran once, in about 0.7 s of wall time
  (not a benchmark).
- Datasets, each starting with its provenance line:
  [exp-0011-runs.csv](data/exp-0011-runs.csv) (150 rows, SHA-256 `2c07e88b…043c`)
  and [exp-0011-summary.csv](data/exp-0011-summary.csv) (5 groups, `62af166e…7d24`).
  `experiment` on the same plan reprints the same rows byte for byte.
- Charts: the `report` command above writes `exp-0011-first_leader_tick.png`,
  `exp-0011-leader_terms.png`, and `exp-0011-final_term.png` next to the data;
  they are regenerated, not committed.

## Observations

From the summary (30 runs per level; mean, with minimum–maximum):

| Loss | Dropped | `first_leader_tick` | `leader_terms` | `final_term` | `converged` | `violations` |
|---|---|---|---|---|---|---|
| 0‰ | 0 | 27.10 (24–38) | 1.00 (1–1) | 1.00 (1–1) | 30/30 | 0 |
| 50‰ | 18.80 | 28.00 (24–55) | 1.03 (1–2) | 1.07 (1–2) | 30/30 | 0 |
| 100‰ | 36.53 | 29.50 (24–55) | 1.37 (1–3) | 1.50 (1–3) | 30/30 | 0 |
| 200‰ | 71.87 | 35.90 (24–89) | 2.50 (1–4) | 3.33 (1–7) | 26/30 | 0 |
| 300‰ | 104.07 | 49.23 (24–127) | 3.93 (1–7) | 6.80 (2–12) | 22/30 | 0 |

- `first_leader_tick` was present in all 150 runs.
- **Unplanned observation: `converged` fell below 30/30 at 200‰ and 300‰.**
  - The 12 runs are seeds 11, 17, 27, 28 at 200‰ and seeds 2, 4, 6, 8, 9, 13, 15, 22
    at 300‰.
  - Each was replayed as a lab script with that seed and loss in its header
    (`script FILE`). In every one, some node became a candidate in the last 25
    ticks (t=375 to 399), so the horizon cut an election short.
  - Examples: a new leader whose no-op was committed but whose followers had not
    yet heard the new commit index (seed 28 at 200‰: n3 won term 2 at
    t=395, and its append to n5 was lost); candidates still campaigning at
    t=400 (seeds 2, 15, 22 at 300‰); and a stale term-7 leader that had not yet
    heard of term 8 (seed 9 at 300‰).
  - The converse does not hold: some converged runs also had a late candidacy,
    one as late as t=400. A candidacy changes a term, not a log.

## Analysis and limitations

- **H1 supported:** 0 violations in all 150 runs.
- **H2 supported:** a leader was observed before t=400 in all 150 runs.
- **H3 supported:** the mean `first_leader_tick` rose from 27.10 at 0‰ to 49.23 at
  300‰. It did not decrease at any step, but the means at 0–100‰ are close, and
  their ranges overlap widely. The minimum stays at 24 because, in some seeds,
  no vote message is lost before the first election succeeds.
- **H4 supported:** every 0‰ run had exactly one leader term, and the mean at
  300‰ was 3.93. Without crashes or partitions, lost heartbeats alone deposed
  working leaders.
- **Interpretation of `final_term` − `leader_terms`:** this gap counts terms in
  which no leader appeared. Lost vote requests and replies split or stall
  elections. At 300‰ the mean gap is 2.87 terms.
- **Interpretation of `converged`:** it is a snapshot at the horizon, so under
  heavy loss it mixes "still settling" with "diverged". The replays show only
  the first here; the monitors confirm that no committed entry was lost or
  contradicted. A time-series metric, or a quiet period before the horizon,
  would separate the two. Neither is part of v1.0.
- **Limits:**
  - Ticks are not seconds.
  - There is one cluster size, one timing configuration, and one horizon.
  - Loss is independent per message, not bursty, and there is no jitter.
  - The runs have no client commands, so only no-op entries are replicated.
  - 30 seeds per level are evidence, not proof.
  - The replay analysis of the 12 non-converged runs was manual: one script per
    run, reading each trace's end.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-20 | — | Planned; hypotheses committed before the first run |
| 2026-10-20 | `1c19591` | 150 runs: H1–H4 supported; 12 runs not converged at the horizon, each with an election in its last 25 ticks |

[Methodology](methodology.md) · [ADR-0011](../05-decisions/0011-experiment-runner.md) ·
[EXP-0008](EXP-0008-raft-elections.md)
