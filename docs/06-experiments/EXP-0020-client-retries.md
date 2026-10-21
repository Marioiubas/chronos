---
title: "EXP-0020 — Client retries with and without deduplication"
type: experiment
status: verified
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0020 — Client retries with and without deduplication

## Question and hypothesis

A client that never retries loses commands; one that retries naively can run a
command twice (Ongaro 2014, §6.3). Do per-client sessions
([ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md)) make
retries safe, also under message loss, and what do they cost?

**Scenario:** the `client` demo. Five servers and a client on n6 sending six
commands from t=40; the leader crashes one tick after a majority stores the
third command, before it learns so; the run ends at t=300. Four arms:
- at-most-once, at-least-once, and exactly-once, without PreVote and
  CheckQuorum;
- exactly-once with PreVote and CheckQuorum.

**Mechanisms, derived from the rules before registration.**
- **The third command always runs.** It is on a majority when the leader
  crashes. A candidate without it cannot win, because the two remaining
  servers that hold it refuse a less up-to-date log. So the new leader holds it
  and commits it under its no-op, without answering (only the leader that
  appended an entry answers).
- **So the client never hears about it,** times out, and retries. A retry that
  reaches the new leader is appended again. At-least-once gives it a new
  sequence number, so it runs a second time; exactly-once keeps the number, so
  the session ignores it; at-most-once never retries.
- **Loss adds more unanswered commands.** A lost answer leads to a retry of a
  command that already ran, with the same consequences.
- **The two retrying modes send the same messages.** They differ only in the
  sequence number written in a retry and in whether the state machine executes a
  repeat. Neither changes what any server sends or when, and no seeded draw
  depends on message contents. With no jitter, a refusal arrives 4 ticks after
  its request, long before the 20-tick timeout, so the clients' slightly
  different rules for stale refusals never come into play.

Hypotheses, committed before any run:

- **H0 (the designed case, without loss):** at 0‰, in every run:
  - at-least-once has exactly 1 duplicate execution (the third command);
  - exactly-once has 0, in both arms;
  - at-most-once has 0, and acknowledges fewer commands than it executed.
- **H1 (safety):** `violations` is 0 in all 480 runs, so no server ever executed
  a request twice in one incarnation.
- **H2 (exactly-once):** `client_duplicates` is 0 in every exactly-once run, in
  both arms, at every loss level.
- **H3 (at-least-once):** `client_duplicates` is at least 1 in every
  at-least-once run, and its mean at 300‰ is higher than at 0‰.
- **H4 (at-most-once):** `client_duplicates` is 0 in every at-most-once run, and
  `client_completed` is less than `client_executed` in every run: the third
  command ran but was never acknowledged.
- **H5 (deduplication costs no messages):** for every seed and loss level, the
  at-least-once and exactly-once runs (without PreVote and CheckQuorum) have
  equal `events`, `sent`, `delivered`, `dropped`, `client_requests`,
  `client_completed`, and `client_executed` (120 pairs). Only
  `client_duplicates` differs.

**Exploratory, with no prediction:**
- how many commands each mode completes and executes under loss by t=300;
- whether PreVote and CheckQuorum change exactly-once's completion under loss.

**Known before registration:**
- the unit tests, which ran all three modes at 0‰ with seeds 0–4 in the four
  configurations (one duplicate at-least-once, none exactly-once);
- the `client` fixtures of `verify` (default seed, 0‰);
- `experiment-clients.plan` in `verify`: at-least-once and exactly-once, seeds 1
  and 2, at 0 and 100‰. At-least-once had 1, 1, 1, and 2 duplicates;
  exactly-once had none; the request counts were equal pair by pair.

Counterexamples:
- H0: any 0‰ run that differs from its prediction.
- H1: any violation.
- H2: any exactly-once run with a duplicate.
- H3: an at-least-once run without a duplicate, or a 300‰ mean of 1.00 or less.
- H4: an at-most-once run with a duplicate, or with as many acknowledged
  commands as executed ones.
