---
title: "AI review of the harness for Constellation's executor, and the answers"
type: experiment
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# AI review of the harness for Constellation's executor, and the answers

The reviewer was a separate AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It had reviewed the model before. It got the harness at `bce949e`, before anything was published, wrote 33 schedules and a generator of its own, put mistakes into copies of the harness and of Constellation, and compared the results with the model. Its [report](data/ai-reviews-2026-12-31/constellation-harness.txt) is kept as it was written. [EXP-0109](EXP-0109-constellation-harness.md) describes the corrected harness.

**Its verdict: "the committed T1–T5 schedules (and T6) reproduce as claimed. But the harness meets its own 'shown wrong if' condition twice."**

## Findings and answers

| | Finding | Answer |
|---|---|---|
| 1 | A kill before the last step could land on `hostname`, a program that the runtime starts, and the witness accepted it | **Right.** Only the task's own process is followed, and the witness asks for all steps before a kill |
| 2 | An operation could land on another device than the scenario says. Placer and witness held the same wrong rule: late work that comes back as failed put the device out of the run | **Right.** The rule is corrected in both. It is also compared with the rule of the checks, which was written apart |
| 3 | `build.sh` could not build: it took only its own folder from the commit | **Right.** Seen by the author at the same time, and corrected |
| 4 | When Constellation really used a device it must not use, the run was thrown away as inconclusive | **Right.** What fails before the run leaves its schedule counts now |
| 5 | A task that never ran was accepted | **Right.** It is inconclusive |
| 6 | The witness shares the reader of scenarios with the placer, and the self-check could not see a mistake there | **Right.** The self-check has a second reader, and looks for single faults by the words of the file |
| 7 | The self-check tested one form of each check, not the check | **Right.** It breaks each rule of each check, 33 in all |
| 8 | How a run ended is unknown if its task is killed, and the output did not say so | **Right.** Those checks say "not observable" |
| 9 | The record and the files had no limit; a loop could fill the memory | **Right.** 100,000 lines, and small files only |
| 10–16 | Texts, a relative path, an unsafe function | **Corrected.** One stays: no scenario shows "one recovery too few" in Constellation |

## The second look

The same agent looked at the corrections, at `2c6d7f9` ([report](data/ai-reviews-2026-12-31/constellation-harness-second-look.txt)). "Most of the findings are answered. One new fault comes with the diff."

| | Finding | Answer |
|---|---|---|
| A | A correct run became inconclusive when a `free` had too little memory before a new plan: 27 of 72 such schedules | **Right.** Only memory of an earlier run is passed over. The older rule was wrong too, and the new comparison brought it to light |
| B | A task that breaks down lost what the checks had seen | **Right.** It stays inconclusive, because it may be the harness's fault, and what was seen counts |
| C | At `0a79ab6` the two rules were compared in one direction only | **Right.** In both directions now. The reviewer's mistake, put into both places at once, is noticed |
| D | The self-check tested only part of the reader; four of its eleven mistakes were noticed by nothing | **Right.** All eleven are noticed |
| E | "All checks hold" also covered checks that saw nothing | **Right.** They are named |
| F, G | A task hides the pass of another one; one comment in the code admits a gap | **Written down.** Both are on the safe side |

The reviewer has not seen the version after this look, `728e628`. Its schedules, its generator and its mistakes ran on that version again, by the author.

## Limits of this review

One Linux container, no GPU. The reviewer did not look at the workflow on GitHub, at running without administrator rights, or at the prices beyond reading. Author and reviewer are both language models and can miss the same thing.
