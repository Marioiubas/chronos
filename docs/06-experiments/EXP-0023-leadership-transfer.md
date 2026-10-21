---
title: "EXP-0023 — Leadership transfer before maintenance"
type: experiment
status: verified
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0023 — Leadership transfer before maintenance

## Question and hypothesis

When a leader must go down, how much unavailability does a leadership transfer
(Ongaro 2014, §3.10; [ADR-0019](../05-decisions/0019-leadership-transfer.md))
save compared with simply crashing it? How often does a transfer fail when
messages are lost, and what does a transfer to a server that is already down
cost? The dissertation says it has "not currently implemented or evaluated this
leadership transfer approach", so the source gives no numbers to compare with.

**Scenario:** the `handover` demo. Five servers, a writer client on n6, latency
2, the demos' timing (election timeout 20–40, heartbeat 8), and a 20-tick
client timeout:
- the writer is handed a write every 10 ticks from t=40 (`x=1` … `x=20`);
- at t=120, or the first tick after with a leader (call it `M`), the leader L
  faces maintenance;
- **`transfer`:** L is asked to transfer to the server after it;
- **`crash`:** L is crashed at `M`;
- **`lost-target`:** the server after L is crashed at `M`, and L is asked to
  transfer to it at `M`;
- after a transfer, L is crashed one tick after it stops leading its term or
  observes the abort;
- every crashed server recovers 80 ticks after L's crash, and the run ends 280
  ticks after it.

Twelve arms: the three variants, each without options, with PreVote, with
CheckQuorum, and with both.

**Mechanisms, derived from the rules before registration.** Each message takes
2 ticks, or 2–3 with jitter 1.
- **The target is caught up at `M` without loss.** The write handed at `M−10`
  reaches L by `M−7`, and the target's acknowledgement is back by `M−1`. The
  write handed at `M` reaches L at `M+2` or later and is refused. So L sends
  `TimeoutNow` at `M`.
- **A transfer then takes 6 to 9 ticks:**
  - `TimeoutNow` arrives at `M+2` to `M+3`, and the target stands at once;
  - its vote requests arrive 2–3 ticks later, so L steps down and the others
    vote then;
  - the votes are back 2–3 ticks after that.

  Without an available leader: from the target's candidacy to its leadership,
  4 to 6 ticks. If the target were behind, one more round trip (at most 6
  ticks) would come first.
- **A crash costs at least 18 ticks.** The followers last heard a heartbeat
  no earlier than `M−6` (heartbeats leave every 8 ticks, and the last one sent
  at or before `M` arrives by `M+3`). Their timers fire 20–40 ticks after that,
  so at `M+14` at the earliest. A vote round adds at least 4. So no leader is
  available from `M` to at least `M+17`.
- **A lost target always aborts without loss.**
  - `TimeoutNow` is dropped at the down target and never sent again.
  - Nobody else holds a higher term: the followers still hear heartbeats.
  - With CheckQuorum, L still hears from three of four peers, a majority with
    itself.

  So the transfer timer fires at `M+20`, L aborts, and L is crashed at `M+21`.
  Then three servers are left, and a candidate needs all three votes: any
  second candidate in the same round makes it fail.
- **PreVote should change nothing in a transfer:** the target skips the
  pre-vote, and ordinary vote requests are answered whatever the voter last
  heard (Chronos has no §4.2.3 rule on real votes).
- **Loss branches the story.**
  - A lost `TimeoutNow` (10% at 100‰) means an abort, since it is sent once.
  - A lost vote request or vote can delay the target's election past the
    abort, or let another node lead first.
  - L may stop leading before `M`, so the maintenance moves, or step down
    during the transfer (CheckQuorum).
  - The client may lose requests and replies.
  - With a lost target, if L steps down and no survivor wins before the target
    recovers at `M+101` or later, the target can lead the next term. The
    definition (ADR-0019, item 8) would then count the transfer as completed,
    though `TimeoutNow` never arrived. So H4 is stated without loss only.

Hypotheses, committed before any run:

- **H0 (safety):** `violations` is 0 in all 3600 runs. This includes the
  transfer-discipline check: no entry appended during a transfer.
- **H1 (transfers complete):** without loss (jitter 0 and 1), every `transfer`
  run has `transfers_completed` = 1, in all four configurations (800 runs).
- **H2 (a transfer beats a crash):** without loss, in every pair of runs with
  the same configuration, jitter, and seed, `unavailable_ticks` is lower for
  `transfer` than for `crash` (800 pairs). The two runs are identical until
  `M`.
- **H3 (a transfer is quick):** without loss, every completed transfer takes at
  most 15 ticks (`transfer_ticks` ≤ 15).
