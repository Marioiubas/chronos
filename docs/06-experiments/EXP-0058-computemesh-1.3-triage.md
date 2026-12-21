---
title: "EXP-0058 — ComputeMesh 1.3.0-rc.3 campaign (E6): triage of every divergence"
type: experiment
status: verified
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# EXP-0058 — ComputeMesh 1.3.0-rc.3 campaign (E6): triage of every divergence

This is milestone E6 of
[ADR-0053](../05-decisions/0053-computemesh-1.3-differential-campaign.md). Each
divergence that E5 ([EXP-0057](EXP-0057-computemesh-1.3-campaign.md)) found,
and each item carried over from earlier milestones, is sorted into one of
[ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md) §7's
kinds, or into ADR-0053 §3's kind 5. The owner said "start e6".

There are two kinds of evidence, and they are kept apart:

- **Implementation tests.** These ran on the owner's Mac (macOS 26.5.2, arm64)
  and in this Linux container. They are not production observations, and
  their timings are not performance figures.
- **Simulated results.** These are the model predictions of E4 and E5. E6
  changes none of them.

## Question

For each divergence: is it the model, the harness, an under-specified
prediction, a real defect, or a gap in ComputeMesh's documentation? What
evidence decides it?

## What was run in E6 (executed in this milestone)

| Run | Harness | Host | What | Result |
|---|---|---|---|---|
| L1 | `892c6ef` | Linux container | service_stop and replica_stale_report, 1 run each, 2 at once | Every verdict as in E5. s7 `pass`, 0 reused pids. service-stop s5/s8 `pass`, `replica_restarts` 0 |
| M1 | `892c6ef` | Mac, 7 chains in parallel | replica_stale_report 2×5, service_stop 10, replica_crash 2×5, replica_crash_loop 5, replica_unhealthy 5 | Every job exited with status 0. service-stop: s5, s8 and s7 `pass` in 10 of 10 runs. stale-report: s7 `fail` in 4 of 10 runs, 4 reused pids seen. The other scenarios were as in E5 |
| M2 | `371794f` | Mac, the same load | The same jobs | stale-report: s7 `fail` in 2 of 10 runs. The survivor is described below |

- **Commands:** [macos-scripts/](data/exp-0058/macos-scripts/). L1 ran as
  `CHRONOS_RUNS=1 cargo test --release --locked --test differential --
  --ignored --test-threads 2 --exact service_stop replica_stale_report`.
- **Data:** [data/exp-0058/](data/exp-0058/). The observation files are named
  after their job, and each `wave.log` is kept.
- **Not run in E6:** `chronos compare` on these observations; the verdicts
  above were read from the observation files. Also not run: the macOS
  unit-test repeat (E6-8), because the script could not be written to the Mac.

## Harness changes (draft PR Marioiubas/computemesh#17)

- **`892c6ef`: s7 identity.** A check child now counts as alive only while
  its pid names the process first seen with it. Identity is the start time,
  from `/proc` or `ps lstart`.
- **`892c6ef`: stop timing.** A run counts as ended before the stop only if a
  sample taken before the stop was *requested* had already found it gone.
- **`371794f`: diagnostics.** The notes describe each child alive past s7's
  2 s bound: its ppid, pgid, state and command line.

No verdict rule was loosened. ComputeMesh's `src/` is untouched, at
`101532e`. No prediction was changed.

## Triage ([triage.csv](data/exp-0058/triage.csv))

