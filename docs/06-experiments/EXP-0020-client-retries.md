---
title: "EXP-0020 — Client retries with and without deduplication"
type: experiment
status: planned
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

Not executed.

## Observations

Not executed.

## Analysis and limitations

Not executed.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |

[EXP-0015](EXP-0015-checkquorum-stale-leader.md) ·
[ADR-0016](../05-decisions/0016-client-retries-and-deduplication.md) ·
[Methodology](methodology.md)
