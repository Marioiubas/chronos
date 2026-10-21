---
title: "EXP-0022 — Stale reads and ReadIndex"
type: experiment
status: planned
created: 2026-10-21
updated: 2026-10-21
tags: [chronos]
---

# EXP-0022 — Stale reads and ReadIndex

## Question and hypothesis

A leader cut off from the majority, with a client on its side, can answer that
client from its own state machine after the rest of the cluster has committed a
newer write (Ongaro 2014, §6.4). Does ReadIndex
([ADR-0018](../05-decisions/0018-read-only-queries.md)) remove such stale reads
in practice? What does it cost, and how do PreVote and CheckQuorum change the
picture?

**Scenario:** the `stale-read` demo. Five servers, a writer on n6, and a reader
on n7, with latency 2 and a 20-tick client timeout:
- at t=40 the writer writes `x=1`; at t=60 the reader reads `x`;
- at the cut, t=80 or the first tick after with a leader (call it `C`), the
  leader and the reader are cut off from the rest;
- at `C+1` the writer is handed `x=2`;
- one tick after the writer observes `x=2` completed (or at `201 + delay` if it
  has not by then), the reader is handed a second read of `x`;
- the network heals at `260 + delay`, and the run ends at `400 + delay`.

Eight arms: `LOCAL` and `READ_INDEX`, each without options, with PreVote, with
CheckQuorum, and with both.

**Mechanisms, derived from the rules before registration.**
- **The second read reaches the old leader at `C+32` at the earliest.** The
  followers last heard a heartbeat at most 8 ticks before the cut, and time out
  20–40 ticks after it, so a new leader exists from `C+17` at the earliest
  (`C+21` with PreVote, whose pre-vote round adds a round trip). The writer's
  first try, at `C+1`, goes to the old leader and is lost in the cut. Its next
  try is at `C+21` at the earliest, and an acknowledgement takes 8 more ticks
  (request, replication round trip, reply). So the reader is handed the second
  read at `C+30` at the earliest, and its query arrives 2 ticks later.
- **Without CheckQuorum the old leader never learns it was replaced** before
  the heal: nobody on its side has a higher term. PreVote does not change that;
  it changes how the majority elects. So a `LOCAL` second read sent to it is
  answered at once, with `x=1`, which is stale.
- **With CheckQuorum the old leader steps down 20 to 39 ticks after the cut.**
  Its quorum timer fires every 20 ticks. The first check at or after the cut
  still counts replies from before it; the next one counts none. So a `LOCAL`
  read that arrives between `C+32` and the step-down is still stale; one that
  arrives later is refused.
- **ReadIndex cannot answer while cut off.** The old leader holds the query
  until a majority echoes a probe round, which cannot happen across the cut. The
  reader times out, tries the servers on the other side (lost), and is answered
  only after the heal, by whoever leads then.
- **Under loss the story branches:** the first read may still be running at the
  cut, the leadership may change before the cut (then the reader's guess is not
  the cut-off leader), `x=2` may miss the deadline, and a read may get no answer
  before the run ends. Every one of these makes a stale `LOCAL` read less likely
  and a `READ_INDEX` read slower or unanswered.

Hypotheses, committed before any run:

- **H0 (safety):** `violations` is 0 in all 960 runs. This includes the monitor
  checks that every answered read's value matches the log at its index.
- **H1 (ReadIndex is linearizable):** `stale_reads` is 0 in all 480
  `READ_INDEX` runs.
- **H2 (the dissertation's stale read):** without loss (jitter 0 and 2), every
  `LOCAL` run without CheckQuorum has at least one stale read: 30 seeds × 2
  jitter levels × 2 arms (plain and PreVote) = 120 runs.
- **H3 (CheckQuorum narrows the window):** without loss, at each jitter level,
  fewer `LOCAL` runs have a stale read with CheckQuorum than without: the
  CheckQuorum arm against the plain arm, and PreVote with CheckQuorum against
  PreVote alone (4 comparisons).
- **H4 (the cost):** without loss, at each jitter level, the mean `read_ticks`
  is higher with `READ_INDEX` than with `LOCAL`, in the plain and the PreVote
  arms (4 comparisons): a `LOCAL` second read is answered in about 4 ticks, a
  `READ_INDEX` one only after the heal.

**Exploratory, with no prediction:**
- how often `LOCAL` is stale under loss, and with CheckQuorum;
- how many reads go unanswered (`client_reads` below 2), per arm and loss;
- whether CheckQuorum makes `LOCAL` as slow as `READ_INDEX`, since its refused
  second reads also wait for the heal;
- the read cost under loss, where unanswered reads add nothing to `read_ticks`.

**Known before registration:**
- the unit tests:
  - the default seed without loss: both modes without options, and `LOCAL`
    with CheckQuorum;
  - `LOCAL` without options, seeds 1–20, no loss: a stale second read in every
    seed;
  - `READ_INDEX` and `LOCAL` in all four configurations, seeds 1–10, jitter 1,
    loss 0, 100, and 300‰: no stale `READ_INDEX` read and no violation;
  - one deadline run (`READ_INDEX`, seed 1, 300‰), and runs on 3 and 7 nodes;
- the packaged fixture `experiment-reads.plan`: 4 `stale-read-local` and 4
  `stale-read-read-index-checkquorum` runs (seeds 1–2, at 0 and at 100‰ with
  jitter 1);
- checks during development:
  - the default seed in all eight arms;
  - `READ_INDEX`, seeds 1–30 at 300‰;
  - both modes, seeds 1–5 at 100‰.

None of them ran jitter 2 without loss, or 200‰.

Counterexamples:
- H0: any violation.
- H1: any `READ_INDEX` run with a stale read.
- H2: any of the 120 runs without a stale read.
- H3: a count with CheckQuorum equal to or above the count without it.
- H4: a `READ_INDEX` mean equal to or below the `LOCAL` mean.

## Method and controls

- Plan: [exp-0022.plan](data/exp-0022.plan). The eight `stale-read` arms; jitter
  0 and 2 without loss, and loss 100 and 200‰ without jitter; seeds 1–30: 960
  runs. Five servers, the demos' timing, latency 2. The plan measures clients
  and reads (`metrics clients`, `metrics reads`).
- Measures: `stale_reads`, `client_reads`, and `read_ticks` (run table);
  `violations`. The report writes group means to the summary and a bar chart of
  `stale_reads` and of `read_ticks`.
- Command:

  ```sh
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0022.plan docs/06-experiments/data
  ```

- Counts of runs (H2, H3) are read from the run table.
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
[EXP-0020](EXP-0020-client-retries.md) ·
[ADR-0018](../05-decisions/0018-read-only-queries.md) ·
[Methodology](methodology.md)
