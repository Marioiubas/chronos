---
title: "EXP-0023 — Leadership transfer before maintenance"
type: experiment
status: proposed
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

Pending.
