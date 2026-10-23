---
title: "EXP-0030 — Membership changes recorded in the laboratory, replayed on other seeds"
type: experiment
status: verified
created: 2026-10-23
updated: 2026-10-23
tags: [chronos]
---

# EXP-0030 — Membership changes recorded in the laboratory, replayed on other seeds

## Question and hypothesis

[ADR-0026](../05-decisions/0026-lab-membership-controls.md) lets the
laboratory add a spare and remove a member; its script records each change
with the server it was handed to, as `transfer` does. A script is also a
scenario: a plan can replay it on other seeds and conditions. Two questions:
1. **How literal is a recorded change?** On other seeds another server may
   lead when the script hands the change to the recorded one. How often does
   a recorded change still apply, and does any that applies go wrong?
2. **Does the laboratory path show what EXP-0025 found?** A member removed
   and left running disrupted the cluster without the vote lease; with it, one
   leader held.

**Scenarios:** two lab scripts recorded at seed 0 (five members, the spare n6,
latency 2, timeouts 20–40, heartbeat 8, to t=300), identical but for the vote
lease:

```
t=40 add n1 n6
t=120 remove n1 n2
```

At seed 0, n1 leads from t=27; the addition commits at t=48 and the removal at
t=124 (the `lab-membership` fixture traces the same two changes with the vote
lease, then a third handed to n3, which refuses it as `NOT_LEADER`).

**Mechanisms, derived before the hypotheses:**
- **A change applies only where its recipient leads.** A server that does not
  lead refuses `AddServer` and `RemoveServer` (`NOT_LEADER`, ADR-0021). The
  seed sets each server's election timeouts, so the first leader is n1 in
  about one seed in five, and without faults it keeps leading.
- **A refused change starts nothing:** `membership_changes` counts changes a
  leader started; a refusal is not counted.
- **The removed n2 keeps running** (ADR-0021). Without the vote lease it times
  out, stands with a higher term, and deposes the leader; the others then
  elect again. With the vote lease the others refuse it while they hear from
  their leader.
- **The vote lease does not touch the first election** (nobody has heard from
  a leader yet), nor anything before the removal while n1 leads and no
  follower times out, so both scripts start the same changes at the same
  ticks. Under loss a follower can time out before the removal, and then the
  vote lease changes what follows; at 50‰ no development pair differed.

**Development runs** (seeds 1–100, with the code of the ADR's prototype, and
again, row for row the same, with the echo correction `948ca4c`; not part of
the result): two changes started in 24, 21, and 19 of 100 runs (jitter
0; jitter 1; jitter 1 at 50‰), one in 4 lossy runs, none in the rest; every
started change committed; without the vote lease every run with both changes
had three or four leader terms, with it every loss-free run had one; both
scripts started the same changes, with the same ticks to commit, in all 300
pairs; no violation.

### Hypotheses, committed before any run

- **H0 (safety):** no invariant violation in any of the 600 runs.
- **H1 (nothing half done):** in every run, every change started is
  committed, and none aborts.
- **H2 (literal scripts):** in each of the six combinations of script and
  condition, both changes start in at least 10 and at most 40 of the 100
  runs (the first leader is n1 in about one seed in five); a change that does
  not start was refused.
- **H3 (EXP-0025 through the lab):** without the vote lease, every loss-free
  run in which both changes started has more than one leader term; with the
  vote lease, every loss-free run has exactly one.
- **H4 (the same changes either way):** pairing runs by seed and condition, the
  two scripts start the same number of changes with the same
  `membership_ticks` in all 300 pairs.

## Method and controls

- **Plan:** [exp-0030.plan](data/exp-0030.plan): the two scripts
  ([exp-0030-recorded.script](data/exp-0030-recorded.script),
  [exp-0030-recorded-leasevote.script](data/exp-0030-recorded-leasevote.script)),
  jitter 0 without loss, jitter 1 without loss, and jitter 1 at 50‰, seeds
  101–200, 600 runs, measuring membership.
- **Pairing** uses the run table's identity columns: the seed, jitter, and
  loss.
