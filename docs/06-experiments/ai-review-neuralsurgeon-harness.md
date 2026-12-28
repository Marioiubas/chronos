---
title: "AI review of the harness for NeuralSurgeon, and the answers"
type: experiment
status: verified
created: 2026-12-28
updated: 2026-12-28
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

## Limits of this review

One Linux container. The workflow on GitHub, arm64 and other versions of torch were not checked. Author and reviewer are both language models and can miss the same thing.
