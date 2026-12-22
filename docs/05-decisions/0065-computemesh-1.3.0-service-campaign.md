---
title: "ADR-0065 — Real runs of the service checks on ComputeMesh 1.3.0"
type: adr
status: accepted
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# ADR-0065 — Real runs of the service checks on ComputeMesh 1.3.0

**Status: accepted 2026-12-22**, with the recommended answer to each of the five
[questions](#questions-for-the-owner). This is step C3 of
[ADR-0064](0064-computemesh-rc9-service-checks.md). All five parts, C3a to C3e, are done;
the result is [EXP-0069](../06-experiments/EXP-0069-computemesh-1.3.0-campaign.md).

## Context

- **What is missing.** s1 to s6 (a service's health, endpoints, backoff and stop) are predicted
  for rc.9 ([EXP-0067](../06-experiments/EXP-0067-computemesh-rc9-m2-predictions.md)). Their only
  real runs were on rc.3 ([EXP-0057](../06-experiments/EXP-0057-computemesh-1.3-campaign.md)).
- **The revision exists.** ADR-0064 sent these runs to 1.3.0 final once it is frozen. The branch
  `candidate/1.3.0` and the tag `v1.3.0` are both `95f7339c7f9099fa372057793c5578b85b93ba39`,
  released on 2026-12-22.
- **The rules are rc.9's.** `git diff e4a7c96 v1.3.0 -- src` (read, not run) changes nothing in
  `coordinator.rs`, `worker.rs`, `persist.rs` or `service.rs`. In the scheduler it changes one
  message and adds a count of ready replicas for services without `--port`. Every scenario here
  has a port.
- **No harness does the whole job:**

| Harness | Runs | Judges s1 to s6 | Judges `s3c` | Can hold a commit |
|---|---|---|---|---|
| ComputeMesh draft PR #17 (Rust) | a build of rc.3 | yes, except s4 | no | no |
| ComputeMesh draft PR #32 (Python) | the released rc.9 binary | no | yes | yes |

### What was checked for this proposal

Read in the source, simulated in a scratch folder (not committed), or read from recorded runs.
No new real run was made.

1. **A disk can be made slow, or made to fail, without touching ComputeMesh.** PR #32 already
   holds SQLite's write lock from another process. ComputeMesh waits 5 s for the lock, then
   tries the batch once more for 5 s. So a short hold makes a commit slow, and a hold of more
   than 10 s makes it fail.
2. **`replica-unhealthy-commit-fails` predicts too little to be worth running.** A quarter of
   its commits fail at random, so the prediction allows 0 to 4 starts and 0 to 3 restarts.
   Almost any real run would agree.
3. **`replica-unhealthy-coordinator-restart` needs no slow disk.** Without its one-second
   commits it predicts the same. Moving its crash or its recovery by one or two ticks changes
   nothing either.
4. **The one-tick race of `replica-coordinator-restart` should not occur in real runs.**
   - In the model, `restarts` is 4 instead of 2 only if the coordinator returns in the very
     tick in which a worker retries: 105, 111, 121, 139 or 173. The scenario returns at 140.
   - Each modelled retry includes network delay, which on one machine is almost nothing. From
     the source, real workers retry 0.5, 1.5, 3.5, 7.5 and 15.5 s after the crash. The
     coordinator returns after 10 s, at least 2.5 s from any of them.
   - The recorded rc.3 runs agree: in 33 runs all 66 second starts came 15.50 to 15.55 s
     after the crash. The retry loop is the same in 1.3.0.
5. **Finding C1-1 is easier to reach than ADR-0064 says.** It needs no held start. If an
   ordinary running replica is stopped and the stop fails to commit, its abort report still
   saves it as `Cancelled`. In simulation, with 40% of commits failing, this happened in 4 of 40 seeds: the service came
   back after a restart with a replica that nothing starts.

## Decision

### 1. The pin

A new name, `computemesh-1.3.0`, with source `95f7339c7f9099fa372057793c5578b85b93ba39` and the
rules of `computemesh-1.3.0-rc.9+m2`. The reading of `e4a7c96..95f7339` is recorded with it.
Every earlier name and file stays as it is.

The harness runs the **published release archives**, never a local build. Before each run it
checks them against `SHA256SUMS` and the `.buildinfo` files on `evidence/release-candidates` at
`aec53a5`. GitHub does not mark the release immutable, so the digests are the pin. It is a
research pin only, not an acceptance or release pin.

### 2. One addition to the model: a held disk

Two fault kinds, `commit-hold` and `commit-release`, accepted under the new name only. While
the disk is held no batch commits. A batch waits 20 ticks (5 s), is tried once more on its own,
and then fails, as `persist.rs` and `storage.rs` do. The same two events exist in the harness as
taking and releasing the lock, so model and real run follow one schedule and nothing is random.

### 3. Scenarios: `rust/differential/1.3.0/`

| Scenarios | Change from today's file |
|---|---|
| rc.3's seven service scenarios | Only the model name |
| rc.9's twelve service scenarios | Only the model name |
| `service-stop-while-held` | The disk is held for 2 s, instead of every commit taking 2 s |
| `replica-unhealthy-coordinator-restart` | Without the slow commits |
| `replica-unhealthy-commit-held` | New, in place of `replica-unhealthy-commit-fails`: one restart's start record fails, once, at a known time |
| `service-stop-not-saved` | New, for C1-1: a running replica, a stop that fails to commit, then a coordinator restart. **s1 is predicted to fail** |

That is 23 scenarios. `replica-unhealthy-commit-fails` stays a simulated scenario under rc.9's
name. The seven batch scenarios are left out: the code that runs them is unchanged since rc.9,
where they were run ten times on each of two hosts
([EXP-0063](../06-experiments/EXP-0063-computemesh-1.3.0-rc.9-campaign.md)).

### 4. The one-tick race: no sweep

`replica-coordinator-restart` keeps its exact prediction, `restarts` = 2. If a real run gives 4,
that is a discrepancy to explain, not to absorb. A sweep would allow 2 to 4, which also lets 3
pass, and finding 4 gives no reason to expect it.

### 5. The harness

A new draft pull request in ComputeMesh, on a new branch from `candidate/1.3.0`. It ports PR
#32's harness and adds:

- **s1, s2, s3, s5 and s6**, judged as PR #17 judges them: from `cmesh ... --json`, the process
  table and marker files. s2 also leaves out the 1 s retry of a start that failed to commit,
  because that is not a backoff.
- **s4 stays `not_observable`.** 1.3.0 logs the reports it accepts, not the ones it refuses.
- **Tests of the judges.** For each check, a hand-made record that breaks the rule must fail.
- **`replica-unhealthy`'s exec check**, from PR #17. PR #32 has only the tcp one.
- **A run that missed its moment is inconclusive**, not a pass: for example, a stop that did
  commit.

ComputeMesh's `src/`, Cargo files and `build.rs` are not touched. The pull request stays a draft
and is never merged by an agent.

### 6. Steps

1. **C3a, Chronos:** the pin, the held disk, the scenarios, the predictions. The predictions are
   committed before any campaign run.
2. **C3b, ComputeMesh draft PR:** the harness and its tests, with one trial run per scenario to
   check the harness. If a trial shows a prediction to be wrong, it is recorded and triaged, not
   edited away.
3. **C3c, Linux:** ten runs of each scenario in GitHub Actions, bundles kept for 90 days. From the
   scenario lengths and the rc.9 campaign, about 5 to 6 hours of job time, run in parallel.
4. **C3d, macOS:** the same runs on the owner's Mac, if question 4 says so.
5. **C3e:** `compare`, triage under [ADR-0052](0052-computemesh-real-system-differential.md) §7,
   and an experiment record.

Each step ends with the usual checks and its own commit. The baseline outputs and EXP-0067's 22
predictions must stay byte for byte.

### 7. If C1-1 is real

The verdict would be `reproduced`: predicted to fail, and failed. It is then a kind 4 result, a
real defect. The next step would be a drafted regression contract, reviewed by ComputeMesh's
maintainer and independently. Whether and how to report it stays the owner's decision. If the
real run passes s1, the model is wrong (kind 1).

## C3a as built

- **The name** `computemesh-1.3.0` has rc.9+m2's rules plus one, `disk_holds`, which lets a
  scenario hold the disk. Every earlier name refuses the two new faults in the words it always
  used, and all 718 baseline outputs are unchanged.
- **The held disk** (`rust/src/computemesh/coordinator.rs`): the persister takes a group and
  waits up to 20 ticks. If that fails, each batch is tried alone, one after the other, for up to
  20 ticks each. A batch queued meanwhile waits for the next group. Every hold needs a release.
  A coordinator that starts or loses power while its disk is held is refused, because what
  ComputeMesh does then is not modeled.
- **One change to a scenario.** `service-stop-while-held` cannot simply hold the disk after the
  service is submitted: on a real machine the submission and the first start record commit
  within milliseconds. So its worker joins only once the disk is held, as in PR #32's harness.
  The disk is held for 3.5 s, and the start record waits a little over 2 s of it.
- **Predictions:** 23, committed before any real run
  ([EXP-0068](../06-experiments/EXP-0068-computemesh-1.3.0-predictions.md)). Nineteen equal
  EXP-0067's. s1 fails only in `service-stop-not-saved`.
- **For C3b:** the prediction of `replica-unhealthy-commit-held` is the same whether or not its
  commit fails, so the harness must find the failure in ComputeMesh's log, or call the run
  inconclusive.

## C3b as built

Draft pull request [computemesh#36](https://github.com/Marioiubas/computemesh/pull/36), branch
`claude/differential-harness-1.3.0` from `95f7339`, commits `53ea6da` and `612c458`. It adds
`tests/differential-1.3.0/` and one workflow, and nothing else.

- **The judges are a file of their own.** `judges.py` reads one plain record and starts nothing.
  So a test can hand it a record that breaks a rule, and a kept run can be judged again. Each of
  24 deliberate faults put into the judges made one of the 42 tests fail.
- **An inconclusive run hands over no results.** Otherwise `compare` could still count its passes.
  A run whose disk was deliberately never held was called inconclusive, and gave no agreement.
- **Four scenarios follow events, not ticks, after their first fault.** For example, the disk is held once
  the health kill is seen. On a real machine that kill comes at a time the schedule cannot fix.
- **Trials.** Each scenario ran once here and once in GitHub Actions
  ([run 51138236922](https://github.com/Marioiubas/computemesh/actions/runs/51138236922), bundles
  until 2027-01-21). No run was inconclusive. In CI: 409 verdicts agree, 3 are reproduced, none is a
  discrepancy, 338 are not observable and 85 not exercised. Outcomes and measurements were the
  same in both places. One run each checks the harness; it is not the campaign.
- **One discrepancy, in the harness (kind 2).** In the first `service-start-fails` trial s1 failed.
  A start that fails within milliseconds is never sampled as `running`, so the judge
  added four short waits into one long one. The wait now begins again at each failed start, with a test on
  each side. The [observation](../06-experiments/data/adr-0065-c3b/service-start-fails-trial-s1-harness-error-observation.json)
  and [record](../06-experiments/data/adr-0065-c3b/service-start-fails-trial-s1-harness-error-record.json)
  that showed it are kept. No prediction was touched.
- **C1-1 happened in both trials** of `service-stop-not-saved`, as predicted
  ([observation](../06-experiments/data/adr-0065-c3b/service-stop-not-saved-ci-trial-observation.json)).
  The stop was answered with an error ("accepted but not persisted"). The replica's row was
  still saved as cancelled, but the job's flag was not. After the restart the service was finished and
  cancelled, and its replica never ran again. For one replica the effect is therefore that a stop
  reported as failed took effect for good.
- **A limit.** In `replica-stale-report` the partition makes the backoff unknown for every replica,
  so s2 is not exercised there and the health kills are not counted, although the model predicts both.

## C3c as run

Ten Linux runs of each scenario on 2026-12-22, at harness commit `4aeee34`
([run 51143115769](https://github.com/Marioiubas/computemesh/actions/runs/51143115769), 23 bundles, kept until 2027-03-22).

- **230 of 230 runs completed**, none inconclusive or failed, all with the released binary
  (`1628cc346ac9…`) on one kind of GitHub runner. Every bundle's hashes match its own list.
- **A first `compare`** with EXP-0068's predictions: 8,350 verdicts, 4,090 agree, 30 reproduced, no
  discrepancy, 3,380 not observable, 850 not exercised.
- **The 30 reproduced failures** are ten each of `h4-no-orphans` in `replica-worker-kill` and
  `service-worker-kill`, and `s1-replicas-stay-up` in `service-stop-not-saved` (C1-1). In all ten C1-1
  runs the stop was answered "accepted but not persisted", the job's flag was not saved, and the
  replica's row was cancelled.
- **Checks on a clean result.** The 230 records all differ. Judging them again gave the same statuses.
  220 restarts after an exit came between 25 ms before and 3.3 s after their backoff; the judge allows 0.3 s before
  and 5.25 s after.
- **No token is in the 1,060 logs.** The matches found were ComputeMesh's own placeholders.

## C3d as run

The same ten runs of each scenario on the owner's Mac on 2026-12-22 (macOS 26.5.2, arm64, 10 cores), at the
same harness commit, with the published macOS binary (`a395a37a9923…`), in four lanes at once.

- **230 of 230 runs completed**, none inconclusive or failed. All 230 records differ, and judging them
  again gave the same statuses.
- **The verdicts are those of Linux**, counted per prediction: 4,090 agree, the same 30 failures
  reproduced (C1-1 in ten of ten), no discrepancy.
- **The machine was busy.** Other work ran beside the campaign, with a load average between 8 and 19. The 220
  restarts judged still came 0.4 to 3.7 s after their backoff, inside the limits. A loaded machine
  makes the runs harsher, not quieter.
- **No token is in the 1,060 logs**, which stay on the Mac with the raw bundles
  (`computemesh/v130-macos`).
- **Archived here**: the 230 observations and their comparisons, in `docs/06-experiments/data/exp-0069/macos/`.
  A second comparison of them on Linux gave the same tables.

## C3e as done

[EXP-0069](../06-experiments/EXP-0069-computemesh-1.3.0-campaign.md) is the record. The Linux
observations are archived beside the macOS ones, and the verdicts of the two hosts are the same line for line.

- **No discrepancy**, so nothing to triage among the 460 runs themselves.
- **C1-1 is kind 4.** ComputeMesh's own document says that a stop whose commit failed "does not
  survive a restart". In 20 of 20 runs it did.
- **The counterexample is saved** as a Chronos contract, `expect=detected`.
- **Later the same day the owner chose to report it.** Draft [computemesh#42](https://github.com/Marioiubas/computemesh/pull/42)
  holds three failing ComputeMesh tests and, in its description, the CodeProof rule of ADR-0052 §7. They show
  that 1.4.0 is affected too, and batch jobs and services with several replicas as well.

## What this would not show

- One host per run, ten runs per scenario. Agreement is evidence for those schedules, not proof.
- Holding SQLite's lock is not a failing disk. It reaches the same code in ComputeMesh, but not a
  full or broken device.
- s4 is not seen from outside.
- Windows is not covered, and its open concern
  ([EXP-0061](../06-experiments/EXP-0061-computemesh-rc9-reconciliation-and-windows.md)) stays open.
- The result is implementation-test evidence. It is not an acceptance verdict and changes no
  acceptance record.
- An independent review of the model and the harness is still needed. ComputeMesh's own provenance
  note also says that this exact revision has had none.

## Alternatives considered

- **Extend PR #17's harness.** Rejected: it builds from source and is tied to rc.3's pin.
- **Extend PR #32 in place.** Rejected: its evidence belongs to rc.9.
- **Run `replica-unhealthy-commit-fails` as it is.** Rejected: see finding 2.
- **Use a fault-injecting filesystem.** Rejected: it needs a new dependency and root, and the lock
  already reaches the code in question.
- **A sweep for the race.** Rejected for now: see §4. If real runs reach the race, a sweep can
  still be proposed, with its own decision.
- **Reuse the name `computemesh-1.3.0-rc.9+m2`.** Rejected: a name is tied to one source revision.

## Questions for the owner

The owner accepted on 2026-12-22 and asked for C3a to start. All five recommended answers apply.

1. **May C3a and C3b start?** Recommended: yes. This allows one new branch and one draft pull
   request in ComputeMesh, holding only the harness and its CI workflow.
2. **May the model get the held disk, and may `replica-unhealthy-commit-held` replace the random
   scenario in the real runs?** Recommended: yes.
3. **Should C1-1 be among the scenarios?** Recommended: yes. It turns a finding from reading into
   a tested one, and commits nobody to reporting it.
4. **Should the Mac runs be included?** Recommended: yes, after Linux. They need the owner's
   machine for a few hours.
5. **Is "no sweep" right for the race?** Recommended: yes.

Accepting this ADR authorizes the steps chosen above and nothing else: no change to
ComputeMesh's source, no merge, and no change to any acceptance record or pin.

## AI assistance

Written by Claude Code. The student should be able to explain why a prediction that allows almost
everything tests nothing, and how a delay in the model created a race that the real system does
not have.
