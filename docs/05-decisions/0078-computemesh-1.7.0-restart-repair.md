---
title: "ADR-0078 — ComputeMesh's restart fault again, after its repair"
type: adr
status: accepted
created: 2027-01-01
updated: 2027-01-02
tags: [chronos]
---

# ADR-0078 — ComputeMesh's restart fault again, after its repair

**Status: accepted 2027-01-01.** The owner asked for this test ("Do all three"). [ADR-0065](0065-computemesh-1.3.0-service-campaign.md) found the fault, called C1-1, and
[ADR-0077](0077-codeproof-log-repaired.md) set the way a repair is tested again. This record adds only what ComputeMesh's repair made new.

**In short:** on ComputeMesh 1.3.0, a service whose stop could not be saved stayed down after the coordinator restarted, although the client had been told that the stop failed. ComputeMesh says that 1.4.1
repairs this. Chronos now checks that on the newest release, with the old schedules and with eight new ones aimed at the repair.

## Context

- **The pin is `88b176efd77a075d137f4952217bd346a0bf7f95`,** the tag `v1.7.0`, released on 2027-01-01. The repair is `c5da8ee670f34694161bb7f391c5d18aa6f0e460`, first released in 1.4.1. Saving was
  rewritten after that, so an older release would test code that is no longer there. It is a research pin. It accepts nothing.
- **The evidence branch of ComputeMesh holds nothing for 1.7.0.** The harness for 1.3.0 compared the release with it. Here the digest of `SHA256SUMS` is taken from the release itself and written into the
  harness, so a later exchange of the files would be seen, but not one before 2027-01-01.

What changed between the two pins and matters here, read in the source and not run:

| Part | 1.3.0 | 1.7.0 |
|---|---|---|
| A task stored as cancelled, in a job whose stop was never stored | stays cancelled for ever: **C1-1** | runs again after the restart. If it had started, that counts as one restart |
| A change that already happened and cannot be saved | tried twice, then dropped | kept and tried every second. Nothing later of the same job is written before it |
| A request whose change cannot be saved | told after two waits of 5 s | told after one |
| A stop that is repeated | writes no second finish mark | writes it again if the first was never saved |
| A replica dispatched but never started | stored as cancelled by a stop | stored as waiting, so a later start counts no restart |
| A worker whose coordinator is silent | leaves at the heartbeat after 20 s | leaves after 20 s |
| A batch task that failed | goes to the freest worker | goes first to a worker it has not failed on |

ComputeMesh's documents now say it in words: a stop that could not be saved does not survive a restart, the job continues, and the client has to stop it again.

## Decision

1. **A new model, `computemesh-1.7.0`,** in the same family. Each difference is one rule in `version.rs`, and every older name keeps its behaviour and its predictions.
2. **No check is new or weaker. One is asked in one case more.** `s1-replicas-stay-up` says that a replica of a service that nobody stopped is started again. Where only a lost stop had ended it, the checks
   of the older names did not ask for the start, because the program did not promise it. Now it does.
3. **31 scenarios,** in `rust/differential/1.7.0/`. 23 are those of 1.3.0 with another model name. Eight are new and all about a stop that is not saved:

   | `service-stop-not-saved-…` | What it asks |
   |---|---|
   | `two-replicas` | Do all replicas come back? |
   | `short-hold` | The end of the replica is saved at its first attempt |
   | `killed-while-held` | Neither the stop nor the end is ever saved |
   | `again-in-time` | The client repeats the stop before the restart, as the documents say. It has to last |
   | `again-after-restart` | The client repeats it after the restart. It has to last then |
   | `second-restart` | Two restarts |
   | `during-backoff` | The service is stopped while its replica waits to be started again |
   | `before-its-start` | The service is stopped before its replica ever started |
4. **The harness is a new folder,** `tests/differential-1.7.0/`, on a branch of its own in ComputeMesh, as a draft pull request. The folder and the branch of 1.3.0 stay as the old campaign names them.
5. **The harness must show that it can see the fault.** The released 1.3.0 has it, so the same harness runs 1.3.0 on the nine scenarios about it. No broken build has to be made.
6. **A run whose fault missed its moment is inconclusive.** On 1.7.0 that includes the persister: where the scenario means a change to be saved by a later retry, its log has to say that it was.
7. **Order.** Model, scenarios and predictions are committed first, then the campaign file, then the runs. An AI that wrote neither side reviews the result ([ADR-0071](0071-ai-review-counts.md)).
8. **Then the corpus.** `C1-1` gets a fixed side.

## Not looked at

- **What else is new since 1.3.0:** the lock on the state folder, taking turns for transfers, reasons for waiting, the usage figures, uploads that wait for a full disk, a job's flush. Nothing here says that
  they are right.
- **A disk that is full or broken.** The disk is held by a lock, as before. 1.7.0 treats a full disk like a locked one. That is read in the source, not tested.
- **A power cut, macOS, Windows, several hosts.** One Linux host only.
- **Batch jobs on the real program.** The new rule for a failed task is in the model and its tests, and in no scenario.
- **Chronos proposes no patch here.** If something is found, ComputeMesh repairs it.

## Alternatives

- **Test 1.4.1,** the first release with the repair. Its way of saving has been rewritten since, and nobody should start with it now.
- **Run only the one old scenario.** It would show that the one schedule is repaired. The repair has more cases than that: two kinds of stored state, and two ways to repeat a stop.
- **Take the repair out of ComputeMesh and build it,** as was done for CodeProof. The released 1.3.0 is a better control, because it is what users had.

## Consequences

The result says what these schedules do on one host. It does not show that no stop can ever be lost in another way, and it says nothing about how ComputeMesh behaves in use.

## Validation

- Every older prediction of the family comes out byte for byte as before.
- `s1` fails in the model when the repair is taken out, and on the released 1.3.0 in the harness.
- `corpus-check` passes with the fixed side.

## Done

**2027-01-02** ([EXP-0122](../06-experiments/EXP-0122-computemesh-1.7.0-predictions.md), [EXP-0123](../06-experiments/EXP-0123-computemesh-1.7.0-campaign.md)). The repair holds: 309 of 310 runs could be judged, and each is as
predicted. One stays inconclusive. `C1-1` has a fixed side in the corpus.

An [AI review](../06-experiments/ai-review-computemesh-1.7.0.md) supports that and corrects three things said here:

- **The clean-up of finished jobs is missing under "Not looked at".** After a failed stop it deletes the service, and no restart brings it back. That is for ComputeMesh to decide ([report](../06-experiments/computemesh-1.7.0-report.md)).
- **"The harness must show that it can see the fault"** (point 5) is met in three of the nine scenarios by runs that count. In three more the fault was seen in runs that do not count, and in three it cannot be seen.
- **"Told after one" wait of 5 s** is right for one stop. With two at once, the second waits for both.