- H5: any pair that differs in one of the seven columns.

## Method and controls

- Plan: [exp-0020.plan](data/exp-0020.plan). Four arms, loss 0, 100, 200, and
  300‰ with no jitter, seeds 1–30: 480 runs, with `metrics clients`.
- Command:

  ```sh
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0020.plan docs/06-experiments/data
  ```

- Stop rule: one run of the plan at a clean revision.

## Reproducibility record

- 2026-10-21, Claude Code cloud session, Linux 6.18 x86_64, Eclipse Temurin
  25.0.4.1+1.
- **The run:** a clean worktree at `e0cc076` (the pre-registration commit), JAR
  SHA-256 `3e0418d7…745145`. The 480 runs took about a second.
- Datasets, each starting with its provenance line:
  - [exp-0020-runs.csv](data/exp-0020-runs.csv) (480 rows, SHA-256 `efd4a6c5…db4325b5`);
  - [exp-0020-summary.csv](data/exp-0020-summary.csv) (16 groups, `584867b1…4089aa62`).
- Charts of `client_duplicates`, `client_executed`, and `client_completed` are
  drawn by `report` and not committed (ADR-0011).
- **After the run,** to explain H3 and H4, the crash tick of every run was read
  from the `client` demo's summary line (`client MODE seed=S loss=L`, 360 runs of
  the three modes without options, same JAR). This was an analysis, not a second
  run of the plan.

## Observations

Means over 30 seeds (minimum–maximum):

| Arm | Loss | Duplicates | Executed | Acknowledged | Requests |
|---|---|---|---|---|---|
| at-most-once | 0‰ | 0.00 | 2.47 (2–4) | 1.47 (1–3) | 6.00 |
| at-most-once | 100‰ | 0.00 | 2.40 (1–4) | 1.60 (0–4) | 6.00 |
| at-most-once | 200‰ | 0.00 | 1.40 (0–4) | 0.80 (0–4) | 6.00 |
| at-most-once | 300‰ | 0.00 | 0.73 (0–4) | 0.40 (0–3) | 6.00 |
| at-least-once | 0‰ | **1.00 (1–1)** | 6.00 | 6.00 | 11.17 (9–18) |
| at-least-once | 100‰ | **1.53 (0–4)** | 6.00 | 6.00 | 15.03 (9–25) |
| at-least-once | 200‰ | **1.63 (0–6)** | 4.53 (1–6) | 4.20 (0–6) | 19.50 (11–26) |
| at-least-once | 300‰ | **0.80 (0–3)** | 2.47 (0–6) | 1.90 (0–6) | 19.43 (15–25) |
| exactly-once | 0‰ | **0.00** | 6.00 | 6.00 | 11.17 (9–18) |
| exactly-once | 100‰ | **0.00** | 6.00 | 6.00 | 15.03 (9–25) |
| exactly-once | 200‰ | **0.00** | 4.53 (1–6) | 4.20 (0–6) | 19.50 (11–26) |
| exactly-once | 300‰ | **0.00** | 2.47 (0–6) | 1.90 (0–6) | 19.43 (15–25) |
| exactly-once, PreVote + CheckQuorum | 0‰ | 0.00 | 6.00 | 6.00 | 11.03 (9–21) |
| exactly-once, PreVote + CheckQuorum | 100‰ | 0.00 | 5.83 (1–6) | 5.80 (0–6) | 15.33 (9–30) |
| exactly-once, PreVote + CheckQuorum | 200‰ | 0.00 | 4.90 (2–6) | 4.60 (1–6) | 18.80 (9–24) |
| exactly-once, PreVote + CheckQuorum | 300‰ | 0.00 | 2.60 (0–6) | 1.80 (0–5) | 19.37 (14–25) |

- **At-least-once ran 149 commands a second (or third) time** in 120 runs: in 30,
  29, 29, and 17 runs at 0, 100, 200, and 300‰, at most 6 times in one run.
