---
title: "EXP-0069 — Service checks on the released ComputeMesh 1.3.0: 23 scenarios, ten real runs each on Linux and macOS"
type: experiment
status: verified
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# EXP-0069 — Service checks on the released ComputeMesh 1.3.0: 23 scenarios, ten real runs each on Linux and macOS

## Question

Do real runs of ComputeMesh 1.3.0 behave as
[EXP-0068](EXP-0068-computemesh-1.3.0-predictions.md) predicted, for a service's health,
endpoints, backoff, restart count and stop? In particular, does finding C1-1, so far read in the
source and simulated, happen on the real program?

A counterexample is any `discrepancy` verdict.

## Corrections, 2026-12-24

From the [AI review](ai-review-computemesh-services.md). No run and no verdict changes.

- **The 460 runs are 23 results on two hosts.** All ten runs of a scenario gave the same. Most scenarios had been seen on earlier candidates; four are new
  ([EXP-0068](EXP-0068-computemesh-1.3.0-predictions.md)).
- **Of the 4,090 "agree" per host, 1,030 are checks,** 230 are outcomes and 2,830 are measurements, some of them the same fact twice. 14 of the 23 properties are never observable, not only s4.
- **s3 and s5 see less than their names say.** s3 compares ComputeMesh's own answers and connects to no endpoint. s5 misses a kill that comes one failed check late, and does not ask that a
  failing replica is shown `unhealthy`.
- **An inconclusive run can hide a violation.** No run here was inconclusive.
- **Real health kills happened in four scenarios, all with an exec check:** `replica-stale-report` has nine per run. The sentence below says three, "exec or tcp".
- **"24 of 24 deliberate faults"** were faults in the judges, not in ComputeMesh.

## Kinds of result

- **Simulated:** the predictions, and the saved counterexample below.
- **Implementation tests:** the 460 observed runs, 230 on GitHub-hosted Linux machines and 230 on
  the owner's Mac.
- **Not here:** production observations, performance results, or an acceptance verdict.

## Setup

