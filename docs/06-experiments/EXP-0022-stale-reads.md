---
title: "EXP-0022 — Stale reads and ReadIndex"
type: experiment
status: verified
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

- 2026-10-21, Claude Code cloud session, Linux 6.18 x86_64, Eclipse Temurin
  25.0.4.1+1.
- **The run:** a clean worktree at `1b2fb68` (the pre-registration commit), JAR
  SHA-256 `77b3c18a…df0b22`. The 960 runs took about 3 seconds.
- Datasets, each starting with its provenance line:
  - [exp-0022-runs.csv](data/exp-0022-runs.csv) (960 rows, SHA-256 `d770866c…a8656157`);
  - [exp-0022-summary.csv](data/exp-0022-summary.csv) (32 groups, `62c6f5dc…20ac1b2c`).
- Every mean below is from the summary; counts of runs are from the run table.
  The step-down timing in the analysis was measured afterwards from the 120
  traces of the `LOCAL` CheckQuorum arms without loss, printed with
  `stale-read local checkquorum=on [prevote=on] seed=S jitter=J` at the same
  sources, by a scratch script outside the repository. The two bar charts are
  not committed (ADR-0011).

## Observations

Columns are the four conditions: jitter 0 and 2 without loss, then 100 and
200‰ loss without jitter. 30 seeds per group.

**Runs with a stale read** (of 30):

| Mode | Arm | j0 | j2 | 100‰ | 200‰ |
|---|---|---|---|---|---|
| `LOCAL` | Plain | 30 | 30 | 25 | 9 |
| `LOCAL` | PreVote | 30 | **29** | 22 | 9 |
| `LOCAL` | CheckQuorum | 0 | 0 | 0 | 0 |
| `LOCAL` | PreVote + CheckQuorum | 0 | 0 | 0 | 0 |
| `READ_INDEX` | every arm | 0 | 0 | 0 | 0 |

No run had more than one stale read, so the mean `stale_reads` is the count
divided by 30.

**Mean `read_ticks`** (ticks from first query to answer, summed over a run's
answered reads):

| Mode | Arm | j0 | j2 | 100‰ | 200‰ |
|---|---|---|---|---|---|
| `LOCAL` | Plain | 11.20 | 17.83 | 80.13 | 149.07 |
| `READ_INDEX` | Plain | 168.00 | 163.70 | 192.90 | 227.90 |
| `LOCAL` | PreVote | 11.20 | 18.13 | 72.00 | 132.40 |
| `READ_INDEX` | PreVote | 150.03 | 158.73 | 175.60 | 230.67 |
| `LOCAL` | CheckQuorum | 174.00 | 183.00 | 213.60 | 240.27 |
| `READ_INDEX` | CheckQuorum | 196.37 | 190.37 | 234.43 | 242.27 |
| `LOCAL` | PreVote + CheckQuorum | 149.73 | 146.90 | 171.20 | 204.13 |
| `READ_INDEX` | PreVote + CheckQuorum | 154.27 | 158.50 | 180.60 | 232.70 |

- **Unanswered reads:** every run answered both reads without loss and at
  100‰. At 200‰, 0 to 7 runs per arm answered fewer than two (7 for
  `READ_INDEX` with CheckQuorum, 0 for `LOCAL` without options).
- **Leader terms:** 2.00 without loss in the plain and PreVote arms, and 3.00
  (once 4) with CheckQuorum alone: the stepped-down old leader keeps raising its
  term during the cut and deposes the new leader at the heal, as in EXP-0015.
- **The PreVote run without a stale read** (seed 25, jitter 2): the majority
  side split its pre-votes and votes three times and had a leader only at
  t=173 (term 4). The writer's `x=2` was acknowledged after t=200, so the
  reader's second read was sent at t=201, before that acknowledgement. Its
  answer, `x=1`, was not stale by the definition.
- **Charts:** both have 32 bars and need their full width; each bar's value is
  printed above it.

## Analysis and limitations

- **H0 supported:** no violation in 960 runs. Every answered read's value
  matched the log at its index.