| Id | Finding | Kind | Decided by |
|---|---|---|---|
| E6-1 | cancel-then-worker-kill: h4 and `orphaned_runs` | **3, under-specified prediction** | The model's 1-tick hops make the abort arrive 2 ticks after the cancel, so the kill a tick later always wins. For real, 0 task processes were left before the kill, in 30 of 30 runs. ADR-0053 §4.1 pre-registered this as kind 3 |
| E6-2 | replica-coordinator-restart: s1 `not_exercised` against `pass` | **1, model error** | The model exercises s1 only on `Completed`/`Lost` notes. Replicas ended by a coordinator's death, and placed again, write neither |
| E6-3 | service-stop on macOS: replicas "ended before the stop" | **2, harness error** | Fixed in `892c6ef`: 10 of 10 runs now pass under the same load |
| E6-4 | stale-report on macOS: s7, a check child outlives its check | **Candidate 4, real defect; not confirmed** | See below |
| E6-5 | wrapper kill (EXP-0052): the listener kept serving, with no restart | **Not a divergence: documented** | `run_task` waits for EOF on stdout and stderr. failure-semantics.md: "A task that leaves a daemon running and holding its stdout open keeps the task 'running' until the timeout" |
| E6-6 | D-1: `restarts` omits restarts after a loss or a coordinator restart | **5, documentation divergence** | s8 was predicted `fail` and reproduced on three scenarios, on both platforms |
| E6-7 | D-2: a replica's `attempts` counts clean exits | **5, from reading** | Not exercised by E5 |
| E6-8 | A `src/` unit test fails intermittently on macOS CI | **Outside the campaign** | Not re-run in E6 |

### E6-4 in detail

- **Part of E5's signal was a harness error.** Some sightings were reused
  pids: M1 saw 4 pids that named a later process, and the identity check now
  excludes them.
- **The rest is a real process that outlives its check.** In M1 (4 of 10) and
  M2 (2 of 10), one check child kept its start time for about 155 s, that
  is, until the run's teardown. In M2 it was:

  `ppid 38407 pgid 38407 state S: (sleep)`

  That is the background `sleep 300`. Its parent is its own group leader, the
  check's outer `sh`. The parent's pid was never released, so the leader had
  exited but was **not reaped**. And the group was **not killed**: rc.3's
  `run_check` kills it only after `waitid(WNOWAIT)` returns, or when the
  check future is dropped.
- **Why the E5 cleanup missed it.** macOS `ps` showed the command as
  `(sleep)`, not `sleep 300`. The harness's leftover cleanup matches
  `sleep 300`, so it killed nothing (`leftover_check_processes_killed` is 0).
  The process ended with the run's teardown.
- **Never seen on Linux:** 0 runs in E5's 280 Linux runs, nor in L1. It was
  never seen on macOS without parallel load either: EXP-0057's diagnostic run
  passed.
- **The documentation's promise.** CHANGELOG 1.3.0, CM13-01: "an exec health
  check's whole process tree is ended when the check exits or is abandoned".
  This run contradicts it, on macOS under load, in 6 of 20 runs.
- **Why there is no regression contract yet.** ADR-0052 §7 needs a ComputeMesh
  test that reproduces the defect **without Chronos**. None exists. The
  mechanism is still a hypothesis: a blocked or failed `waitid` while
  tokio's reaper runs, or a starved blocking pool. A flaky test would not be
  a contract.
- **Next steps.** Write a standalone repro (a loop of exec checks with
  background children, under load, on macOS) as a draft for the owner. Then
  it can become the kind-4 contract.

## Answer

- **No confirmed real defect (kind 4).** So, per ADR-0052 §7, no regression
  contract is drafted, and no failing test goes to ComputeMesh.
- **One candidate:** E6-4. It is reported to the owner with its evidence.
- **One harness error was fixed (E6-3).** Part of E6-4 was also a harness
  error, and it was fixed too.
- **One model error is recorded (E6-2), not fixed.** Kind 1 needs a new model
  version, an ADR and a contract.
- **One under-specified prediction is recorded (E6-1).** Its widening needs an
  ADR, because the sweep is defined to vary the seed only.
- **Two documentation divergences go to the owner (E6-6, E6-7).**
- **One earlier observation is closed as documented (E6-5).**

## Limitations

- M1 and M2 are 10 runs each of one scenario, on one Mac. The E6-4 rate
  (6 of 20) is a count, not an estimate.
- E6-4's mechanism is inferred from one process description per failing run
  and from reading `src/service.rs`. Worker logs do not separate failing runs
  from passing ones.
- The observation files of L1, M1 and M2 were not passed through
  `chronos compare`. They differ from E5's only in the verdicts listed above.
- Simulated results, implementation tests and production observations are
  kept separate. Nothing here is operational acceptance evidence, and no
  acceptance pin was touched.
