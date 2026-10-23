---
title: "EXP-0030 — Membership changes recorded in the laboratory, replayed on other seeds"
type: experiment
status: planned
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

Not run yet.

## Run history

| Date | Revision | Outcome |
|---|---|---|

[EXP-0025](EXP-0025-membership-changes.md) ·
[ADR-0026](../05-decisions/0026-lab-membership-controls.md) ·
[Experiments](index.md)