- **H1 supported:** no stale `READ_INDEX` read in 480 runs, also under loss.
- **H2 not supported:** 119 of 120 `LOCAL` runs without CheckQuorum had a stale
  read without loss. The exception is the deadline branch: the
  pre-registration assumed that `x=2` always completes by t=200 when nothing is
  lost, but a split election (with PreVote and jitter) delayed it past the
  deadline. The mechanism was written in the scenario (ADR-0018, item 10) and
  left out of the derivation, as in EXP-0020. The rule that `LOCAL` serves stale
  reads from a cut-off leader stands; the hypothesis as stated does not.
- **H3 supported, more strongly than predicted:** with CheckQuorum, no `LOCAL`
  read was stale in any of 240 runs, against 30 and 30 runs without it (plain)
  and 30 and 29 (PreVote) at jitter 0 and 2.
  - The derivation allowed a window: a second read can arrive 32 ticks after
    the cut at the earliest, and a step-down can come as late as 39 ticks
    after. Measured in the 120 no-loss CheckQuorum traces: the read arrived 32
    to 124 ticks after the cut, the step-down came 15 to 39 ticks after it, and
    every read arrived after the step-down, by 1 to 91 ticks.
  - The derived lower bound for the step-down (20 ticks) was wrong: a check
    window that begins just before the cut may already hold no reply, because
    replies in flight at the cut are dropped. The earliest observed was 15.
  - So CheckQuorum makes the stale read rare here, not impossible: the margin
    was a single tick in one run (PreVote with CheckQuorum, jitter 0, seed 6),
    and 4 or 5 ticks in four others.
- **H4 supported:** without loss, `READ_INDEX` cost 168.00 and 163.70 read ticks
  against 11.20 and 17.83 for `LOCAL` without options, and 150.03 and 158.73
  against 11.20 and 18.13 with PreVote. Nearly all of it is the second read
  waiting for the heal; the first read costs one extra round trip (4 ticks).
- **Exploratory answers:**
  - **`LOCAL` under loss:** stale in 25 and 9 runs (plain) and 22 and 9
    (PreVote) at 100 and 200‰. Loss makes the designed story less likely (a
    slow first read, a different leader at the cut, the deadline), not stale
    reads less harmful.
  - **CheckQuorum makes `LOCAL` nearly as slow as `READ_INDEX`:** its refused
    second reads also wait for the heal (174.00 against 196.37 without loss, CheckQuorum
    alone). Then `LOCAL` gains little and loses the guarantee, which here only
    timing provided.
  - **CheckQuorum alone costs time after the heal:** the disruptive rejoin adds
    a leader term, and its arms have the highest read ticks; PreVote with
    CheckQuorum is 10 to 54 ticks faster in every pair.
  - **Unanswered reads** appear only at 200‰ and are at most 7 of 30 in any arm.
    Unanswered reads add nothing to `read_ticks`, so the means under loss
    understate the cost of the arms that answer less.
- **What this means:** the dissertation's stale read happens in this model
  exactly where §6.4 says, and ReadIndex removes it at the price of waiting for
  a majority. CheckQuorum alone prevented it in every run here, but by timing:
  a leader that steps down before the read arrives. That argument depends on
  the timeouts and latencies; ReadIndex's does not.
- **Limits:**
  - one scenario, five servers, one reader and one writer, latency 2;
  - `read_ticks` sums over answered reads only;
  - stale reads are judged against acknowledged writes; a write committed but
    not yet acknowledged does not make a read stale;
  - 30 seeds per group are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-21 | — | Planned; hypotheses committed before the first run |
| 2026-10-21 | `1b2fb68` | 960 runs, no violations: H0, H1, H3, and H4 supported; H2 not supported (119 of 120: a split election pushed `x=2` past the deadline in one run). No stale `READ_INDEX` read; no stale `LOCAL` read with CheckQuorum, with a margin as small as one tick |

[EXP-0015](EXP-0015-checkquorum-stale-leader.md) ·
[EXP-0020](EXP-0020-client-retries.md) ·
[ADR-0018](../05-decisions/0018-read-only-queries.md) ·
[Methodology](methodology.md)
