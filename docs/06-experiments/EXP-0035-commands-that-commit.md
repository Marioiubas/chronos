---
title: "EXP-0035 — Commands that commit under message loss"
type: experiment
status: verified
created: 2026-10-24
updated: 2026-10-24
tags: [chronos]
---

# EXP-0035 — Commands that commit under message loss

## Question and hypothesis

[EXP-0029](EXP-0029-confirmed-under-loss.md) measured how often the available
leader had not heard from a majority lately (`confirmed`), on runs with no client
commands. The open question it left (the status note, v1.14's "Not yet"; until
v1.20 also the EXP-0029 row of the
[open questions](../08-research/open-questions.md)): "the same measure with client
load, where a confirmed leader may still fail to commit".
[ADR-0031](../05-decisions/0031-commands-that-commit.md) adds `committing`: the
available leader committed a client command of its own term within the minimum
election timeout (20 ticks here). Three questions:
1. **Does client load change availability itself?** Are `unavailable_ticks` and
   `unconfirmed_ticks` with a steady writer different from EXP-0029's idle runs?
2. **How often does a confirmed leader not commit,** and why?
3. **Does writing more often change that,** as the mechanism below predicts?

**Scenarios:** EXP-0029's four elections-only scripts (plain, PreVote,
CheckQuorum, both; no commands, to t=400), and the same four setups with one
client, n6, handed a write (`x=1`, `x=2`, …) every 10 ticks from t=10 to t=390
(`writes-every-10*.script`), or every 5 ticks from t=5 to t=395
(`writes-every-5*.script`). It is the laboratory's client,
`ClientPolicy.of(EXACTLY_ONCE, 1, 40).withWindow(W)`: a write unanswered after 40
ticks is sent again with its number to the next server, and that timeout also
moves the client's guess at the leader for every later write; a refused write goes
at once to the server the refusal names. Its window W equals its number of writes
(39 or 79), so it sends each write the tick it is handed over, to its guess.

**Mechanisms, derived before the hypotheses:**
- **Without loss** a write handed over at s reaches the leader at s+2, is
  replicated by s+4, and commits at s+6 (seed 0: writes at 40, 50, … commit at 46,
  56, …). Commits come every k ticks, k ≤ 10 < 20: `committing` is 1 from the first
  commit to the end.
- **Load keeps the leader in place.** A follower stands (or asks for pre-votes)
  only after an election timeout (20–40 ticks) with no `AppendEntries` from the
  leader. Idle, it gets one per heartbeat (8 ticks); with a writer it also gets one
  for every write that reaches the leader, since the leader sends its new entry to
  every follower at once. At 300‰ and a 30-tick timeout, missing all of about 4
  heartbeats has probability 0.3^3.75 ≈ 0.011; missing also the messages of the
  about 2 writes that reach the leader (3 writes × 0.7), 0.3^5.85 ≈ 0.0009. And
  every one of those messages is answered, so the leader also hears more often.
  Fewer elections and fewer unconfirmed ticks.
- **What the writer does under loss.** Two effects of the client's retry rule,
  derived from it before any run:
  - **Detours.** A write sent at s and unanswered at s + 40 times out, and the
    timeout moves the client's guess to the server after the write's target. With
    k = 10 or 5, s + 40 is a later write's hand-over tick, and the laboratory runs
    a script's action after every event of its tick, so that later write goes to
    the moved guess: a follower when the earlier write had gone to the leader. The
    follower refuses it with the leader's name and the client resends it at once:
    it reaches the leader 4 ticks later than a direct send, and only if three
    messages arrive, (1 − p)³ instead of 1 − p. A write is unanswered after 40
    ticks when its request or its answer was lost, about 1 − (1 − p)²: so about
    1 − (1 − p)² of the writes take the detour, 10%, 19%, 36%, and 51% at 50, 100,
    200, and 300‰. Seed 45 at 300‰ (development), leader n4: at t=100 the timer of
    `x=6` moves the guess; `x=10`, handed over at t=100, goes to n5, and reaches n4
    at t=104; the same at t=110, 120, 140, and 150.
  - **Copies.** A write that committed but whose answer was lost, about p(1 − p)
    of the writes (5%, 9%, 16%, 21%), is retried with its number, appended again,
    and applied as a duplicate: a second commit, which `committing` counts. The
    retry goes first to the next server, is refused, and lands about 50 ticks
    after the first send (seed 45: `x=11`, sent to n4 at t=198, committed at
    t=204, but its answer was lost; retried at t=238 to n5, refused, sent to n4
    at t=242, and applied again as a duplicate at t=248).
