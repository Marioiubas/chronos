---
title: "EXP-0029 — A confirmed leader under message loss"
type: experiment
status: verified
created: 2026-10-23
updated: 2026-10-23
tags: [chronos]
---

# EXP-0029 — A confirmed leader under message loss

## Question and hypothesis

EXP-0018 measured how long a cluster had no available leader under message
loss, and found that with PreVote there was an available leader at every tick
after the first, up to 300‰. Its own limit: `available` sees partitions, not
loss, so a leader whose messages are lost still counts.
[ADR-0025](../05-decisions/0025-confirmed-leader-under-loss.md) adds
`confirmed`: the available leader has heard, within the minimum election
timeout (20 ticks here), from members that with itself are a majority, by
replies and granted votes delivered in its term. Two questions:
1. **How much of "available" under loss is confirmed?** At each loss level and
   in each configuration, how many ticks have an available leader that has not
   heard from a majority lately?
2. **Does the picture of PreVote and CheckQuorum change?** Does PreVote still
   keep the cluster better off than the plain configuration once availability
   needs confirmation, and what does CheckQuorum do to the gap between the two
   measures?

**Scenarios:** the four elections-only scripts of EXP-0016 and EXP-0018 (no
faults and no commands, only message loss, run to t=400): five servers,
latency 2, election timeout 20–40, heartbeat 8; plain, PreVote, CheckQuorum,
and both.

**Mechanisms, derived before the hypotheses:**
- **Without loss** every heartbeat is answered: each follower's reply reaches
  the leader every 8 ticks, well inside the 20-tick window, and the votes that
  elect a leader confirm it at once. `confirmed` equals `available`.
- **Under loss** a reply arrives only if both the heartbeat and the reply get
  through: with probability 0.81, 0.64, and 0.49 at 100, 200, and 300‰. A
  20-tick window holds two or three rounds. Unconfirmed needs three of the
  four followers silent for the whole window. Roughly, per window: 1.5 × 10⁻⁵
  at 100‰, 0.002 at 200‰, and 0.02 at 300‰; with about 50 windows a run, a gap
  is very rare at 100‰, occasional at 200‰, and common at 300‰.
- **Without PreVote** a follower that hears nothing for its election timeout
  starts an election with a higher term. The leader is then not available
  either, and the tick counts in both measures. **With PreVote** that follower
  only asks for pre-votes, which the others refuse while they still hear from
  the leader. No term rises, the leader stays available, and the silence shows
  only in `confirmed`.
- **CheckQuorum** steps a leader down when a check finds no majority heard
  since the last one. A leader long unconfirmed is then replaced; the ticks
  until a new leader count as unavailable in both measures, so the gap between
  the two measures shrinks.
- **One measure never undercounts the other.** `confirmed` is never above
  `available`. The only way `unconfirmed_ticks` could be below
  `unavailable_ticks` is a first leader that is available before it is first
  confirmed, and unavailable in between: its votes older than the window when
  it wins, and its term overtaken before any reply. Development runs never
  showed it.

**Development runs** (seeds 1–100, at `eaf8398` and its prototype; not part of
the result): `unconfirmed_ticks` equalled `unavailable_ticks` in every run at
0, 50, and 100‰; at 200‰ it was larger in 24 runs of each configuration, at
300‰ in 70 (plain), 90 (PreVote), 67 (CheckQuorum), and 88 (both). PreVote
alone had no unavailable tick at any level, and at 300‰ a mean of 10.68
unconfirmed ticks (0–48), against 63.64 for the plain configuration.

### Hypotheses, committed before any run

- **H1 (no loss):** at 0‰, `unavailable_ticks` and `unconfirmed_ticks` are 0
  in all 400 runs.
- **H2 (light loss):** at 50 and 100‰, `unconfirmed_ticks` equals
  `unavailable_ticks` in at least 98 of the 100 runs of each configuration
  (eight groups).
- **H3 (PreVote hides loss from `available`):** with PreVote alone,
  `unavailable_ticks` is 0 in all 500 runs; at 300‰ `unconfirmed_ticks` is
  above 0 in at least 75 of 100 runs, with a mean between 5 and 20.
- **H4 (PreVote still helps):** at 200 and 300‰, the mean `unconfirmed_ticks`
  of PreVote alone is below half that of the plain configuration.
- **H5 (never below):** `unconfirmed_ticks` is at least `unavailable_ticks`
  in all 2000 runs.
- **H6 (CheckQuorum narrows the gap):** at 300‰, pairing runs by seed, the
  gap (`unconfirmed_ticks` minus `unavailable_ticks`) is smaller with
  CheckQuorum than without in more than twice as many pairs as it is larger,
  both without PreVote (plain against CheckQuorum) and with it (PreVote
  against both). Development: 14 against 3, and 26 against 3.

**Exploratory, not hypotheses:** the shape of the `confirmed` series over time
at 300‰; the longest unconfirmed stretch of a run, traced in a few runs; how
the gap with PreVote compares with CheckQuorum's window of 20 to 40 ticks.

## Method and controls

- **Plan:** [exp-0029.plan](data/exp-0029.plan): the four scripts, loss 0, 50,
  100, 200, and 300‰ at jitter 0, seeds 101–200, 2000 runs, with
  `series available` and `series confirmed`.
- **Pairing** uses the timeline table's identity columns: the seed and the
  loss, across the four scripts. A script's own seed sets the same loss draws
  in every configuration until their behaviors part.
- **Control:** `available` is unchanged by ADR-0025; EXP-0018's datasets, on
  seeds 1–30, regenerate unchanged at the run's revision.
- **The run:** the plan and these hypotheses are committed and pushed before
  the held-out run. The run is from a clean worktree at that commit, and the
  datasets are committed separately.

## Results

