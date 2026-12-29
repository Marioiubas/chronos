---
title: "EXP-0102 — Does a model of NeuralSurgeon after the repair of T17 to T19 keep its promises? (ADR-0073)"
type: experiment
status: verified
created: 2026-12-28
updated: 2026-12-28
tags: [chronos]
---

# EXP-0102 — Does a model of NeuralSurgeon after the repair of T17 to T19 keep its promises? (ADR-0073)

## Question

The repairs of T17 to T19 hold on Linux ([EXP-0101](EXP-0101-neuralsurgeon-last-steps-linux.md)). N3 predicts what the campaign will find at the first commit and at this newest one, so the newest needs a model too. Does it do what the real program does, and does it keep its promises?

**Answer: it does what the real program did in everything that was compared, and it keeps its promises except in one narrow case, T20.** An analysis can take a run for dead that was only busy, and save its findings about a part when that run has had a heartbeat again and has ended. The real program does the same, three times out of three. `FORMAT.md` names a moment like this one, but not this one.

## Kinds of result

| Kind | What it is here |
|---|---|
| Simulated results | Everything about the models |
| Implementation tests | The same scenarios on the real program, with the [harness](EXP-0100-neuralsurgeon-harness.md) |

The harness here is being extended for this commit. Neither kind is campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| `neuralsurgeon-run-afa2700` | `afa2700607fc973e22392ae176049125bf2dc26c5e097710320e804e12c0b590`, `main` on 2026-12-28, after its pull request 15 |
| That is | A research pin: it accepts nothing. The Alpha 001 pin is not touched |
| Machine | Linux x86_64 container, 4 cores, Rust 1.97.0; torch 2.16.0+cpu for the real program |

## What is new in this model

- **A run keeps its heartbeat until it has ended.** Before its last `meta.json` it writes one more, and takes it away only after it has removed findings for the second time.
- **A heartbeat comes after the files of a step,** as in the source, and not with the step. Only the snapshot of a run that is asked to stop comes after it.
- **The command `neuralsurgeon analyze` looks at the status for itself,** before and after its analysis, and analyzes once more if the run ended meanwhile (T19).
- **After an error that follows another forward pass** the resume warns from the first step on.
- **`n5` excuses the moment that `FORMAT.md` names:** the run comes to its last heartbeat without having had one for more than 15 ticks, and an analysis found it like that. What was saved is removed at once, or stays because the one who had to remove it was killed right then: the run what was saved before its end, the analysis what it saved later or left there when it saw the end. A run that leaves its last heartbeat out is excused nothing, and neither is one that had it in time and stood still only after it. Each time this is seen, `partial_findings_excused` counts one more. It counts looks, and not cases.
- **`n2` excuses the call that Ctrl-C took from the scheduler,** which the README names now, in every training that goes on from there.

## Results

### The same scenarios on the real program

The [harness](EXP-0100-neuralsurgeon-harness.md) ran all 47 scenarios that the models can say something about, three times each:

| Commit | Scenarios | Runs | As the model says |
|---|---|---|---|
| `6f4e202` | 36 | 108 | 108 of 108 |
| `de4f368` | 36 | 108 | 108 of 108 |
| `1c74c4f` | 44 | 132 | 132 of 132 |
| `afa2700` | 43 | 129 | 129 of 129 |

All faults struck where they should, and every run repeats itself. **At `afa2700` 41 of the 43 fail no check, and the two of T20 fail `n5` in the model and on the real program.**

One difference was found on the way, in the harness: at `6f4e202` a failing `neuralsurgeon analyze` ends with status 2, and the model says 1. The model of that commit is published and stays. The scenario means "it failed", so the harness counts any failure as 1 now and keeps the real number beside it.

### Faults at every step

| | Runs | Fail |
|---|---|---|
| A training, judged, resumed, and resumed again; killed at any step; three schedules | 625 | none |
| The same; the disk full from any write, until any other or for good | 315 | none |
| Two trainings of one name; the first killed at any step | 211 | none |
| The same; the first paused at any step, for nine lengths | 954 | none |
| Two registrations, in four forms; killed, paused, or no room | 936 | none |
| An analysis that the end of the run overtakes, in every order tried, without a kill | 1,592 | none |

