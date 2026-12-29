---
title: "ADR-0073 — Phase 3, third campaign: NeuralSurgeon's run records"
type: adr
status: accepted
created: 2026-12-26
updated: 2026-12-29
tags: [chronos]
---

# ADR-0073 — Phase 3, third campaign: NeuralSurgeon's run records

**Status: accepted 2026-12-27 by the owner, with the recommended answers** to the [questions](#questions-for-the-owner). The faults of the [repair request](../06-experiments/neuralsurgeon-repair-request.md) are repaired, and the repairs hold on Linux ([EXP-0093](../06-experiments/EXP-0093-neuralsurgeon-repair-linux.md)). T10, a snapshot with two optimizers ([second request](../06-experiments/neuralsurgeon-second-request.md)), is repaired too ([EXP-0094](../06-experiments/EXP-0094-neuralsurgeon-two-optimizers-linux.md)). So are T11 and T12, leftover gradients ([third request](../06-experiments/neuralsurgeon-third-request.md), [EXP-0095](../06-experiments/EXP-0095-neuralsurgeon-leftover-gradients-linux.md)). The owner merged them, and N1 is done: a model of `6f4e202` and one of the merged commit ([EXP-0096](../06-experiments/EXP-0096-neuralsurgeon-run-record-model.md), [what was decided](#n1-as-built)). Its review found T13 and T14 ([fourth request](../06-experiments/neuralsurgeon-fourth-request.md)), which are repaired and merged ([EXP-0097](../06-experiments/EXP-0097-neuralsurgeon-early-end-linux.md)) with their two small remains, T15 and T16 ([EXP-0098](../06-experiments/EXP-0098-neuralsurgeon-findings-file-linux.md)). A third model describes that commit ([EXP-0099](../06-experiments/EXP-0099-neuralsurgeon-settled-model.md)); three rare faults, T17 to T19 ([sixth request](../06-experiments/neuralsurgeon-sixth-request.md)), are repaired and merged too, and hold on Linux ([EXP-0101](../06-experiments/EXP-0101-neuralsurgeon-last-steps-linux.md)). A fourth model describes that commit ([EXP-0102](../06-experiments/EXP-0102-neuralsurgeon-kept-model.md)). N2 is done ([EXP-0100](../06-experiments/EXP-0100-neuralsurgeon-harness.md)). So is N3, the predictions, once corrected after an [AI review](../06-experiments/ai-review-neuralsurgeon-predictions.md) ([EXP-0103](../06-experiments/EXP-0103-neuralsurgeon-predictions.md)). N4 is done: 2,220 runs of the real program, as predicted in 216 of 222 cases ([EXP-0104](../06-experiments/EXP-0104-neuralsurgeon-campaign-runs.md)). N5 is done: none of the six other cases is a fault of NeuralSurgeon, and no new fault was found ([EXP-0105](../06-experiments/EXP-0105-neuralsurgeon-campaign-triage.md)). So the campaign is finished. It covers the
third item of Phase 3 in the owner's directive of 2026-12-20: "NeuralSurgeon: interrupted experiments, checkpoint recovery, artifact lineage and worker
failure."

**In short:** NeuralSurgeon records the training of neural networks. Its files survive a kill well: in 54 kills no file was damaged. But a training that is
resumed from a snapshot can go on with a wrong learning rate, without a word, and a run whose data could not be written can be called healthy. The plan is
to have these repaired, and to model what is documented and stable: the run directory, the snapshots and the adapter registry.

## Context

### What was read

NeuralSurgeon `main` at `6f4e202382d7b98fb6249fb90953b52b5bff42d5471436ad369a3bf9d4aab941` (2026-12-20; the repository uses SHA-256 object names). It calls
itself a pre-release, and nothing is published on PyPI. Read: `store.py`, `timetravel.py`, `experiment.py`, `distributed.py`, both registries, the parts of `recorder.py` and
`tune/lora.py` that write or resume, and the documents on the format, the roadmap and personalization.

The branch `claude/friendly-thompson-co74i6` was pushed on 2026-12-26 and is ahead of `main`. Inside the package it changes only `personalize/`.

### Which parts are stable enough to model

The directive forbids models of "interfaces that have not been stabilized or reviewed".

| Part | State on 2026-12-26 | Model it now? |
|---|---|---|
| The run directory: its files, their order, what a kill may leave | Documented with a version and a section on crash safety (`docs/FORMAT.md`) | Yes |
| Snapshots, resuming, and the replay's use of them | A documented contract, with tests | Yes |
| The adapter registry of `tune`: identities, versions, parents | Documented, with tests | Yes |
| `experiment()` | "Experimental, with no stability promise yet" | No |
| Recording several workers (DDP) | The same | No |
| `personalize/`: deployments, rollback, jobs for ComputeMesh | Experimental. The newer branch changes seven files there, about 1,600 lines | No |

So this campaign reads **"interrupted experiments" as interrupted training runs, and "worker failure" as the death of the process that trains or
registers.** Several workers on one training need a second ADR, once DDP recording is no longer experimental.

### What NeuralSurgeon does

Training goes on in one thread. A second thread writes the recorded numbers in batches. Every file is written under a temporary name and then renamed.
A snapshot is written during the optimizer's step. The state of a learning-rate scheduler changes *after* that step, so it goes into a second file at the
next step. At the end the run is marked `ok`, the last batch is written, and then the detectors write `findings.json`. IntelligenceOS reads
`meta.json` and `findings.json`, and passes a run that is `ok` and has no findings.

### What a trial by hand showed

That commit was run on Linux x86_64 with Python 3.13, torch 2.16 for the CPU and small networks. **These are trials, not campaign evidence:** the scripts are not
committed, and the campaign must reproduce each result from a committed harness.

| | What was done | Result | Runs |
|---|---|---|---|
| T1 | Resume from a snapshot with the learning-rate scheduler passed in `state=`, as the README says | **The training goes on with the old learning rate.** The optimizer's file holds the rate from before the scheduler's step, and loading the scheduler does not put the new one in. Nothing is said | Cosine: from 36 of 36 snapshots, and the rate stays wrong to the end. Warm-up: 36 of 36, wrong for one step. StepLR: from the 5 of 36 at which the rate had just changed, wrong to the end |
| T2 | Ask `verify()` about a replay whose training step returns no loss, with the wrong data | It answers `exact`, with 0 losses compared | 1 of 1; 3 of 3 with the right data |
| T3 | The disk is full during steps 20 to 39 and has room again later | The run is `ok` with 60 steps, 20 of them missing. `dropped_records` says 0 and there are no findings. A message on the terminal is the only trace. A fault placed in those steps is found when the disk has room, and not here | 1 of 1 each |
| T4 | Two processes start a run of the same name at once | Both write into one directory. In the 7 cases looked at, all 20 rows of one run are gone. In 6 of them that program stopped with an error, in 1 both ended normally | 9 of 24 |
| T5 | Two processes register an adapter under one name at once | One of them fails, and its adapter is not registered. If the digests were known before, both can become version 1 of the name | 12 of 12; 9 of 12 |
| T6 | Killed after the run is marked `ok` and before its last batch is written | `ok`, 40 steps, no rows. There is no `findings.json`, so IntelligenceOS calls it inconclusive, which is right | 1 of 1 |
| T7 | `experiment()` killed after its fourth arm | With `record=False`, the default, nothing is left of the finished arms. With `record=True` their runs are there | 1 of 1 each |
| T8 | `personalize`: killed while an artifact is copied into the registry | The half copy keeps the final name. Adding the same artifact again is refused each time | 3 of 3 |
| T9 | `personalize`: promote A and B, roll back, promote C, roll back | The second rollback raises `KeyError`, and C stays deployed. Three rollbacks after A, B, C fail too | 1 of 1 each |

T1 was checked against its cause: with the rate put back by hand, cosine, warm-up and StepLR resume exactly from all 36 snapshots. OneCycle needs more than the rate, because it
changes the momentum too.

**What held:**

- 48 kills at random moments and 6 at chosen writes left no damaged file. Without a scheduler, a resumed training matched an uninterrupted one bit for bit from all 36 snapshots.
- 49 of those 54 also resumed exactly with StepLR. The other five are T1.
- When the second file of a snapshot was missing, the snapshot before it was used, with the promised warning.
- Half a snapshot is refused. One changed bit was refused in only 4 of 200 cases, and in 59 the weights changed without a word. Nothing is promised about that.

**Runs that do not count:** the first 12 of T4, because of a mistake in the script, and the first 20 of T5, which were not all looked at. Two more runs with a full disk ended with an
error: one could not write an event, which stopped the training, and the other never got room again. Both records say that the run is not `ok`.

**Read, not tried:** nothing is synced to the disk, so a loss of power may cost more than a kill. What IntelligenceOS makes of a run is taken from its source. The rollback on the newer branch looks for the digest in the wrong row as well.

## Decision

A campaign on those three parts at that commit, with what ADR-0066 built and no new format.

### The model

A new target in `rust/src/target/`, with the model name `neuralsurgeon-run-6f4e202`.

- **Parts:** one disk; up to two training processes, each with its writing thread; up to two processes that register an adapter; a reader that judges a run as IntelligenceOS does.
- **A step is one write, one rename or one change in memory:** the optimizer's step, the scheduler's step, a snapshot, its second file, a batch, `meta.json`, `findings.json`.
- **Faults:** a process killed before or after any step; the disk full for a while; a second process with the same name; a resume from any snapshot.
- **The mathematics of training is not modelled.** The state is a list of what went into it: steps, data, rate and random numbers. Two trainings are the same if the lists are.

### What it checks

"Promised" means that NeuralSurgeon's own documents say it. Where they do not, a failure is a question for the maintainer first, not a defect.

| | Check | Promised? | Trials |
|---|---|---|---|
| `n1` | A file that has its final name is complete | Yes, `FORMAT.md` | Held |
| `n2` | A training resumed from a snapshot goes on as the uninterrupted one would have | Yes: replaying "reproduces the original run exactly", and snapshots include schedulers | T1 breaks it |
| `n3` | If the second file is missing, the newest complete snapshot is used, and it is said | Yes, `FORMAT.md` | Held |
| `n4` | Recorded steps that are missing are counted in the record | Only for a queue that is too long | T3 breaks it |
| `n5` | A run is `ok` without findings only if the detectors saw all of its steps | Not stated | T3 breaks it |
| `n6` | One run directory belongs to one run | Not stated; the code picks a free name | T4 breaks it |
| `n7` | An adapter reported as registered is there, and no two share a name and a version | Yes: names number versions | T5 breaks it |
| `n8` | Every registered adapter has its files, and they match its identity | Yes for the time of registering | Not tried under a kill |

Every check gets a negative control. T2 needs no model: it is one line of code and one test.

### Milestones

Each is finished and reported before the next. N1 and N3 change only Chronos.

| | Work | Done when | Shown wrong if |
|---|---|---|---|
| N1 | The model, the checks with controls, scenarios for T1 and T3 to T6 | It gives those results as observed, and breaks no check in the fault-free controls | It needs a rule that is not in the source to do so |
| N2 | A harness in NeuralSurgeon as a draft pull request, with real training processes, changing nothing in `neuralsurgeon/` | It reproduces T1 and T3 to T5 in Linux CI and keeps every run directory and exit status | A fault lands on another step than the one named and the harness does not notice |
| N3 | Generated schedules; predictions and the campaign file, committed before any run | Every scenario says which of its results are already known | A prediction is changed after a run |
| N4 | The runs: at least 10 for each scenario, and one group with no placed fault | Each result is pass, fail, not exercised or not observable, and all are kept | A discrepancy is explained by widening a prediction |
| N5 | Triage, minimal counterexamples, corpus entries, a report to the maintainer | Every discrepancy has one of the four kinds of ADR-0052 §7 | An agent's own review is counted as acceptance |

**T1 to T9 cannot be discoveries of the campaign.** New would be: a kill at every step while two processes write, a full disk at every write, resuming a resumed run, and `n8`.

### N1 as built

- **Two model names:** `neuralsurgeon-run-6f4e202`, and `neuralsurgeon-run-de4f368` for NeuralSurgeon's `main` after the repairs. Both stay as they are; a later commit gets a name of its own.
- **One more fault, a pause,** at a named step. Two processes come to the same step at once only by luck, and a pause makes that repeatable.
- **`n4` and `n6` are promises since the repairs.** `FORMAT.md` and the change log say them at `de4f368`. For the older model they stay questions. `n5` is a question for both: the documents promise a finding for lost data, not that findings cover all steps.
- **Two more commands, found missing by the [AI review](../06-experiments/ai-review-neuralsurgeon-model.md):** a training that ends early (`stop`, `max_steps`, an error), and an analysis of a live run. With them the model of `de4f368` breaks `n2` (T13, a defect) and `n5` (T14, a question), as the real program does. So "breaks no check in the fault-free controls" holds, and the merged commit is not free of faults.
- **T6 breaks `n4` as well** as being inconclusive. The table above does not say so.
- **A commit's name may have 64 hex digits.** NeuralSurgeon's repository uses SHA-256, and Chronos's readers of predictions and observations took only 40. They now take either, and nothing between. This widens no format's meaning. The campaign schema in IntelligenceOS
  (`contracts/chronos/campaign/1`) still takes only 40, and so do Chronos's readers of campaign files and of the regression corpus. `ADR-0066` asks for a new version to be proposed first. **That is to be settled before N3,** which writes the campaign file. Settled on 2026-12-28 by [ADR-0074](0074-commit-names-of-64-digits.md).

**A third name, added on 2026-12-28:** `neuralsurgeon-run-1c74c4f`, NeuralSurgeon's `main` after the repair of T13 to T16. The other two stay as recorded.

- **`n5` is a promise there.** `FORMAT.md` now says that next to `ok` or `error` the findings are about the whole run. So it is asked of both, and of findings that are not empty.
- **`n2` excuses the learning rate alone,** and only where a warning or the README says that it may be wrong. Everything else has to be exact.
- **It needs six ways to leave a loop,** because the program sees only three of them.

**A fourth name, added on 2026-12-28:** `neuralsurgeon-run-afa2700`, NeuralSurgeon's `main` after the repair of T17 to T19 ([EXP-0102](../06-experiments/EXP-0102-neuralsurgeon-kept-model.md)). The other three stay as recorded.

- **A run keeps its heartbeat until its last `meta.json`,** so an analysis can take it for dead only if it stood still for longer than 15 ticks.
- **`n5` excuses the one moment that `FORMAT.md` names,** and nothing else: the run had no fresh heartbeat when the analysis looked, and none when it came to its last one. Findings that stay are excused only if the one who had to remove them was killed first. A run that was only busy has a fresh one again, and one that stands still only after its last had that in time. Both are T20, and `n5` fails.
- **N3 uses the pin and this name.** At the pin, failures are predicted; at the newest commit, none is for the scenarios of the campaign. The two `t20-*`, where `n5` fails, are known already and not among them.

### N2 as built

The harness is [Marioiubas/NeuralSurgeon#16](https://github.com/Marioiubas/NeuralSurgeon/pull/16), a draft ([EXP-0100](../06-experiments/EXP-0100-neuralsurgeon-harness.md)).

- **A thread asks before each step,** through a library loaded with `LD_PRELOAD` and Python's `sys.monitoring`. Nothing in `neuralsurgeon/` changes or is replaced. One thread runs at a time, in the order of the model's clock.
- **A second part looks up again where each fault struck,** from evidence the first part does not make. Where they do not agree the run does not count.
- **It runs only what is known:** the 39 scenarios of N1 at the three commits. A result that differs fails CI. New scenarios are N3's.
- **A kill "after" a step waits for the end of the step.** The first version did not, and [the review](../06-experiments/ai-review-neuralsurgeon-harness.md) found it.
- **It runs on Linux only,** because of the library.

### Rules that stay as they are

- **The affected repository repairs.** Chronos reports, and proposes no patch in the same change.
- **Research pins only.** The campaign file accepts nothing. The Alpha 001 pin of NeuralSurgeon (`ccb263f`) stays as it is.
- **Three kinds of evidence:** the model is simulation, the harness is an implementation test on one host, and neither is an observation of production.
- Chronos starts no process and adds no dependency. The Java project does not change. The harness is Python because its repository is.

### Left out

- **Whether a finding is right.** What the detectors conclude from complete data is NeuralSurgeon's own subject.
- **`experiment()`, several workers, and `personalize/`,** until they are stable. T7 to T9 go to the maintainer now.
- **GPUs.** They repeat a calculation less exactly, and there is none here.
- **Loss of power** and changed bits. Nothing is promised about them, and a test host cannot cut power faithfully.
- **Lightning and Hugging Face runs,** which NeuralSurgeon says cannot be replayed.

## Alternatives

- **Report the trials and build no model.** This is the cheapest path, and the report is written anyway. Alone it leaves two processes with kills, and the
  registry, untested.
- **Model `personalize/` too.** Its rollback matters most to a customer. But the code is being replaced, so the model would be out of date at once.
- **Wait for NeuralSurgeon 0.1.0.** Safer for the pin. But no date is set, and T1 changes results today.
- **Test only with random kills.** 48 of them found T1, by luck of the step at which they landed. They cannot find T3 to T5.

## Consequences

- Chronos gets a fourth real target, and the first that writes Python.
- Everything runs on a CPU, so N2 needs no special machine.
- N2 needs write access to NeuralSurgeon for this session. N1 does not.
- If the faults are repaired first, the pin stays, and the repaired commit becomes a second model name.

## Questions for the owner

**Answered 2026-12-27: the owner accepted the recommendation in each.** Whether Chronos as a whole stays public is still open.

1. **Are the run directory, the snapshots and the adapter registry stable enough to model?** Recommended: yes. They are documented and tested, and the work that is going on does not touch them.
2. **Should NeuralSurgeon repair T1 to T5 now, before the model is built?** Recommended: yes, T1 first, because it changes the result of a resumed training without a word. Chronos writes the
   report, and NeuralSurgeon's own session makes the repair. T8 and T9 go to the work on `personalize/` in the same report.
3. **May `experiment()`, several workers and `personalize/` wait, as described?** Recommended: yes.
4. **Should the Chronos repository stay public?** It is public, so this plan is too, although `CLAUDE.md` says to keep GitHub private. Recommended for this campaign: it may stay so. NeuralSurgeon is
   public as well, and these are faults of reliability, not ways to attack anything. Whether Chronos as a whole should be public is for the owner alone.
5. **Who reviews the campaign independently?** Recommended: an AI agent that wrote neither side, as [ADR-0071](0071-ai-review-counts.md) allows.

## Relationships

- Builds on [ADR-0052](0052-computemesh-real-system-differential.md) and [ADR-0066](0066-shared-reliability-infrastructure.md), and follows
  the form of [ADR-0069](0069-codeproof-log-campaign.md) and [ADR-0070](0070-sandbox-authority-campaign.md).
- After it, in the directive's order: Constellation, IntelligenceOS.

## AI assistance

Drafted by Claude Code, which also ran the trials. No other agent has reviewed it. The student should be able to explain why a snapshot must hold everything that the next step
depends on, why two files written at different moments can disagree although each is complete, and why "no findings" means little if the data is not all there.
