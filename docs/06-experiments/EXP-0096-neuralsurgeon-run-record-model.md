---
title: "EXP-0096 — Does a model of NeuralSurgeon's run record give what the trials showed? (ADR-0073, N1)"
type: experiment
status: verified
created: 2026-12-27
updated: 2026-12-27
tags: [chronos]
---

# EXP-0096 — Does a model of NeuralSurgeon's run record give what the trials showed? (ADR-0073, N1)

## Question

[ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md) asks for a model that gives T1 and T3 to T6 as they were observed, breaks nothing in the controls, and needs no rule that is not in the source. NeuralSurgeon has repaired those faults, so there are two models: one of the commit the trials looked at, and one of its `main` after the repairs. Do they do that, and does the repaired one keep all eight promises?

**Answer: the older model gives each trial's result. The repaired one keeps its promises under every kill, pause and full disk that was tried, but not when a training ends early.** An [AI review](ai-review-neuralsurgeon-model.md) found that on the real program, where the first version of these models could not show it. NeuralSurgeon's merged `main` has:

- **T13, a defect. A run that ended early resumes with the wrong learning rate, and nothing says so** (`n2`). It happens when the run was ended by `stop`, by `max_steps`, or by an error between `optimizer.step()` and `scheduler.step()`.
- **T14, a question. A bad run can keep the words "no problems found"** (`n5`). Someone analyzes it while it goes on, and at its end it cannot write its own findings.

Both are in the [fourth request](neuralsurgeon-fourth-request.md).

**The older model also showed two failures that nobody had tried.** Both are in the real program of that commit, and not in the repaired one:

- **A registered adapter can lose its files for good.** Two processes register the same adapter, and one is killed after it removed the files to put its own there (`n8`).
- **A file can be empty under its final name.** Two processes write one file at once, and one names it just after the other emptied it (`n1`).

## Kinds of result

| Kind | What it is here |
|---|---|
| Simulated results | Everything about the models |
| Implementation tests | The trials of ADR-0073, and those of the four failures above, by hand on the real program |

Neither is campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| `neuralsurgeon-run-6f4e202` | `6f4e202382d7b98fb6249fb90953b52b5bff42d5471436ad369a3bf9d4aab941`, `main` on 2026-12-20 |
| `neuralsurgeon-run-de4f368` | `de4f3687d6dcc5035ac9fdf4fbbe1f4e749a066bc4fac85b3dbc1972eff77eb4`, `main` on 2026-12-27, after its pull request 12 |
| Both | Research pins: they accept nothing. The Alpha 001 pin is not touched |
| Chronos | `49f9916699562d83bfe34b0e75c93ad53b70c9c6`, clean tree, Rust 1.97.0 |
| Machine | Linux x86_64 container, 4 cores |

## The model

One disk and up to four programs. A step is one write, one rename or one change in memory, on the training's thread or on its writing thread.

| Commands | Faults, each at a named step |
|---|---|
| `train` and `resume`, each also with an early end; `analyze`, `hash`, `register`, and `judge`, which reads a run as IntelligenceOS does | `kill` before or after a step, `pause`, `full` (no room, until another step or for good) |

**The mathematics of training is not modelled.** What a step did is its data, its learning rate and how many random numbers were drawn before. Two trainings are the same if these lists are.

**`n5`, "no findings means that all was seen", is a question for both commits.** The documents promise a finding only for data that could not be written. The other seven are promises at `de4f368`.

The checker reads only the trace. It rebuilds the disk with code of its own, and works out what an uninterrupted training does from the step number alone.

## Results

### The trials

| | `6f4e202`: the trial | `6f4e202`: the model | `de4f368`: the model |
|---|---|---|---|
| T1 | Cosine 36 of 36 snapshots, warm-up 36 of 36 for one step, StepLR 5 of 36 | **The same numbers** (`n2`) | 0 of 36 for each |
| T3 | `ok`, 60 steps, 20 missing, none counted, no findings; IntelligenceOS passes it | The same (`n4`, `n5`) | 20 counted, a finding, failed |
| T4 | One program fails, or both end normally and one run's rows are gone | Both happen, by the seed (`n6`, and with it `n1`, `n4`, `n5`) | Two directories |
| T5, first time | One fails, and its adapter is not registered | The same. No check fails, because the program says so | Versions 1 and 2 |
| T5, digests known | Both become version 1 | The same (`n7`) | Versions 1 and 2 |
| T6 | `ok`, 40 steps, no rows; IntelligenceOS calls it inconclusive | The same (`n4`) | All 40 rows, still inconclusive |