If the run stood still at the beginning of its end, a kill at three places leaves findings of a part, as before the repair: 1,244 runs with a kill. All of them are the documented moment.

### The search

2.1 million drawn schedules, from number 5,000,000 on, with up to three programs, six commands and three faults: **no check fails.** `n5` was asked in 1,331,454 of them, `n2` in 206,821, `n3` in 8,563.

Another 20,000 were drawn so that an analysis meets the end of the run, half of them with a run that stands still in its last step, in its end or after its last heartbeat. There `n5` fails in 42, all T20, and excuses the documented moment 39 times.

### T20: the run was only busy, or its end stood still

1. A step of the run takes longer than 15 seconds. An analysis begins, finds no fresh heartbeat, and may save.
2. Before it does, the run goes on, has a heartbeat again, and ends, after further steps or none. It removes older findings, saves its own, and is over.
3. Now the analysis saves. Its findings are about the first steps, and they replace the right ones.
4. It looks once more, sees that the run has ended, removes them and starts again. In between, a reader finds `ok` and no finding. If the analysis is killed there, that stays.

`FORMAT.md` names "a run without a heartbeat for longer than that, whose end begins just while an analysis saves its findings". Here the run has one again, and it is fresh when the end begins. **So this is a gap of the document more than a new fault:** what goes wrong is the same, and it is as rare. It takes a pause of 15 seconds, an analysis that is slower than the rest of the training, and a reader or a kill within milliseconds.

**A second form, found by the review of the harness:** the run has its last heartbeat in time and stands still only after it, before it writes that it is over. An analysis that had read the numbers earlier looks then, takes it for dead, and saves after the end. `FORMAT.md` says that a run beats once more before its end "so that it is not taken for a dead one". That helps only if the rest takes less than 15 seconds.

Two repairs would do. The document can say "had no fresh heartbeat when the analysis looked". Or `analyze` can look at the heartbeat once more right before it saves; that makes the time much shorter, and not zero.

### The three older models did not change

69,117 schedules, 23,039 under each, gave the same traces, outcomes and reports before and after this work. [`results.csv`](data/exp-0102/results.csv) has all 47 scenarios under the four models, and [`runs/`](data/exp-0102/runs/) the eight new ones with their traces.

### Can the tests see a wrong model?

44 errors were planted one at a time in the program, the checks and the generator, most of them the first reviewer's. **42 are noticed,** ten of them in the rule of `n5` as it is now. The other two change nothing. One is a heartbeat after each regular `meta.json`, which is due there anyway. The other matters only if a run had a second heartbeat after its last one, and it has only one.

## Review

An AI agent that wrote neither side reviewed the model, and its corrected version once more ([findings and answers](ai-review-neuralsurgeon-kept-model.md)). The first look found that a check was silent about T17 itself, that another gave a false alarm, and T20. The second found that `n5` drew its line at a further step, where `FORMAT.md` speaks of the heartbeat, and that most of what was new was tested by nothing. Another agent reviewed the harness, where the same rule is written a second time, and found, in two looks, six more cases in which it was not what `FORMAT.md` says ([third look](ai-review-neuralsurgeon-harness.md#the-harness-for-afa2700)). This record is about the version after all of them.

## Limits

- **Whoever wrote the model knew the trials.** Agreement shows that the rules suffice, not that they were predicted.
- **A command that fails has exit status 1 here, whatever its own is.** `neuralsurgeon analyze` ends with 2 after an error.
- **A heartbeat comes after each step.** The source writes at most one in a second. 15 ticks stand for 15 seconds, and that is an order, no length of time.
- **After a late error the real numbers have a row more** than was trained, and `meta.json` counts it. The model does not.
- An analysis reads all of its files in one tick.
- **One rare order is wrong.** If the main thread is held right before `meta.json` on a full disk, and room comes back within that time, the model leaves out a file that the source would write.
- The rest of what is not modelled is as in [EXP-0099](EXP-0099-neuralsurgeon-settled-model.md#limits).

## AI assistance

Claude wrote the model, the checks, the harness and this record. Another session wrote NeuralSurgeon's repair. The student should be able to explain why an analysis cannot know whether a silent run is dead, why the check has to excuse what a document names and nothing beside it, and why a second look makes such a moment shorter but never removes it.