- **Why a confirmed leader does not commit.** With PreVote the leader stays in
  place, and a write commits about 6 ticks after it is handed over if it is sent
  straight to the leader and its one message arrives (probability 1 − p, with p
  the loss as a fraction: 0.3 at 300‰; for a write handed over at a timeout tick,
  (1 − p)³, and 4 ticks later). The replication that follows is repeated by every
  heartbeat and every later write, so it rarely holds a commit back for long. A
  window of 20 ticks holds 20/k writes. **A rough model:** `committing` is 0 when
  every one of them was lost on its way, about p^(20/k) of the ticks; from the
  first commit (about t=40) to t=400 that is about 360·p^(20/k) stalled ticks:
  0.9, 3.6, 14.4, and 32.4 at 50, 100, 200, and 300‰ with k = 10, and 0.002, 0.04,
  0.58, and 2.9 with k = 5. **The model leaves out both effects above, and they
  push in opposite directions:** detours make a window's writes more likely to
  fail (more stalls), copies add commits (fewer). It can therefore claim the size
  of the stalls within a factor of 2, no more. Without PreVote, the unavailable
  ticks of each election come on top, plus the ticks the client needs to find the
  new leader.
- **Writing twice as often** squares the chance that a whole window's writes are
  lost (p^4 instead of p^2): the stalled ticks of a confirmed leader fall by a
  factor of about p² (0.04 at 200‰, 0.09 at 300‰), and the elections become rarer
  too.
- **Long stalls.** With PreVote and a write every 5 ticks, a stall of 20 ticks
  needs a 40-tick gap: 8 writes lost in a row, p^8 ≈ 7·10⁻⁵ per write at 300‰,
  about one run in 200. Without PreVote an election leaves no leader for 20 ticks
  or more and the client finds the new one only through a refusal or a 40-tick
  timeout, so stalls of 40 ticks are common at 300‰.
- **What the three series can disagree on.** `committing` and `confirmed` are both
  0 without an available leader. A leader can commit while unconfirmed only when
  the entry it committed was appended more than a window earlier (ADR-0031): rare.
  The tables give `stalled_ticks` and `unconfirmed_ticks` from their own first
  ticks, so the comparison is of means, not run by run.

**Development runs** (seeds 1–100, at the planning prototype and again, byte for
byte, at the build; not part of the
result): every elections-only row equalled EXP-0029's plan's rows on the same
seeds. Means (minimum–maximum) of the writers:

| Writer | Configuration | Loss | Unavailable | Unconfirmed | Stalled | Longest stall |
|---|---|---|---|---|---|---|
| every 10 | plain | 200‰ | 2.46 (0–54) | 2.46 (0–54) | 16.85 (0–80) | 11.11 (0–68) |
| every 10 | plain | 300‰ | 19.44 (0–118) | 19.99 (0–118) | 45.85 (0–154) | 32.54 (0–132) |
| every 10 | PreVote | 200‰ | 0.00 | 0.11 (0–4) | 13.76 (0–56) | 9.22 (0–47) |
| every 10 | PreVote | 300‰ | 0.00 | 1.17 (0–12) | 24.90 (0–64) | 14.27 (0–50) |
| every 10 | CheckQuorum | 200‰ | 2.84 (0–54) | 2.84 (0–54) | 16.93 (0–80) | 11.17 (0–68) |
| every 10 | CheckQuorum | 300‰ | 21.36 (0–118) | 21.96 (0–118) | 46.13 (0–154) | 32.92 (0–132) |
| every 10 | both | 200‰ | 0.61 (0–61) | 0.72 (0–65) | 14.43 (0–84) | 9.90 (0–76) |
| every 10 | both | 300‰ | 2.82 (0–64) | 3.94 (0–67) | 24.97 (0–68) | 14.80 (0–58) |
| every 5 | plain | 300‰ | 4.77 (0–77) | 4.90 (0–77) | 7.63 (0–92) | 7.24 (0–92) |
| every 5 | PreVote | 300‰ | 0.00 | 0.08 (0–4) | 2.31 (0–16) | 2.12 (0–14) |