- **Where the crash fell** (the analysis after the run), for at-least-once and
  exactly-once, which crash identically:
  - 0‰: before the t=150 deadline in all 30 runs;
  - 100‰: 29 before, 1 at t=151;
  - 200‰: 18 before, 10 at t=151, 2 with no crash (no leader at t=150);
  - 300‰: 10 before, 15 at t=151, 5 with no crash.

  At-most-once reached the deadline or had no crash more often: in 9, 17, and
  23 runs at 100, 200, and 300‰.

## Analysis and limitations

- **H0 supported:** at 0‰, at-least-once ran the third command twice in all 30
  runs and nothing else twice; exactly-once (both arms) and at-most-once never
  did; at-most-once acknowledged fewer commands than it executed in every run.
- **H1 supported:** no violation in 480 runs, so the new monitor check never
  saw a request executed twice in one incarnation.
- **H2 supported:** not one duplicate in 240 exactly-once runs, with or without
  PreVote and CheckQuorum, at any loss level.
- **H3 not supported.** 15 at-least-once runs had no duplicate (one at 100‰, one
  at 200‰, 13 at 300‰), and the 300‰ mean (0.80) is below the 0‰ mean (1.00).
  - **Why:** the mechanism assumed the designed crash. Under loss the client
    is slower, so in 10 of these runs it had not yet got a third command onto
    a majority by t=150: the leader crashed at the deadline instead, and in
    these runs no executed command was left unanswered and retried. In 3 there
    was no leader at t=150, so nothing crashed. In the other 2 the designed crash happened (t=148 and t=132), but
    the retried third command was not yet executed again when the run ended at
    t=300.
  - The registration missed the deadline path, which ADR-0016 describes. Loss
    alone, without the designed crash, did not always produce a duplicate.
- **H4 not supported** for the second half: at-most-once never ran a command
  twice (supported), but 40 of its runs at 100–300‰ acknowledged as many
  commands as they executed. 33 of those had the crash at the deadline; the
  other 7 had no crash at all. Without the designed crash, the third command is
  not executed without an answer. At 200 and 300‰ many such runs executed
  nothing at all.
- **H5 supported, exactly:** in all 120 pairs, at-least-once and exactly-once
  have the same `events`, `sent`, `delivered`, `dropped`, `client_requests`,
  `client_completed`, and `client_executed`. Deduplication costs no message and
  no tick here; it only changes which entries the state machine executes.
- **What the experiment shows:**
  - Retrying is necessary: at-most-once acknowledged 1.47 of 6 commands without
    loss. It gives up on a refusal, and its first guess, n1, led term 1 in only
    6 of 30 runs; in the other 24 it abandoned `x=1` (read from the demo's
    summary lines after the run). It also gives up on the crash.
  - Retrying without deduplication is unsafe: 149 extra executions.
  - With sessions, the same retries executed every command at most once.
- **Exploratory:**
  - completion falls with loss for every retrying arm: 6.00, 6.00, 4.20, and
    1.90 commands acknowledged by t=300 at 0–300‰. The horizon, not the
    protocol, ends most heavy-loss runs with commands pending;
  - PreVote and CheckQuorum changed completion little: 5.80, 4.60, and 1.80
    against 6.00, 4.20, and 1.90 at 100, 200, and 300‰.
- **Limits:**
  - one client, one request at a time, six commands, a horizon of 300 ticks;
  - the scenario's crash depends on the client's progress, so under loss the
    arms do not all face the designed crash (see H3);
  - loss is independent per message, with no jitter; with jitter, the two
    retrying modes could treat a late refusal differently;
  - 30 seeds per group are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |
| 2026-10-21 | `e0cc076` | 480 runs: H0, H1, H2, and H5 supported; H3 and H4 not supported (the designed crash did not happen in many lossy runs: the deadline path). Exactly-once: 0 duplicates in 240 runs; at-least-once: 149 extra executions; the two send identical traffic |

[EXP-0015](EXP-0015-checkquorum-stale-leader.md) ·
[ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md) ·
[Methodology](methodology.md)