No check fails in the eight controls, and both models give the same outcome there.

**T6 also breaks `n4`.** ADR-0073 did not say so: the run says `ok` and counts nothing as missing. The repair, which writes the last batch first, ends that too.

[`results.csv`](data/exp-0096/results.csv) has all 32 scenarios under both models, and [`runs/`](data/exp-0096/runs/) each run with its trace.

### A training that ends early (T13)

Twenty steps, a snapshot at each, ended after each of steps 2 to 17, then resumed from the last snapshot.

| Schedule | Resumed wrongly, the real program | The model |
|---|---|---|
| None | 0 of 16 | 0 of 16 |
| Cosine | **16 of 16** | 16 of 16 |
| Warm-up | **16 of 16** | 16 of 16 |
| StepLR(5) | **13 of 16** | 13 of 16 |

- **The same for all three ways to end, at both commits, and never with a warning:** [`early-end.txt`](data/exp-0096/early-end.txt). The real program has 4 x 3 x 16 resumed runs at each commit.
- **Why:** NeuralSurgeon ends the run inside `optimizer.step()`, before the loop calls `scheduler.step()`. It then writes the snapshot's second file with the scheduler as it was. That snapshot looks complete.
- **It needs a snapshot of the last step.** `stop` always makes one. With `max_steps` it depends on `snapshot_every`; with a snapshot every 5 steps, ending at 11 goes wrong and ending at 12 does not (the reviewer's trial).
- **Until it is repaired,** one `scheduler.step()` after `load_snapshot` makes all 48 with a scheduler exact (`max_steps`). That is right only for a run that ended in this way.
- **A way to repair it, tried by hand:** without that second file, NeuralSurgeon's own fallback takes the snapshot before and warns. All 96 with a scheduler are then exact.

### An analysis of a live run (T14)

`neuralsurgeon analyze` on a live run finds nothing and writes that down. Later the loss becomes NaN. Then the process is killed just before its own findings, or the disk has no room for them.

| | Undisturbed | Killed, or no room |
|---|---|---|
| The real program, both commits: [`early-analysis.txt`](data/exp-0096/early-analysis.txt) | `nonfinite` is found | `ok`, all steps, nothing counted as missing, **no findings** |
| Both models | Found | The same (`n5`) |

By its source, IntelligenceOS passes that run. The kill and the full disk were placed by replacing a function of the test process, so how likely this is is not known.

### A fault at every step

Each run has one fault, at one step, and counts only if the program comes to that step.

| | Runs, `6f4e202` | Checks that fail there | Runs, `de4f368` | Fail |
|---|---|---|---|---|
| A training, judged, resumed, and resumed again; killed at any step; three schedules | 583 | `n2`, `n4` | 583 | none |
| The same; the disk full from any write, until any other or for good | 139 | `n2`, `n4`, `n5` | 398 | none |
| Two trainings of one name; the first killed at any step | 197 | `n4`, `n5`, `n6` | 197 | none |
| The same; the first paused at any step, for nine lengths | 891 | `n1`, `n4`, `n5`, `n6` | 891 | none |
| Two registrations, in four forms; killed, paused, or no room | 760 | `n1`, `n7`, `n8` | 936 | none |

These runs end as planned: no early end, and no analysis of a live run. A new version of this table comes from the tests, with `--nocapture`.

### The search

Two or three programs, up to six commands and three faults, all drawn, with early ends and analyses.

| Model | Schedules | Result |
|---|---|---|
| `de4f368`, with neither an early end of a scheduled training nor an analysis | 454,227 | No check fails |
| `de4f368`, the others | 545,773 | `n2` fails in 7,687, and `n5` in 372. Nothing else fails |
| `6f4e202` | 100,000 | Every check fails somewhere except `n3` |

- **`n2` fails only in schedules with an early end, and `n5` only in those with an analysis.** The test asserts it.
- **`n3` was really tried in 4,346 of the million:** only there did the newest snapshot lack its second file. It held in the trials too, and its negative control shows that it can fail.

It ran in four parts, of which this is the first; the others start at 270000, 520000 and 770000.

```sh
CHRONOS_FROM=20000 CHRONOS_DRAWS=250000 cargo test --release --lib no_drawn_schedule_breaks_the_repaired -- --nocapture
```

### The older commit's two failures on the real program

Output: [`real-program.txt`](data/exp-0096/real-program.txt).

| | `6f4e202` | Repaired |
|---|---|---|
| The second registration killed when it had removed the files | The adapter is registered and **its files are gone, 5 of 5** | Files there, 5 of 5 |
| Two processes write one `meta.json` for 8 s, a third reads it | **Empty in 21,005 of 360,587 reads** | 0 of 379,595 |

- With one writer, 0 of 343,974 reads found an empty file. So this needs two processes, and `FORMAT.md` promises completeness after a kill, which held.
- The first trial places the kill by replacing two functions of the test process. How likely it is without that is not known.
- In the repaired program the second process holds the lock, so the kill comes before the first one registers. The model says the same: the scenario's two faults never strike, since the second finds the adapter already there.
- "Repaired" is `6264cbb`, whose tree is the one of `de4f368`.

### Can the tests see a wrong model?

Ten places in `check.rs` report a failure, and each has a negative control. The reviewer put 29 errors into a copy, and nine passed unnoticed. New tests were written for those nine. Then 20 errors were tried again, among them the nine:

| Error put into the model or the checker | Tests that fail, of 28 |
|---|---|
| State file without the rate (repair T1 taken away) | 8 |
| meta.json before the last batch (repair T6) | 6 |
| No lost-records finding | 4 |
| Register without the lock | 4 |
| Fallback without a warning | 6 |
| Goes on one step too far | 9 |
| Version not counted up | 4 |
| Random numbers not restored | 9 |
| Events lost at close not counted (one of the nine) | 1 |
| Failed snapshot gives no finding (one of the nine) | 1 |
| Second file written although the snapshot is gone (one of the nine) | 1 |
| No room for the findings is an error (one of the nine) | 2 |
| A half record is read as not there (one of the nine) | 1 |
| Failed writes leave their temporary file (one of the nine) | 1 |
| n7 does not look when a record is replaced (one of the nine) | 1 |
| n2 does not see a skipped step (one of the nine) | 1 |
| n2 does not compare random numbers (one of the nine) | 1 |
| The scheduler steps although the run was stopped | 3 |
| Stop saves no snapshot | 1 |
| n5 is not judged after an analysis from outside | 7 |

These builds were less optimized than the released one, apart from the first two.

## A change to a shared format

NeuralSurgeon's repository uses SHA-256, so a commit has 64 hex digits and not 40. Chronos's readers of predictions and observations now take either length, and nothing between. The full name is kept; a short one would say less than it seems to.

**Three readers still ask for 40:** the campaign schema in IntelligenceOS, and in Chronos the campaign file and the regression corpus. That has to be settled before N3, as ADR-0073 now says.

## Review

An AI agent that wrote neither side reviewed the models at `b794a55`, before this record ([review and answers](ai-review-neuralsurgeon-model.md)). It found T13, T14, the nine unnoticed errors, and that `n5` said more than the documents. The models here are the corrected ones; **the corrections themselves were not reviewed again.**

## Limits

- **Whoever wrote the models knew the trials and the repairs.** Agreement shows that the rules suffice, not that they were predicted.
- **Not modelled:** `tensors.json`, histograms, the black box, watching, surgery other than `stop`, several optimizers and gradient scalers (T10 to T12), distributed training, experiments, and writing out after a time.
- **An adapter's folder does not change while it is registered.** The real program computes the digest before it copies, and does not compare them.
- **A disk has room or has none.** An empty file or folder always finds room. Loss of power and changed bits are not modelled.
- **Ticks are an order and no lengths of time.** Nothing here says how likely an order is.
- **One fault at a time in the table.** Up to three at once are only drawn, not tried out completely.
- macOS and Windows were not tried.

## AI assistance

Claude wrote the models, the checks, the trials and this record. Another session wrote NeuralSurgeon's repair. The student should be able to explain why a snapshot made in the middle of an iteration needs a second file, why ending inside `optimizer.step()` leaves the scheduler one step behind, why the last batch must be written before the run says `ok`, and why a lock around the last write alone would not save the version numbers.
