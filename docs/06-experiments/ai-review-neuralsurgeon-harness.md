---
title: "AI review of the harness for NeuralSurgeon, and the answers"
type: experiment
status: verified
created: 2026-12-28
updated: 2026-12-29
tags: [chronos]
---

# AI review of the harness for NeuralSurgeon, and the answers

The reviewer was a new AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It read the harness at `18e60bf`, wrote scenarios of its own, broke copies of the harness on purpose, and compared runs with the model. Its [report](data/ai-reviews-2026-12-28/neuralsurgeon-harness.txt) is kept as it was written. These are commits of NeuralSurgeon's branch `claude/chronos-run-harness`.

**It found that N2's own test failed:** a fault could land too early without being noticed. That is corrected.

## Findings and answers

| | Finding | Answer |
|---|---|---|
| 1 | A kill "after" a step of more than one call can come before the step is done, and the run counts | **Right, serious.** The step is over when the next one begins, and the second part checks it |
| 2 | `build.sh` can label one commit's source as another's | **Right, serious.** It refuses a folder that has a source, and the harness compares the digests |
| 3 | Nothing checks where a full disk ends, or that a fault was due | **Right.** Both are checked, and the place comes from the scenario and not from the coordinator |
| 4 | The harness's own check would not notice if most of the evidence were ignored | **Right.** It now alters each piece of evidence by itself |
| 5 | `n4` passes when nothing was trained | **Right.** It asks for a trained step |
| 6 | A resume that is killed while loading is not judged | **Right.** `n2` and `n3` judge the file that it had opened |
| 7 | CI is green when most known results change | **Right.** All 106 are compared |
| 8 | The README leaves out six things | **Right.** Added |
| 9 | The token stays in the clone's settings during the installation | **Right.** It is removed right after the fetch |

The reviewer's eight scenarios then agreed with the model, after one more correction: `n1` counted `tensors.json`, which the model does not know.

## The second look

The same agent looked at the corrections at `5a0e9cd` ([report](data/ai-reviews-2026-12-28/neuralsurgeon-harness-second-look.txt)). **All nine are repaired.** It found no wrong pass and no wrong fail.

| | Finding | Answer |
|---|---|---|
| 1 | A run is thrown out if an event finds a full disk | **Right.** The failed write is the evidence |
| 2 | A kill after a lock that was taken at first is always thrown out | **Right.** An attempt that failed is not the step |
| 3 | The harness's own check does not notice missing entries in the tables of the second part | **Right.** It counts its cases now |
| 4 | One README line is untrue for four entries | **Right.** Corrected |
| 5 | `--known` with an unknown name ends in a crash | **Right.** It says so |
| 6 | A kill after an optimizer step comes slightly late if a snapshot is due | **Right, and it stays.** Two calls come first that change nothing |

All twelve of its scenarios agree with the model now. The answers to the second look were not reviewed a third time.

**The reviewer did not find the unseeded generators** ([EXP-0100](EXP-0100-neuralsurgeon-harness.md#what-was-wrong-on-the-way)). Repeating every scenario did.

## The harness for afa2700

The harness was extended for NeuralSurgeon's commit after T17 to T19, for N3 and N4. Another new agent that wrote neither side reviewed that change before it was committed ([report](data/ai-reviews-2026-12-28/neuralsurgeon-harness-kept.txt)). It ran the harness, planted errors in it and in NeuralSurgeon, and wrote scenarios of its own.

**Its verdict: the three older commits behave as before, and three things need work.** The excuse in `n5` was not what `FORMAT.md` says, the harness's own test failed at the new commit, and a fault at the last heartbeat could strike at any other.

| | Finding | Answer |
|---|---|---|
| 1 | The harness's own test counts 69 pieces of evidence and expects 66 | **Right.** It is a count, and it is current again |
| 2 | `n5` stays silent if NeuralSurgeon leaves out the last heartbeat of a run | **Right, serious.** Such a run is excused nothing. The harness's own test now takes that line out of a copy of NeuralSurgeon, and `n5` fails |
| 3 | `n5` fails in a case that `FORMAT.md` names: a run that was busy, had a heartbeat, and then stood still in its end | **Right.** What counts is how old the heartbeat is when the run comes to its last one. `n5-slow-run-twice` shows it |
| 4 | The age is counted from the writing of the heartbeat, and NeuralSurgeon counts from the time in it | **Right.** The time is read from the file. `n5-slow-run-old-heartbeat` shows it |
| 5 | A fault "at the last heartbeat" can strike at any other, and nobody notices | **Right.** The second part asks whether the writing thread is done and `tensors.json` was the last file before it |
| 6 | Half of the excuse is tested by nothing: that findings may stay only after a kill | **Right.** Five new alterations. The three planted errors that it names are noticed, and two more |
| 7 | The death of the wrong process is taken as an excuse | **Right.** Only the one who had to remove the findings counts: the run before its end, the analysis after it |
| 8 | `n2` does not look at the weights once a rate differs | **Right.** It looks at the first step with another rate too. After that it does not, and the README says so |
| 9 | The exit status 2 of `neuralsurgeon analyze` is nowhere, and the README says that it is kept | **Right.** The observation has it |
| 10 | The digest called `binary_sha256` is that of a list, the archive's digest is not checked, and leftover files of Python are ignored | **Right.** The README explains the first. The second is checked before each use, and such a folder is refused |
| 11 | Two excuses of `n2` have no scenario of their own | **One has: `t18-late-error-later`.** That the other holds only after Ctrl-C was still tested by nothing until the second look |

**Findings 2, 3, 4 and 7 were in the model too,** because the rule is written twice, once in each program, by the same author. Two reviews of the model had not found them. Both were corrected.

The same agent looked at the corrected state, and this time at the rule in the model as well ([report](data/ai-reviews-2026-12-28/neuralsurgeon-harness-kept-second-look.txt)). It ran 72 of its own scenarios on the real program: 60 counted, and in all 60 the harness and the model said the same about `n5`.

| | Finding | Answer |
|---|---|---|
| 1 | A run that had its last heartbeat in time and stood still only after it is excused, and `FORMAT.md` does not name that | **Right, in both programs.** It is excused no more. The real program does it: `t20-end-stands-still`, a second form of T20 |
| 2 | An analysis that saw the end and left its findings there is excused if the run was killed | **Right, in both programs.** It has to remove them, whoever was killed. The harness's own test alters a copy of NeuralSurgeon in this way, and `n5` fails |
| 3 | One of the planted errors is still not noticed: a lost call of the scheduler is allowed after every kind of end | **Right.** A new alteration notices it |
| 4, 5 | Two sentences of the README are loose | **Corrected** |

**The 118 predictions of N3 are the same before and after all of this.** The agent has not looked at the last corrections. They were tested by the scenarios, the alterations and the planted errors named here.

## Limits of this review

One Linux container for each. The workflow on GitHub, arm64 and other versions of torch were not checked. Author and reviewer are both language models and can miss the same thing.
