---
title: "EXP-0014 — PreVote under message loss"
type: experiment
status: verified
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

- 2026-10-21, Claude Code cloud session, Linux 6.18 x86_64, Eclipse Temurin
  25.0.4.1+1.
- Clean revision `3053ad2` (source digest `0f02e610…a611`); JAR SHA-256
  `f90343c6…33d0`, built by `verify` (194 tests) at that revision.
- Datasets, each starting with its provenance line:
  - [exp-0014-runs.csv](data/exp-0014-runs.csv) (300 rows, SHA-256 `7aa96960…4300`);
  - [exp-0014-summary.csv](data/exp-0014-summary.csv) (10 groups, `48ab17a2…1f21`).
- The plan also ran at `75e61f2`, in EXP-0013's aborted attempt. Its 300 rows
  are byte-identical to these: the scenario change between the two revisions
  does not touch lab scripts.

## Observations

Means over 30 seeds, with minimum–maximum:

| Loss | PreVote | First leader tick | `leader_terms` | `final_term` | Converged | Dropped |
|---|---|---|---|---|---|---|
| 0‰ | off | 27.10 (24–38) | 1.00 (1–1) | 1.00 (1–1) | 30/30 | 0 |
| 0‰ | on | 31.10 (28–42) | 1.00 (1–1) | 1.00 (1–1) | 30/30 | 0 |
| 50‰ | off | 28.00 (24–55) | 1.03 (1–2) | 1.07 (1–2) | 30/30 | 18.80 |
| 50‰ | on | 32.00 (28–58) | 1.00 (1–1) | 1.03 (1–2) | 30/30 | 19.47 |
| 100‰ | off | 29.50 (24–55) | 1.37 (1–3) | 1.50 (1–3) | 30/30 | 36.53 |
| 100‰ | on | 37.47 (28–142) | 1.00 (1–1) | 1.23 (1–5) | 30/30 | 38.33 |
| 200‰ | off | 35.90 (24–89) | 2.50 (1–4) | 3.33 (1–7) | 26/30 | 71.87 |
| 200‰ | on | 39.17 (28–83) | 1.00 (1–1) | 1.23 (1–3) | 30/30 | 75.37 |
| 300‰ | off | 49.23 (24–127) | 3.93 (1–7) | 6.80 (2–12) | 22/30 | 104.07 |
| 300‰ | on | 52.70 (28–151) | **1.00 (1–1)** | 1.67 (1–5) | **30/30** | 114.53 |

- The PreVote-off rows (150) are byte-identical to the EXP-0011 dataset.
- 0 violations in all 300 runs, and a leader in every run.
- **At 0‰, PreVote's first leader came exactly 4 ticks later in every one of
  the 30 seeds.**
- With loss, individual seeds differ both ways. Examples at 300‰:
  - seed 27: 24 without PreVote, 151 with it;
  - seed 29: 115 without PreVote, 31 with it.

## Analysis and limitations

- **H0 supported:** 150 of 150 control rows identical.
- **H1 supported:** no violation in 300 runs.
- **H2 supported:** a leader in every PreVote run, at every loss level.
- **H3 supported:** 31.10 against 27.10, a difference of 4.00 ticks. It is
  exactly 4 in every seed: one extra round trip of two 2-tick messages before
  every first election.
- **H4 supported, more strongly than predicted:** with PreVote, `leader_terms`
  was 1 in all 150 runs. Once elected, no leader was ever deposed, even at 300‰
  loss (3.93 on average without PreVote).
  - **Mechanism:** a follower that misses heartbeats does time out, but its
    pre-vote needs two more grants. Those come only from members that have also
    not heard from the leader for the minimum timeout, which at these loss
    rates is rare. Its pre-vote messages are lost at the same rate, too.
- **Side effects observed:**
  - Every PreVote run converged at the horizon (30/30 at every level, against
    26 and 22 without at 200‰ and 300‰). EXP-0011 traced non-convergence to
    elections in the last 25 ticks, and with PreVote there were none.
  - Final terms above 1 with PreVote come from first elections that needed
    several rounds; the term rises only when a pre-vote passes.
- **Cost under loss:** the mean first leader moved by 3.3–8.0 ticks, and the
  tails grew (maxima 142 and 151 at 100‰ and 300‰). That supports the ADR's
  warning that pre-votes, which neither bind nor reset timers, can let several
  pre-candidates pass together and split the real vote.
- **Limits:**
  - Loss is independent per message, with no jitter, crash, or partition.
  - One cluster size and one timing configuration.
  - `converged` is a snapshot at the horizon.
  - 30 seeds per group are evidence, not proof.
  - Leader stability here also depends on the minimum timeout (20) being well
    above the heartbeat (8). Other ratios were not tested.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |
| 2026-10-21 | `75e61f2` | Ran in EXP-0013's aborted attempt; the dataset was set aside and not committed (same rows as below) |
| 2026-10-21 | `3053ad2` | 300 runs: H0–H4 supported. With PreVote, `leader_terms` was 1 in all 150 runs; first leader +4 ticks in every seed at 0‰ |

[EXP-0011](EXP-0011-loss-and-elections.md) · [EXP-0013](EXP-0013-prevote-partition.md) ·
[ADR-0012](../05-decisions/0012-prevote.md) · [Methodology](methodology.md)