At 0‰ every writer run was 0 in all four; idle, at 300‰, the plain configuration
had 58.92 unavailable ticks and PreVote 10.68 unconfirmed. With PreVote the
stalled ticks were 1.12, 3.86, 13.76, and 24.90 (k = 10) and 0.07, 0.66, and 2.31
(k = 5, 100–300‰). In a per-tick replay of these runs (not part of the product),
of PreVote's 24.90 stalled ticks at 300‰ (k = 10), 1.04 had no confirmed leader,
2.61 had a write held at the leader for 5 ticks or more, and 21.25 had no such
write. A leader was committing but unconfirmed in 5 runs (7 ticks), all at 300‰
without PreVote and k = 10. The two effects of the client's retry rule, measured by
an independent replay of these runs (plan audit, M1): 9%, 18–19%, 35%, and 46–49%
of the writes took the detour at 50–300‰ (the build audit, counting a first send
to any server but the leader at a tick where a client timer fired before the
hand-over, found 50–52% at 300‰, as 1 − (1 − p)² = 51% predicts; the two counts
agree up to 200‰), and copies were 4%, 9%, 15–16%, and
19–20% of the leader's commits. With PreVote and k = 10, the mean stalled ticks at
100, 200, and 300‰ were 3.86, 13.76, and 24.90 as run; 2.71, 9.54, and 19.13 with
every write handed over before the timers of its tick (no detours); and 6.02,
20.70, and 38.75 with copies not counted. Over 50–300‰ the detours add 30–72% and
the copies remove 18–36%, and the model's ratios at k = 10 (0.77 to 1.07 from 100‰
up) come from their near cancellation.

### Hypotheses, committed before any run

Means are the timeline summary's, over the runs with a value (`…_n`); H0 and H1
have every value. In H6 and H7 a run without a value counts against the hypothesis.

- **H0 (control):** in `exp-0035-load`, the 2000 elections-only runs reproduce
  EXP-0029's committed dataset: the run table's first 2000 rows and the summary's
  first 20 equal `exp-0029-runs.csv` and `exp-0029-summary.csv`; the timeline
  table's first nine columns equal `exp-0029-timeline.csv` and the timeline
  summary's first twenty equal `exp-0029-timeline-summary.csv`; the series rows of
  `available` and `confirmed` equal `exp-0029-series.csv`; `stalled_ticks` and
  `longest_stall` are empty in all 2000 rows; every `committing` sample is 0.00.
  Counterexample: any differing line or cell.
- **H1 (no loss):** at 0‰, `unavailable_ticks`, `unconfirmed_ticks`,
  `stalled_ticks`, and `longest_stall` are 0 in all 800 writer runs (both plans).
  Counterexample: any nonzero or empty value.