- **H4 (a lost target aborts):** without loss, every `lost-target` run has
  `transfers_aborted` = 1 and `transfers_completed` = 0 (800 runs).
- **H5 (loss sometimes stops a transfer):** at 100‰ with jitter 1, in each
  configuration, between 1 and 25 of the 100 `transfer` runs have
  `transfers_completed` = 0. The rough expectation is about 11: 10 from a lost
  `TimeoutNow`, plus a failed vote round now and then.

**Exploratory, with no prediction:**
- `lost-target` against `crash` in `unavailable_ticks`. L's crash comes 21
  ticks later, but from then on a candidate needs every survivor's vote.
  My rough estimate is a small increase, not a confident one.
- The client's cost: `client_requests` and `client_completed` in each variant.
  A transfer refuses the write in flight with the target as hint, and the
  client bounces between servers until the target leads. A crash costs a
  20-tick timeout instead.
- Whether CheckQuorum or PreVote shifts any of these under loss.
- How the `lost-target` transfers end at 100‰.

**Known before registration:**
- the unit tests:
  - the default seed (0) without loss, in all three variants, checked by hand
    (unavailable for 4, 21, and 66 ticks);
  - all three variants in all four configurations, seeds 1–8, jitter 1, no
    loss: every transfer completed, every lost target aborted;
  - `transfer` at 200‰, seeds 1–8;
  - runs on 3 and 7 servers, and with a long timeout;
- the packaged fixture `experiment-transfers.plan` (seeds 1–2);
- one development sweep, seeds 1–30, in the plain and the PreVote-with-
  CheckQuorum arms, at jitter 0 without loss and at jitter 1 with 100‰:
  - without loss, 30 of 30 transfers completed in 6 ticks each, and 30 of 30
    lost targets aborted;
  - at 100‰, 24 and 26 of 30 transfers completed, and every lost target
    aborted.
  Unavailability was not looked at in the sweep.

None of these used seeds 101–200.

Counterexamples:
- H0: any violation.
- H1: any loss-free `transfer` run that did not complete.
- H2: any pair in which `transfer` is unavailable as long as or longer than
  `crash`.
- H3: any loss-free `transfer_ticks` above 15.
- H4: any loss-free `lost-target` run that did not abort, or completed.
- H5: a configuration with 0, or more than 25, uncompleted transfers at
  100‰.

## Method and controls

- Plans: [exp-0023-base.plan](data/exp-0023-base.plan) (the arms without
  options and with PreVote) and
  [exp-0023-checkquorum.plan](data/exp-0023-checkquorum.plan) (with CheckQuorum,
  alone and with PreVote). Twelve arms in all; jitter 0 and 1 without loss, and
  100‰ with jitter 1; seeds 101–200: 3600 runs. Five servers, the demos' timing,
  latency 2.
- **Amendment before any run:** the design was first committed as one plan
  (`ed46078`). `report` refused it before running anything: a plan with
  `series` lines charts at most eight scenarios. It was split into the two
  plans above with the same arms, seeds, conditions, and measures; the
  hypotheses are unchanged.
- The plan measures clients and transfers (`metrics clients`, `metrics
  transfers`), and the `available` series, so the report also writes the
  timeline table (`unavailable_ticks`) and the series.
- Pairing for H2 uses the run table's and the timeline table's identity
  columns: scenario base, configuration, jitter, loss, and seed.
- The plan and these hypotheses are committed and pushed before the first run.
  The run is from a clean worktree at that commit, and the datasets are
  committed separately.

## Results

Run at `42d39ed` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18; 3600
runs in about 7 seconds. Datasets: `exp-0023-base-*.csv` and
`exp-0023-checkquorum-*.csv` (runs, summary, timeline, timeline summary,
series) in [data](data/). Every chart was looked at.

| Hypothesis | Result |
|---|---|
| H0 safety | **Supported:** 0 violations in 3600 runs |
| H1 transfers complete | **Supported:** 800 of 800 loss-free transfers completed |
| H2 a transfer beats a crash | **Supported:** in all 800 pairs; `transfer` was unavailable for 4–6 ticks, `crash` for 19–95; the smallest margin was 15 ticks |
| H3 a transfer is quick | **Supported:** the longest took 13 ticks (bound 15) |
| H4 a lost target aborts | **Supported:** 800 of 800 aborted, none completed |
| H5 loss sometimes stops a transfer | **Supported:** 15, 13, 15, and 13 of 100 did not complete (plain, PreVote, CheckQuorum, both) |

**Unavailable ticks after the maintenance, mean (standard deviation), 100 runs
each:**