| Item | Value |
|---|---|
| System | ComputeMesh `v1.3.0`, `95f7339c7f9099fa372057793c5578b85b93ba39`, the published archives, checked against the digests on `evidence/release-candidates` at `aec53a5` |
| Binaries | Linux x86_64 `1628cc346ac9…`, macOS arm64 `a395a37a9923…` |
| Harness | `tests/differential-1.3.0` at `4aeee34`, draft [computemesh#36](https://github.com/Marioiubas/computemesh/pull/36); `src/` unchanged |
| Linux | workflow run 51143115769, ubuntu-22.04, one job per scenario, 23 of 23 green |
| macOS | 26.5.2, arm64, 10 cores, four lanes at once beside other work (load average 8 to 19) |
| Chronos | Linux verdicts: `917e09f`, Rust 1.97.0. macOS verdicts: `d187359`, Rust 1.100.1. Clean trees, the same `sources=` hash |
| Predictions fixed first | yes, before any real run ([ADR-0065](../05-decisions/0065-computemesh-1.3.0-service-campaign.md)); `compare` refuses a scenario file with another hash |

From the repository root, for each scenario `S` and host `H`, with
`D=docs/06-experiments/data/exp-0069`:

```sh
chronos compare docs/06-experiments/data/exp-0068/predictions/S-prediction.json \
    $D/H/observations/S/run-*.json $D/H/differentials
```

## Results

**All 460 runs completed; none was inconclusive.** The two hosts gave the same verdicts, line
for line. Each host has 8,350:

| Verdict | Count | Meaning |
|---|---|---|
| agree | 4,090 | observed as predicted |
| reproduced | 30 | a predicted failure was observed |
| discrepancy | 0 | |
| not_observable | 3,380 | it cannot be seen from outside the binary |
| not_exercised | 850 | the run does not reach it |

**What was judged**, in runs per host (of 230):

| Check | pass | fail | not exercised | not observable |
|---|---|---|---|---|
| s1, replicas stay up | 210 | 10 | 10 | |
| s2, restart backoff | 100 | | 130 | |
| s3, only ready endpoints | 230 | | | |
| `s3c`, restart count in its bound | 230 | | | |
| s4, refused reports | | | | 230 |
| s5, health kills | 60 | | 10 | 160 |
| s6, a stop stops the service | 60 | | 170 | |
| `i7`, no requeue after a stop | 60 | | 170 | |
| `h3`, acknowledged work survives | 60 | | 170 | |
| `h4`, no orphans (hypothesis) | 20 | 20 | 190 | |

**Every scenario gave one result in all twenty runs:**

| Scenario | Outcome | Starts | Restarts counted | Note |
|---|---|---|---|---|
| `replica-crash` | 2 run | 3 | 1 | |
| `replica-crash-loop` | waits | 9 | 9 | |
| `replica-coordinator-restart` | 2 run | 4 | 2 | never the one-tick race of ADR-0065 §4 |
| `replica-stale-report` | 2 run | 11 | 9 | |
| `replica-unhealthy` | runs | 4 | 3 | 3 health kills |
| `replica-unhealthy-commit-held` | runs | 2 | 1 | 1 health kill, one start record failed |
| `replica-unhealthy-coordinator-restart` | runs | 2 | 1 | 1 health kill |
| `replica-worker-kill` | 2 run | 3 | 1 | 1 orphan |
| `service-commit-fails` | 2 run | 4 | 2 | |
| `service-coordinator-kill-after-commit` | runs | 2 | 1 | |
| `service-coordinator-kill-before-commit` | runs | 1 | 0 | |
| `service-coordinator-kill-before-start` | runs | 1 | 1 | one restart for a start that never ran, as documented |
| `service-replica-exit` | 2 run | 4 | 2 | |
| `service-start-fails` | runs | 1 | 0 | |
| `service-stop` | 2 stopped | 2 | 0 | |
| `service-stop-during-backoff` | stopped | 3 | 3 | |
| `service-stop-not-saved` | stopped | 1 | 0 | C1-1, below |
| `service-stop-while-held` | stopped | 0 | 0 | |
| `service-stop-while-running` | stopped | 3 | 2 | |
| `service-two-replicas-backoff` | 2 stopped | 6 | 6 | |
| `service-worker-kill` | runs | 2 | 1 | 1 orphan |
| `service-worker-kill-before-start` | runs | 1 | 1 | as above |
| `service-worker-kill-while-committing` | runs | 1 | 0 | |

**Checks on a result this clean.** The 230 records on each host all differ. Judging them again
gave the same statuses. The 220 restarts judged per host came between 25 ms before and 3.7 s after their
backoff; the judge allows 0.3 s before and 5.25 s after. In C3b, 24 of 24 deliberate faults in the
judges were caught by their tests.

## Triage (ADR-0052 §7)

No campaign run disagreed with its prediction, so there is no discrepancy to triage. One
trial before the campaign did, a harness error (kind 2), fixed and recorded in ADR-0065. The
reproduced failures and the gaps are gone through here instead.

### C1-1: a stop reported as not saved still takes effect for good (kind 4)

**What happened, in 20 of 20 runs of `service-stop-not-saved`:**

1. The service runs. SQLite's write lock is held, and the user stops the service.
2. ComputeMesh stops the replica at once. After two waits of 5 s it answers
   `accepted but not persisted: … database is locked`, exit 1.
3. The lock is released. The replica's end is saved as `cancelled`. The job's own cancelled
   mark is still not saved.
4. The coordinator is killed and restarted. The service is listed as finished and cancelled.
   Nothing starts its replica again.

**Why it is kind 4.** `docs/failure-semantics.md` at `v1.3.0` says about a stop whose commit
fails: "the cancel does not survive a restart". Here it did. Code and document disagree, and either could be the
one to change: save both or neither, or document what happens. That is for ComputeMesh's
maintainer.

**How serious it is.** It needs storage that fails for more than 10 s at the moment of a stop
and works again before the restart. The user wanted the stop, so with one replica the harm is
a wrong message and a stored state that contradicts itself. The worse form, a service that comes
back with some of its replicas missing, follows from the source and was simulated (ADR-0064).
No run of this campaign shows it. Batch tasks may be affected the same way; here that was only
read. Both were shown afterwards, on the real program ("Reported", below).

**What is kept.** The counterexample is saved as a Chronos contract, `expect=detected`, in
[`data/exp-0069/c1-1/`](data/exp-0069/c1-1/contract/contract.json): the checker must go on finding this failure
under `computemesh-1.3.0`. `contract-check` met it, 1 of 1. As a control, the same scenario
without the held disk passes s1, and `contract` refuses to save it.

**Reported.** The owner chose to report it. Draft [computemesh#42](https://github.com/Marioiubas/computemesh/pull/42) adds three tests
that run a real coordinator and worker without Chronos, and all three fail:

| Test: after a cancel that did not commit, and a restart | Expected | Seen |
|---|---|---|
| a service with one replica | runs again | finished and cancelled |
| a service with one replica running and one waiting | 2 of 2 replicas | 1 of 2 |
| a batch job with one task running and two waiting | 3 succeed | 2 succeed, 1 cancelled, job `finished` |

- They fail on `main` at `ef0f68f` (1.4.0) in five of five rounds, and on `v1.3.0` in one round. The rest
  of ComputeMesh's suite passes on that `main`.
- **They can pass.** With a one-line trial change, which saves a cancelled task as pending, they passed in five of
  five rounds. It was never pushed, reviewed or run against the full suite, and is not a proposed fix.
- **The CodeProof rule** requires all three tests to pass. CodeProof 0.34.0 blocks `main` with the
  tests, accepts the trial change, and blocks when the tests are missing. A first version, which mapped the
  tests to source files, blocked the trial change too, because of unrelated findings in those files; it was dropped.
  The rule is in the pull request's description, not a file there, because it should not sit beside the change it judges.
- All of this ran on Linux. The outputs, the rule and the trial change are in
  [`data/exp-0069/c1-1/computemesh/`](data/exp-0069/c1-1/computemesh/gate.txt).

**What is open.** ComputeMesh's maintainer decides whether the code or the document changes. The tests
check the document as it is now, so if the document changes, they must too. The tests and the triage need an independent review.

### The other reproduced failure: `h4-no-orphans`

After a worker's SIGKILL its replica's process keeps running, in `replica-worker-kill` and
`service-worker-kill`. ComputeMesh documents this. It is a hypothesis, not a promise, and
not new.

### Two checks the model reaches and the real runs do not

- **s2 in `replica-stale-report`.** The partition hides when each backoff began, so
  the harness declines to judge. Its health kills are not counted for the same reason.
- **`h4` in `service-stop-while-held`.** No replica process ever starts, so there is nothing
  that could be orphaned. The model's pass there is an empty one.

## What this supports, and what it does not

- For these 23 schedules, the released 1.3.0 on Linux x86_64 and macOS arm64 does what
  `computemesh-1.3.0` predicts, including the one failure it predicts.
- Ten identical runs on each of two hosts are evidence, not proof. They repeat one schedule
  each and do not search for others.
- **40% of the verdicts are `not_observable`**, all of s4 among them. Two hosts agreeing says nothing
  about those.
- **Real health kills happened in three scenarios only**, with an exec or tcp check. The other
  s5 passes are runs in which nothing should be killed and nothing was.
- `service-commit-fails` predicts a wide range (0 to 4 starts), so its agreement is weak.
- A held lock is not a full or broken disk.
- Windows was not run, and its open concern
  ([EXP-0061](EXP-0061-computemesh-rc9-reconciliation-and-windows.md)) is untouched.
- The model, the harness and this triage were written by the same AI assistant. An independent review of
  all three is still needed. This is not an acceptance verdict.

## Data

In `data/exp-0069/`: `linux/` and `macos/`, each with `observations/` (230 files), `differentials/`
and `compare.out`; `linux/artifacts.tsv`, the CI artifacts' ids and digests; and `c1-1/`. All 46
`compare` manifests verify.

The full bundles hold logs and are not committed. All 23 Linux archives match GitHub's digests and
expire on 2027-03-22. The macOS bundles are only on the owner's Mac.

**Fixed in ComputeMesh, 2026-12-23.** The maintainer changed the code in [`c5da8ee`](https://github.com/Marioiubas/computemesh/commit/c5da8ee670f34694161bb7f391c5d18aa6f0e460): after a restart, tasks that
such a cancel stopped run again, and a replica that had started counts a restart. The commit takes over the three tests, makes the
first stricter and adds two. The three tests as reported pass on it, unchanged, in one run on Linux. The fix is on `main` and in no
release yet. No campaign has run on it, and `computemesh-1.3.0` still describes 1.3.0, which has the defect.

## Run history

- 2026-12-22, `53ea6da` and `612c458`: trials, one run per scenario; not counted here.
- 2026-12-22, run 51143115769 at `4aeee34`: 230 Linux runs.
- 2026-12-22, the owner's Mac at `4aeee34`: 7 trial runs, not counted; then 230 runs.
- 2026-12-22, C1-1's own tests in ComputeMesh, on Linux: `main` at `ef0f68f`, `v1.3.0`, and the trial change.
- 2026-12-23, the same three tests on `c5da8ee`, on Linux: all pass.

**Added 2027-01-02:** exit codes were not compared here. In 120 of the compared runs a job ended and the prediction names its exit code, but the harness does not write exit codes ([EXP-0124](EXP-0124-what-campaigns-passed-over.md)).

## AI assistance

Written by Claude Code. The student should be able to explain why a run with no discrepancy can still
contain a defect, and why two platforms agreeing does not test what neither can observe.
