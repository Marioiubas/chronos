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
| R1 | `4dee6b2` (old identity rule) | Linux container | The standalone test `tests/check_tree.rs`, 60 s, 8 load threads | `fail`: 5 of 204 children past the bound, all of them other processes |
| R2 | `4dee6b2` | Linux container | The same test | `pass`: 0 of 204, with 183 175 load processes |
| M3 | `4dee6b2` | Mac, the E5 load **plus** the test for 600 s | The M1 jobs, and the test | Overloaded and confounded. service-stop stopped on "database or disk is full". s5 failed in 5 of 15 runs. s7 passed in 10 of 10. The test flagged 1 of 1882 (below). Not classified |
| M4 | `4dee6b2` | Mac, the E5 load only | The M1 jobs | Every job passed. s7, s5 and service-stop passed everywhere, and s8 failed where predicted (D-1) |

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
| E6-4 | stale-report on macOS: s7, a check child seen alive about 155 s | **2, harness error** | Fi### E6-4 in detail

E6-4 is a harness error. Two earlier readings of it were wrong, and both are
corrected here.

- **What the harness did.** From `892c6ef` on, a check child's identity, its
  start time, was taken at **whichever** sample first found its pid alive. A
  child gone before its first sample had no identity. If, once the pids
  wrapped, any later process got the same pid, that process became the
  child. The wrap takes about 150 s on macOS under this load.
- **What the survivor really was.** M2 recorded `ppid 38407 pgid 38407 state
  S: (sleep)`. This note first read that as a check's `sleep` under an
  unreaped check shell, and that reading was wrong. It is the pattern of a
  replica's `sleep 100000` under its own live shell, the task's group
  leader. R1 shows the same thing on Linux: under the old rule, one
  "survivor" was `ppid 14723 pgid 14723 state S: sleep 100000`. The other
  four were the test's own load processes and the test binary.
- **The fix (`4dee6b2`).** The identity is taken at the first sample after
  the pid was read, or never.
- **The fix, tested.**
  - M4: macOS under the E5 load, 10 of 10 runs pass.
  - R2: Linux, 0 of 204, under heavier churn.
- **The standalone test `tests/check_tree.rs`.** It is on #17 and needs
  nothing from Chronos: a real coordinator and worker, an exec check that
  starts a background child, and failing checks that restart replicas.
  Process churn supplies the load. It asserts CM13-01 directly. It is
  `#[ignore]`d: it runs for minutes, and its bound depends on the load.
- **M3, 600 s on macOS with the E5 jobs alongside: 1 of 1882 children
  flagged.** It was alive 3.5 s after first seen, and last seen as `ppid 1
  pgid 64468 state ?E: (bash)`. That is a check's shell in the middle of
  exiting, after its group was signalled, in a wave that overloaded the
  machine. This is the 2 s bound meeting extreme load, not a process that
  survived its check.
- **E5's 10 of 10 failures at `ab4f82b`** came from the same family of error,
  with no identity check at all. A pid was "alive" whenever any process held
  it.

in E5's 280 Linux runs, nor in L1. It was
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

- **No real defect (kind 4).** So, per ADR-0052 §7, no regression contract
  is drafted, and no failing test goes to ComputeMesh.
- **Two harness errors were fixed:** E6-3 in `892c6ef`, and E6-4 in
  `4dee6b2`. E6-4 was first taken for a candidate defect, and the standalone
  test showed it was not.
- **One model error is recorded (E6-2), not fixed.** Kind 1 needs a new model
  version, an ADR and a contract. *Later (2026-12-21):* it was fixed under
  `computemesh-1.3.0-rc.3+m2`
  ([ADR-0054](../05-decisions/0054-computemesh-rc3-model-revision-2.md),
  [EXP-0059](EXP-0059-computemesh-rc3-m2.md)). This triage is left as it was
  run.
- **One under-specified prediction is recorded (E6-1).** Its widening needs an
  ADR, because the sweep is defined to vary the seed only. That is now done
  under [ADR-0055](../05-decisions/0055-computemesh-cancel-kill-sweep.md): a
  reviewed sweep file moves the kill by one tick, and a guard scenario keeps h4
  strict ([EXP-0060](EXP-0060-computemesh-cancel-kill-sweep.md)).
- **Two documentation divergences go to the owner (E6-6, E6-7).**
- **One earlier observation is closed as documented (E6-5).**

## Limitations

- M1 and M2 are 10 runs each of one scenario, on one Mac. The E6-4 rate
  (6 of 20) is a count, not an estimate.
- E6-4's explanation rests on the process descriptions (M2 and R1), on the
  fixed harness passing (M4 and R2), and on reading the harness code.
  Observation files carry no pids, so the earlier runs cannot be re-judged
  pid by pid.
- M3 was overloaded: the E5 jobs plus the test's churn, with a "database or
  disk is full" error from a coordinator. The disk had 29 GB free
  afterwards. Its s5 failures were not explained, and M4, with the E5 load
  alone, did not show them.
- The observation files of L1, M1 and M2 were not passed through
  `chronos compare`. They differ from E5's only in the verdicts listed above.
- Simulated results, implementation tests and production observations are
  kept separate. Nothing here is operational acceptance evidence, and no
  acceptance pin was touched.