| Condition | Arm | `transfer` | `crash` | `lost-target` |
|---|---|---|---|---|
| jitter 0, no loss | plain or CheckQuorum | 4.00 (0.00) | 27.61 (8.01) | 36.87 (18.78) |
| jitter 0, no loss | PreVote, with or without CheckQuorum | 4.00 (0.00) | 32.96 (10.00) | 44.99 (21.08) |
| jitter 1, no loss | plain or CheckQuorum | 4.77 (0.55) | 30.55 (9.55) | 43.46 (21.54) |
| jitter 1, no loss | PreVote, with or without CheckQuorum | 4.82 (0.50) | 38.18 (12.33) | 46.09 (21.90) |
| jitter 1, 100‰ | plain | 10.04 (10.34) | 37.53 (17.26) | 55.15 (28.27) |
| jitter 1, 100‰ | PreVote | 9.75 (12.43) | 42.79 (16.80) | 58.11 (29.92) |
| jitter 1, 100‰ | CheckQuorum | 10.30 (10.54) | 37.92 (17.28) | 56.51 (28.69) |
| jitter 1, 100‰ | both | 10.09 (12.76) | 42.79 (16.80) | 61.25 (29.03) |

Without loss, CheckQuorum changes nothing: no leader ever misses its quorum.
Its arms repeat the plain and PreVote arms in every timeline row, and in every
run-table column except `events`, which counts the quorum timer.

**Paired savings (`crash` minus `transfer`):** 23.6 ticks on average without
loss at jitter 0, 25.8 at jitter 1. A crash costs more with PreVote (5.4 ticks
more at jitter 0, 7.6 at jitter 1), since every election starts with a pre-vote
round trip, so the savings grow to 29.0 and 33.4. At 100‰ the savings average
27.5 to 33.0, but in 6 or 7 pairs per arm the transfer did not come out ahead. An
aborted transfer is followed by a crash anyway, and loss then decides the two
elections differently.

**How the transfers ended at 100‰:**
- 13, 12, 13, and 12 aborted, and 2, 1, 2, and 1 failed (another node led
  first), per arm.
- Each uncompleted transfer cost about what a crash does: 18 to 68 unavailable
  ticks.
- The completed ones averaged 6.3 unavailable ticks and 8.7 ticks to complete,
  with a tail up to 45 and 43, where a vote round lost messages.
- Every `lost-target` transfer aborted, so the case H4 left out (the recovered
  target leading first) did not happen.

**Exploratory answers:**
- **A lost target costs more than a crash, by about 10 ticks without loss.**
  - Paired difference: +11.1 ticks (plain), +10.0 (PreVote).
  - Higher in 130 and 112 of 200 pairs, lower in 60 and 81.
  - My estimate of "a small increase" was too low. With three survivors, a
    split round always fails; the 21 ticks of the abort show only to clients.
- **The client:**
  - Without loss every write completed in every arm. The client sent 22–24
    requests in `transfer`, 24–25 in `crash`, and 27–28 in `lost-target`
    (where the refusals point at a server that is down).
  - At 100‰ more writes were still unfinished at the end: on average 18.6–18.7
    of 20 completed in `transfer`, 16.7–17.3 in `crash`, and 15.9–16.6 in
    `lost-target`.
- **Convergence at 100‰:** 279, 215, and 177 of 400 runs ended converged
  (`transfer`, `crash`, `lost-target`); the others ended with work in flight.
  Without loss all 2400 runs converged.

## Findings and limitations

- **A derived claim was wrong, and the bound covered it.** The record said the
  target is caught up at `M` without loss. With jitter 1 a write can take up to
  12 ticks from hand-in to reply, so the client's writes drift behind their
  10-tick hand-ins. In 94 of the 400 loss-free jitter-1 runs a transfer took
  longer than 9 ticks: a write had reached L just before `M` (seed 142: `x=8`
  reached n2 at t=120, n3 was caught up and told to time out at t=125). H3's
  bound included that round trip, so it held, but the mechanism as written was
  incomplete.
- **The line charts hide the transfer's gap.** They sample every 10 ticks, so a
  4–6-tick gap mostly falls between samples; the timeline table counts every
  tick. The legend also truncates the longest arm names.
- **A transferring leader counts as available** in the timeline (ADR-0014). Its
  refusals show only in the client's requests.
- **Finite seeded runs are evidence, not proof.** One cluster size, one timing,
  latency 2, and one writer.
- **The dissertation gives no numbers to compare with:** it did not evaluate
  the extension.
- **AI assistance:** design, code, plans, analysis, and this record were
  produced in a Claude Code session. The student has not yet explained them
  back.
