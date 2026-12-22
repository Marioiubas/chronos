---
title: "ADR-0064 — The service checks s1 to s6 for ComputeMesh 1.3.0-rc.9 (model revision 2)"
type: adr
status: accepted
created: 2026-12-22
updated: 2026-12-22
tags: [chronos]
---

# ADR-0064 — The service checks s1 to s6 for ComputeMesh 1.3.0-rc.9 (model revision 2)

**Status: accepted 2026-12-22** by the owner, with both recommended answers: the real runs
of s1 to s6 go to ComputeMesh 1.3.0 final once it is frozen as a candidate, under its own
pin and ADR, and s8 is left out under the new name. C1 is built ([below](#c1-as-built)).
C2 is built. C3 is not authorized yet.

## Context

- **What is missing.** rc.3's model checks a service's health, endpoints, backoff and
  stop (s1 to s6). rc.9's checks only what `restarts` counts (`s3c-restart-bound`).
  [ADR-0063](0063-one-computemesh-services-model.md) put both in one model and left
  joining them to this ADR.
- **The rc.9 code allows it.** Compared `101532e` (rc.3) with `e4a7c96` (rc.9):
  - `src/service.rs`, `set_replica_status` and `restart_backoff` are identical;
  - what changed around them is what ADR-0063's rule table already has: held starts,
    counted losses, and attempts that never started.
- **ComputeMesh has moved on.** After rc.9 came rc.10, rc.11 and, on `rc/1.3`,
  `95f7339` "1.3.0: final revision". It is not a frozen candidate or a tag yet. For
  services, the source differs from rc.9 in one place: a service without `--port` now
  counts its ready replicas. The three items above are still identical.

### What a trial showed

The design was tried in a scratch copy that is not committed. All results are
simulated, 20 seeds per scenario. Adding only a table row builds and runs, and gives
wrong answers in six ways:

| # | Found | Kind | Effect |
|---|---|---|---|
| 1 | A service stopped while its start waits for the disk is started anyway, and never stops | Model error, rc.5 to rc.9 | s6 fails in 20 of 20 runs. Under today's rc.9 name every check still passes |
| 2 | `s3c` does not read the note that rc.3's services write | Checker | `s3c` becomes `not_exercised` everywhere, without a message |
| 3 | s1 and s2 keep a lease whose start was undone | Checker | In 7 of 20 runs of `service-commit-fails` workers look fuller than they are (down to −2 free slots), so late restarts can go unreported |
| 4 | s4 calls a report a violation if the service was stopped while the report was on its way | Checker, also rc.3 | A correct refusal fails s4, at 5 of 35 stop times tried |
| 5 | s8 counts starts that rc.9 documents as not counted | Superseded check | s8 fails in three scenarios where `s3c` holds |
| 6 | `predict model=` changes the rules but keeps the service as first read | Tool | s5 fails in 20 of 20 runs for no real reason |

**Number 1 is ours, not ComputeMesh's.** rc.9 sends a held start only if the task is
still `Running` (`running_lease`), otherwise it releases the slot, and it documents
this. Our `Scheduler::running` leaves out that condition. No recorded scenario stops a
service at that moment, so no recorded result, including the 240 real service runs of
[EXP-0063](../06-experiments/EXP-0063-computemesh-1.3.0-rc.9-campaign.md), depends on it.

With all six handled, s1 to s6 and `s3c` hold or are not exercised in every
scenario tried:

- rc.3's seven service scenarios and rc.9's twelve;
- three new ones (§3), and a stop at each tick from 6 to 40.

For the twelve rc.9 scenarios, every outcome, shared check and shared measurement
equals today's rc.9 prediction, and the comparisons with the 240 real runs give the
same verdict counts.

## Decision

### 1. A new name: `computemesh-1.3.0-rc.9+m2`

- It is model revision 2 of the same source, like `rc.3+m2`
  ([ADR-0054](0054-computemesh-rc3-model-revision-2.md)). `computemesh-1.3.0-rc.9` and
  all earlier names keep their rules and outputs, including errors 1 and 4. The errors
  are recorded in the rule table's comments and in this ADR.
- Its row is rc.9's, with:

| Rule | rc.9 | rc.9+m2 |
|---|---|---|
| Services are read with health, endpoints and backoff limit | no | yes |
| s1 also judges coordinator restarts (ADR-0054) | no | yes |
| A run is timed at the worker, as ComputeMesh does | no, since dispatch | yes |
| A held start is sent only if the task is still running | no (error 1) | yes |
| Only a replica's own starts count, not those of a batch job that got its id | no | yes |

The fourth and fifth are new rules in the table (C1 added a third, for the checks). The fifth is the flaw found in
[EXP-0066](../06-experiments/EXP-0066-one-model-same-outputs.md); it was not part of the
trial.

### 2. The checks under the new name

- **s1 to s6** as for `rc.3+m2`, with two corrections:
  - An undone start frees its lease. If its commit failed, the replica must be placed
    again no sooner than 1 s later (`UNSTARTED_RETRY`) and within one housekeeping
    period after that, while a worker has room. s1 judges it.
  - s4 expects a stopped service's reports to be refused.
- **`s3c-restart-bound`** also reads `ServiceView`.
- **s8 is not reported.** It was a hypothesis for rc.3, which documented no rule.
  rc.9 documents one, and `s3c` judges it.

### 3. Scenarios

- **rc.9's twelve service files stay unedited** and are predicted with `model=`, so
  their hashes, and the real runs tied to them, still match. For this:
  - `model=` reads the file again under the named version;
  - the new name accepts both spellings of an exit, and `start_fails_until`.
- **rc.3's seven service scenarios** are copied to `rust/differential/rc9-m2/` with
  only the model changed.
- **Three new ones**, which neither model could express before:

| Scenario | What happens |
|---|---|
| `service-stop-while-held` | The service is stopped while its first start waits for the disk. Predicted: 0 starts, nothing left running |
| `replica-unhealthy-commit-fails` | A replica is killed as unhealthy while commits sometimes fail |
| `replica-unhealthy-coordinator-restart` | The coordinator crashes and returns while a replica is failing its checks |

### 4. Proof before it counts

- **Nothing old moves:** the 718 baseline outputs match byte for byte.
- **The checks notice:** each of s1 to s6 fails when its rule is broken under the new
  name, and so does each correction above when it is undone.
- **The shared part agrees:** a test keeps the twelve rc.9 scenarios equal to rc.9's
  predictions in every shared outcome, check and measurement.
- **Random scenarios** run under both names look for differences nobody listed.

### 5. Steps

1. **C1:** the row, the rules, the check corrections and `model=`, with the tests of §4.
2. **C2:** the scenarios, their predictions and an experiment note. Predictions are
   committed before any real run.
3. **C3, separate and later:** real runs, on the revision chosen in question 1.

C1 and C2 each end with `cargo test --release`, `clippy`, `fmt` and Java `verify`. The
Java project and its fixtures are not touched.

### C1 as built

The random scenarios of §4 found more than the trial had. All of it applies under the new
name only; every earlier name keeps its rules.

**Corrections beyond the six above:**

| Found | What `rc.9+m2` does |
|---|---|
| s1 and s2 expected a restart from a coordinator that was down | Restarts are owed again once the service is restored |
| They expected one for a service that a power loss erased | None is owed |
| They allowed one housekeeping pass after an undone start. rc.9 waits for the retry (1 s) first | One second more |
| s6 held a service to a stop that a restart did not find on disk | The stop no longer counts, as for i7. h3 judges whether it had been acknowledged |
| A batch job that got a lost service's number was judged as that service | It is not |
| A service without `max_backoff` got the 60 s of the rc.3 rows. rc.9's default is 300 s | 300 s |

The first five are one rule in the table, `service_checks_revised`, together with the s4
correction. The table therefore gained three rules, not two. rc.3's harness always passes a
backoff limit, so the 60 s affected no recorded run.

**Finding C1-1, a possible ComputeMesh defect.** When a stop fails to commit, rc.9 answers
`accepted but not persisted` and documents that the stop "does not survive a restart". But
the replica it stopped is then saved as `Cancelled` on its own (`coordinator.rs`,
`Unstarted::Released` and `persist::task_op`). After a restart the service runs again
without that replica, and nothing ever starts it. Batch tasks can end up the same way.

- s1 fails on it, as it should. A test keeps a scenario of four events that shows it.
- The evidence is a simulated run and reading the source of rc.9 and of `95f7339`. **No real
  run has shown it.** It needs a failing disk at the moment of the stop.
- It is not reported to ComputeMesh yet, and no regression contract exists for it.
- *Later (2026-12-22):* it happened in 20 of 20 real runs of the released 1.3.0, with one replica
  ([EXP-0069](../06-experiments/EXP-0069-computemesh-1.3.0-campaign.md)).

**Open question about `restarts`.** A worker cannot start a replica, and the coordinator
crashes, or the worker is lost, before the coordinator hears of it. The restart counts one
although nothing started. rc.9 documents an overcount of one for a crash before the start,
and none for a start that failed. `s3c` reports this case under rc.9 and rc.9+m2 alike. The
bound was not widened, because the document does not clearly allow it.

**Results** (simulated; no new real run):

- The 718 baseline outputs match byte for byte.
- 1,496 random scenarios ran under both names. 1,480 gave the same shared checks and
  measurements. In the other 16 a service was stopped while its start was held, which is
  error 1. These runs had no jitter or message loss, and no forced exits beside batch jobs,
  because those make the two names draw different random numbers.
- In those runs and the health scenarios run beside them, 19 failed a check: 3 are C1-1. The
  other 16 are `s3c`: the open question above, or start records lost in a power loss (a
  known limit). 14 of them fail the same way under rc.9; the other 2 are health scenarios that
  rc.9's name cannot express.
- 398 random runs of the earlier names gave the same files as the builds before C1.
- Each of the 14 corrections was undone in turn in a scratch copy, and each time a test
  failed. Each of s1 to s6 also fails when its rule is broken under the new name.
- Compared with the 240 recorded real rc.9 runs, the verdicts are those of rc.9's own
  predictions: 1,900 `agree`, none differ. s1 to s6 are `not_observable` in all of them.
- The twelve rc.9 service files, 20 seeds each, give rc.9's outcomes, shared checks and
  shared measurements.

### C2 as built

The ten scenarios are in `rust/differential/rc9-m2/`, and the 22 predictions are in
[EXP-0067](../06-experiments/EXP-0067-computemesh-rc9-m2-predictions.md), committed before
any real run. No service check fails in them. rc.9's twelve files keep rc.9's recorded
predictions in everything both names report.

- `rust/tests/rc9_m2_predictions.rs` reproduces every committed prediction byte for byte.
- `replica-coordinator-restart` sits on a one-tick race: `restarts` is 2 or 4. The file is an
  exact copy, as decided in §3. A sweep for it needs its own decision, before C3's runs.
- C3 needs two things the present harness lacks: a report of s1 to s6, and a way to make a
  disk slow or make commits fail.

## What this does not show

- **No real run has tested s1 to s6 on rc.9.** The rc.9 harness (ComputeMesh draft PR
  #32) does not report them, so today they compare as `not_observable`. s4 is not
  visible from outside at all. C1 and C2 give predictions, not evidence about
  ComputeMesh.
- **The rc.9 harness runs its services with a tcp health check**, and its twelve
  scenario files describe none. s5 on them is weak. The seven copied scenarios are the
  ones that test health.
- **s1 judges placement, not the start.** A start held forever by a commit that never
  ends would pass s1.
- The independent review of the rc.9 model and the Windows concern stay open.

## Alternatives considered

- **Correct `computemesh-1.3.0-rc.9` in place.** Rejected: recorded predictions name it,
  and a name's rules never change.
- **Only add the table row.** Rejected: the trial shows it would hide `s3c` and report
  false failures.
- **Keep s8 and expect it to fail.** Rejected: a check known to contradict the
  documented rule teaches readers to ignore failures.
- **Skip rc.9 and model only 1.3.0 final.** Possible, but the 240 recorded real runs are
  tied to rc.9 and are the only check of the joined model against real evidence. A
  final row would then be small.

## Consequences

- One name covers what both readings covered, for the newest version with real runs.
- Error 1 shows a limit of the baseline: it proves nothing changed, not that the model
  is right. The new check found it within one new scenario.
- The table gains three rules and one row, and the model one more name to keep.

## Questions for the owner (both answered as recommended, 2026-12-22)

1. **Where should the real runs of s1 to s6 (C3) go?** Recommended: 1.3.0 final, once it
   is frozen as a candidate, with its own pin and ADR. A new campaign on rc.9 would
   test a superseded build.
2. **May s8 be left out under the new name?** Recommended: yes, because `s3c` judges
   the documented rule.

Accepting this ADR authorizes C1 and C2 in Chronos only. It authorizes no
ComputeMesh change, no real run, and no change to any acceptance record or pin.