- **Refusals are not measured directly:** a run's `membership_changes` counts
  the changes a leader started; H2's second half follows from the code
  (ADR-0021's refusal is the only path that starts nothing) and is checked in
  traced runs.
- **The run:** the plan, the scripts, and these hypotheses are committed and
  pushed before the held-out run, which runs from a clean worktree at that
  commit; the datasets are committed separately.

## Results

Run at `478a5d2` from a clean worktree, Temurin 25.0.4.1+1, Linux 6.18: 600
runs. Datasets in [data](data/), committed at `8dcaa4b`:
`exp-0030-runs.csv` and `exp-0030-summary.csv`.

| Hypothesis | Result |
|---|---|
| H0 safety | **Supported:** 0 violations in all 600 runs |
| H1 nothing half done | **Supported:** every started change committed, none aborted |
| H2 literal scripts | **Supported:** both changes started in 22, 21, and 19 of 100 runs (jitter 0; jitter 1; jitter 1 at 50‰), the same for both scripts; one change in 2 lossy runs per script, none in the rest. Every traced run that started fewer than two showed the refusal (below) |
| H3 EXP-0025 through the lab | **Supported:** without the vote lease, the 22 and 21 loss-free runs with both changes had 3 or 4 leader terms (13 and 9 with 3, 8 and 13 with 4); with it, all 200 loss-free runs had one |
| H4 the same changes either way | **Supported:** the same number of changes and the same `membership_ticks` in all 300 pairs |

**What a change cost, in `membership_ticks`** (the sum over a run's
changes): 12 in every run with both changes at jitter 0 (the addition 8
ticks, the removal 4, as at seed 0), 13 to 17 at jitter 1, and 14 to 17 at
50‰.

**The refusals, traced** (`script` on copies of the recorded script with the
run's seed and conditions in the header, after the held-out run):
- seeds 101 (jitter 0) and 103 (jitter 1 at 50‰): n3 and n4 led from t=24 and
  t=25; at t=40 and t=120 n1 refused both changes, `NOT_LEADER`;
- seed 127 at 50‰, one change: n1 was in an election at t=40 and refused the
  addition; it led from t=54, and the removal started at t=120 and committed
  at t=124;
- seed 193 at 50‰, one change: n1 led from t=27 and the addition committed at
  t=50; n4 took over at t=95, and n1 refused the removal at t=120.

**Exploratory:**
- **Under loss** (H3 covers loss-free runs only): of the 19 runs at 50‰ with
  both changes, 17 kept one leader with the vote lease and none without it.
- **The removed server still stood.** With the vote lease the final term
  averaged 6.41 to 6.47 in runs with both changes, against 1.00 to 1.13 in
  runs without a change: n2 timed out and stood again and again after its
  removal, and was never elected.
- **The same seeds:** 18 seeds started both changes in all three conditions,
  so whether n1 leads first depends on the seed's timeouts more than on jitter
  or loss.

## Analysis and limitations

- **A recorded change is literal.** It names the server it was handed to, so
  on another seed it applies only where that server leads at that tick: here
  in about one seed in five, the share of seeds in which n1 is the first
  leader. Every change that did not apply was refused visibly, and nothing was
  left half done. A script records what was done, not what was meant; a script
  meant to add a server on every seed would have to hand the change to
  whoever leads, which ADR-0026 rejected to keep scripts literal.
- **The laboratory path shows EXP-0025's finding.** A member removed and left
  running deposed the leader two or three times in every loss-free run
  without the vote lease, and never with it. The vote lease changes nothing
  before the removal in a loss-free run, so the two scripts are paired run for
  run.
- **Limits:** one pair of scripts, one cluster and timing, one recipient (n1),
  three conditions; refusals are counted from traces of four runs, not from a
  metric; no client load; finite seeded runs are evidence, not proof.

## Run history

| Date | Revision | Outcome |
|---|---|---|
| 2026-10-23 | `478a5d2` | 600 runs on seeds 101–200; H0–H4 supported |

[EXP-0025](EXP-0025-membership-changes.md) ·
[ADR-0026](../05-decisions/0026-lab-membership-controls.md) ·
[Experiments](index.md)