Run at `3d3d029` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18: 2000
runs in about 3 seconds. Datasets in [data](data/), committed at `513914e`:
`exp-0029-runs.csv`, `exp-0029-summary.csv`, `exp-0029-timeline.csv`,
`exp-0029-timeline-summary.csv`, and `exp-0029-series.csv`. Every run had a
first available and a first confirmed leader, so `unavailable_ticks` and
`unconfirmed_ticks` are never missing; `settled_tick` is missing in 55 runs,
which had no available leader at t=400.

| Hypothesis | Result |
|---|---|
| H1 no loss | **Supported:** `unavailable_ticks` and `unconfirmed_ticks` 0 in all 400 runs |
| H2 light loss | **Supported:** equal in 100 of 100 runs per configuration at 50‰, and 99 of 100 at 100‰ |
| H3 PreVote hides loss | **Supported:** no unavailable tick in all 500 PreVote runs; at 300‰ unconfirmed ticks in 85 of 100 runs, mean 9.96 (0–44) |
| H4 PreVote still helps | **Supported:** mean `unconfirmed_ticks` 1.36 against 16.95 at 200‰ (0.08 times), 9.96 against 58.15 at 300‰ (0.17 times) |
| H5 never below | **Supported:** `unconfirmed_ticks` ≥ `unavailable_ticks` in all 2000 runs |
| H6 CheckQuorum narrows the gap | **Supported:** at 300‰ the gap was smaller with CheckQuorum in 12 pairs and larger in 5 (plain), smaller in 26 and larger in 2 (with PreVote) |

**Means at 200 and 300‰** (100 runs each), `unavailable_ticks` and
`unconfirmed_ticks`, with the runs whose gap is above 0:

| Loss | Configuration | Unavailable | Unconfirmed | Runs with a gap | Largest gap |
|---|---|---|---|---|---|
| 200‰ | plain | 16.34 | 16.95 | 16 | 4 |
| 200‰ | PreVote | 0.00 | 1.36 | 29 | 8 |
| 200‰ | CheckQuorum | 18.18 | 18.83 | 17 | 4 |
| 200‰ | both | 3.87 | 5.27 | 29 | 8 |
| 300‰ | plain | 53.23 | 58.15 | 64 | 25 |
| 300‰ | PreVote | 0.00 | 9.96 | 85 | 44 |
| 300‰ | CheckQuorum | 61.19 | 65.65 | 63 | 23 |
| 300‰ | both | 22.06 | 29.65 | 85 | 24 |

**Exploratory:**
- **The gap at 100‰** was one run per configuration, 4 ticks each: seed 125
  in the two configurations without PreVote, seed 121 in the two with it.
  Seed 125, traced: leader n5 last heard from n3 and n4 at t=153; in the
  rounds of t=157 and t=165 five of the eight heartbeats and replies to the
  four followers were lost, so from t=173 only n1's reply of t=169 was within
  the window. The replies to the round of t=173 ended the stretch at t=177. No
  follower timed out, so the leader stayed available.
- **The longest PreVote run** (seed 155 at 300‰, 44 unconfirmed ticks) had
  five stretches, of 12, 12, 4, 12, and 4 ticks, each ended by the replies to
  the next heartbeat round. No stretch reached the 20 to 40 ticks after which
  CheckQuorum would step down.
- **An independent check.** A script that reads only the printed traces of
  these three runs, and replays deliveries and states by the ADR's rule,
  computed the same values (0 and 4, 0 and 4, 0 and 44).
- **The series at 300‰,** from t=100 on (means of the sampled ticks):
  `available` 0.836 and `confirmed` 0.823 (plain), 0.985 and 0.956 (PreVote),
  0.809 and 0.796 (CheckQuorum), 0.914 and 0.892 (both). Values below 1 with
  PreVote come from runs whose first leader was elected late; before it both
  series are 0, and neither time metric counts those ticks.

## Analysis and limitations

- **Up to 100‰, `available` was nearly enough.** A leader loses confirmation
  only if three of four followers stay silent for a whole window, which at
  100‰ happened once in 100 runs per configuration, for 4 ticks.
- **PreVote's perfect availability was partly an artifact of the measure.**
  EXP-0018 found an available leader at every tick with PreVote; here 85 of
  100 runs at 300‰ had ticks in which that leader had not heard from a
  majority for 20 ticks, about 10 ticks a run. PreVote keeps the leader from
  being deposed; it cannot make its heartbeats arrive.
- **PreVote still helps a great deal.** Against the plain configuration it
  cut the unconfirmed ticks to 0.08 and 0.17 times at 200 and 300‰. The ranking
  of EXP-0018 holds under the stricter measure.
- **CheckQuorum narrows the gap** by stepping down leaders that stay
  unconfirmed, at the cost of more unavailable ticks, as EXP-0016 and EXP-0018
  found. Without PreVote the effect was small (12 against 5 pairs), with it
  clear (26 against 2).
- **Limits:**
  - "confirmed" means replies arrived, not that a command could commit; these
    runs have no client load, so nothing was waiting to commit;
  - one cluster size, one timing, jitter 0, loss up to 300‰, and the same four
    scripts as EXP-0018;
  - the window is the minimum election timeout; another window would move the
    numbers;
  - finite seeded runs are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-23 | `3d3d029` | 2000 runs on the held-out seeds 101–200: H1–H6 supported. Up to 100‰ `confirmed` equals `available` in at least 99 of 100 runs; with PreVote at 300‰ the leader is never deposed but goes unconfirmed in 85 of 100 runs, about 10 ticks a run |

[EXP-0018](EXP-0018-availability-under-loss.md) ·
[ADR-0025](../05-decisions/0025-confirmed-leader-under-loss.md) ·
[Experiments](index.md)