- **H2 (load keeps the leader):** with a write every 10 ticks, at 200 and 300‰,
  the mean `unavailable_ticks` is at most two thirds of EXP-0029's committed mean
  (which H0 makes this plan's elections-only mean), in the plain and CheckQuorum
  configurations and in "both" at 300‰ (5 comparisons): at most **10.89** and
  **35.49** (plain, 200 and 300‰), **12.12** and **40.79** (CheckQuorum), and
  **14.71** (both, 300‰); and the mean `unconfirmed_ticks` is at most two thirds of
  EXP-0029's in all four configurations, "both" at 300‰ only (7): at most
  **11.30** and **38.77** (plain), **0.91** and **6.64** (PreVote), **12.55** and
  **43.77** (CheckQuorum), and **19.77** (both, 300‰). The numbers decide; they are
  two thirds of EXP-0029's committed means, rounded to two decimals. Counterexample: one of the 12 means
  above its number. (Development: at most 0.365 of EXP-0029's committed means.)
- **H3 (a confirmed leader that does not commit):** with a write every 10 ticks,
  the mean `stalled_ticks` exceeds the mean `unconfirmed_ticks` by at least **8**
  ticks at 200‰ and at least **12** at 300‰, in each configuration (8
  comparisons). Counterexample: a smaller difference. (Development: 13.65 to 14.39,
  and 21.03 to 25.86.)
- **H4 (lost writes, a rough model):** with PreVote alone and a write every 10
  ticks, the mean `stalled_ticks` lies between 0.5 and 2 times 360·p² at 100, 200,
  and 300‰ (3.6, 14.4, 32.4). The model counts writes lost on their way and leaves
  out the detours and the copies, which push in opposite directions; it claims the
  size within a factor of 2, no more. Counterexample: one of the three outside its
  range. (Development: 1.07, 0.96, 0.77 times.)
- **H5 (writing more often):** at 200 and 300‰, the mean `stalled_ticks` with a
  write every 5 ticks is at most **0.4** times that with a write every 10, in each
  configuration (8 comparisons). Counterexample: a ratio above 0.4. (Development:
  0.05 to 0.17; the mechanism predicts about p², 0.04 to 0.09, for a confirmed
  leader.)
- **H6 (short stalls without elections):** with PreVote alone and a write every 5
  ticks, `longest_stall` is below 20 in at least **97** of the 100 runs at each of
  50, 100, 200, and 300‰. Counterexample: four or more runs of a level at 20 or
  more, or without a value. (Development: 100 of 100 at each; largest 14.)
- **H7 (elections make long stalls):** with a write every 10 ticks at 300‰,
  `longest_stall` is 40 or more in at least **15** of 100 plain runs and in at most
  **10** of 100 PreVote runs (a PreVote run without a value counts among the 10; a
  plain run without one does not count toward the 15). Counterexample: fewer than
  15, or more than 10. (Development: 34 and 2.)

**Exploratory, not hypotheses:** H2's comparisons for "both" at 200‰ (EXP-0029's
3.87 unavailable and 5.27 unconfirmed ticks rest on a few runs; development 0.61
and 0.72); H4's model with a write every 5 ticks at 200 and 300‰ (0.58 and 2.92;
development 1.15 and 0.79 times); the shares of detoured writes and copies,
estimated from a few traced runs; the shape of `committing` over time beside
`available` and `confirmed`; the longest stall with PreVote at 300‰ (k = 10),
traced and explained write by write; whether the plain configuration's stalled
ticks exceed PreVote's by about its unavailable ticks (development, 300‰: 20.95
against 19.44); what CheckQuorum does under load.

## Method and controls

- **Plans:** [exp-0035-load.plan](data/exp-0035-load.plan) (4000 runs) and
  [exp-0035-dense.plan](data/exp-0035-dense.plan) (2000 runs): seeds 101–200,
  jitter 0, loss 0–300‰, `series available`, `confirmed`, `committing`. The
  scripts are in [data](data/).
- **Commands**, from a clean worktree at the pre-registration commit:

  ```sh
  java tools/Chronos.java build
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0035-load.plan OUT
  java -jar build/chronos.jar report docs/06-experiments/data/exp-0035-dense.plan OUT
  ```
  The CSVs are copied into `docs/06-experiments/data/` and committed separately;
  the charts are not committed.
- **H0's check, before any hypothesis is read** (D = `docs/06-experiments/data`):

  ```sh
  diff <(tail -n +2 D/exp-0029-runs.csv) <(tail -n +2 OUT/exp-0035-load-runs.csv | head -n 2001)
  diff <(tail -n +2 D/exp-0029-summary.csv) <(tail -n +2 OUT/exp-0035-load-summary.csv | head -n 21)
  diff <(tail -n +2 D/exp-0029-timeline.csv) <(tail -n +2 OUT/exp-0035-load-timeline.csv | head -n 2001 | cut -d, -f1-9)
  diff <(tail -n +2 D/exp-0029-timeline-summary.csv) <(tail -n +2 OUT/exp-0035-load-timeline-summary.csv | head -n 21 | cut -d, -f1-20)
  diff <(tail -n +2 D/exp-0029-series.csv) <(tail -n +2 OUT/exp-0035-load-series.csv | grep -v ',committing,' | head -n 1641)
  tail -n +3 OUT/exp-0035-load-timeline.csv | head -n 2000 | grep -vc ',,$'                       # 0
  tail -n +3 OUT/exp-0035-load-series.csv | grep '^script:elections-only' | grep ',committing,' | grep -vc ',0.00,0,0$'  # 0
  ```
- **The run:** the plans and these hypotheses are committed and pushed before the
  held-out run.

## Results

Run at `55779a9` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18: 6000
runs. Datasets in [data](data/), committed at `747d7b2`: the runs, summary,
timeline, timeline-summary, and series tables of `exp-0035-load` and
`exp-0035-dense`. H0's commands ran first, before any hypothesis was read.

| Hypothesis | Result |
|---|---|
| H0 control | **Supported:** all five diffs against EXP-0029's committed tables were empty; no stall value in the 2000 elections-only rows; every `committing` sample there 0.00 |
| H1 no loss | **Supported:** all four time metrics 0 in the 800 loss-free writer runs |
| H2 load keeps the leader | **Supported:** all 12 means under their limits; unavailable 3.81 and 23.54 (plain, 200 and 300‰), 3.81 and 27.70 (CheckQuorum), 2.59 (both, 300‰); unconfirmed 3.85 and 24.14 (plain), 0.04 and 0.85 (PreVote), 3.85 and 28.18 (CheckQuorum), 3.37 (both, 300‰) |
| H3 a confirmed leader that does not commit | **Supported:** stalled minus unconfirmed 12.12 to 14.32 at 200‰ (at least 8) and 23.59 to 27.63 at 300‰ (at least 12) |
| H4 lost writes, a rough model | **Supported:** PreVote's stalled ticks 4.56, 12.16, and 24.86 against 3.6, 14.4, and 32.4: 1.27, 0.84, and 0.77 times |
| H5 writing more often | **Supported:** every 5 ticks against every 10, ratios 0.061 to 0.130 (at most 0.4) |
| H6 short stalls without elections | **Supported:** 100 of 100 PreVote runs under 20 at each loss (largest 18) |
| H7 elections make long stalls | **Supported:** 41 plain runs at 40 or more (at least 15); 3 PreVote runs (at most 10) |

**Exploratory** (no prediction):
- **"Both" at 200‰:** 0.00 unavailable and 0.04 unconfirmed ticks with a write
  every 10 ticks, against EXP-0029's 3.87 and 5.27.
- **H4's model with a write every 5 ticks:** 0.92 and 2.71 stalled ticks
  against 360·p⁴ = 0.58 and 2.92 at 200 and 300‰ (1.60 and 0.93 times).
- **Plain against PreVote at 300‰:** 51.77 against 24.86 stalled ticks, a
  difference of 26.91 beside the plain configuration's 23.54 unavailable ticks.

## Analysis and limitations

- **Load kept the leader in place.** A steady client's writes, each one an
  AppendEntries round, made elections rarer: at 300‰ the plain configuration's
  unavailable ticks fell from EXP-0029's 53.23 to 23.54, and with PreVote and
  CheckQuorum from 22.06 to 2.59.
- **A confirmed leader often did not commit.** Stalled ticks exceeded
  unconfirmed ticks by 12 to 14 a run at 200‰ and 24 to 28 at 300‰: a leader
  that hears from a majority can still go a minimum election timeout without
  committing a client's write, because the writes themselves were lost.
- **The loss model held within its factor of 2,** and writing twice as often cut
  stalls to a tenth: a write lost now is followed by another soon.
- **Elections make the long stalls:** 41 plain runs at 300‰ had a stall of 40
  ticks or more, against 3 with PreVote.
- **Limits:** the client's retry rule shapes the load (some writes take a detour
  through a follower, some commit twice; ADR-0031's Limits); one cluster and
  timing, jitter 0, no clock drift; the series tables sample every 10 ticks;
  finite seeded runs are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-26 | `55779a9` | 6000 runs on seeds 101–200; H0–H7 supported |
| 2026-10-24 | — | Planned; hypotheses committed before the first run |

[EXP-0029](EXP-0029-confirmed-under-loss.md) ·
[EXP-0018](EXP-0018-availability-under-loss.md) ·
[ADR-0031](../05-decisions/0031-commands-that-commit.md) ·
[Experiments](index.md)
