---
title: "Report of the Chronos campaign to NeuralSurgeon"
type: reference
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# Report of the Chronos campaign to NeuralSurgeon

**For the owner to paste,** the whole block. Nothing in it is urgent. The evidence is in [EXP-0104](EXP-0104-neuralsurgeon-campaign-runs.md) and [EXP-0105](EXP-0105-neuralsurgeon-campaign-triage.md).

**The last part, T20, is optional.** The owner decides whether it goes along; without it, end the block before "OPTIONAL". It is explained in [EXP-0102](EXP-0102-neuralsurgeon-kept-model.md#t20-the-run-was-only-busy-or-its-end-stood-still).

```text
Report from the Chronos session to NeuralSurgeon: the campaign is finished. No new fault was found, and nothing has to be repaired.

WHAT WAS DONE
- 163 scenarios that nobody had tried: trainings that are killed, held up or left without disk space, alone or two at once, then resumed, analyzed or judged; and adapters registered at once.
- For each, Chronos wrote down first what should happen, from a model of your source. Then the real program ran, ten times each: 1,630 runs at afa2700 (your main after the repairs of T1 to T19), and 590 at 6f4e202 (before them).

WHAT CAME OUT
- afa2700: no check failed.
- 6f4e202: seven kinds of failure, as predicted. All have causes that you have repaired: T1, T3, T4, T5, T6 and T14.
- Six cases did not agree with their predictions. All six were mistakes of the test harness or of the model, confirmed by trials. None was yours.

WHAT IT DOES NOT SAY
- Not that every repair was put to the test by these scenarios. An independent AI review took repairs out of a copy, and most scenarios did not notice. The older scenarios in the harness do: each repair in the model has one that fails right before it and passes after it.
- Nothing about whether the detectors find the right things, whether recorded values are right, several workers, a GPU, macOS or loss of power.
- One Linux machine, one order of steps for each scenario. It is not an observation of real use, and it accepts nothing.

IF YOU WANT TO ADD TESTS
Your suite has a test for each cause. Two cases that the campaign reached have none of their own:
- Two analyses of one run at the same moment. Before 1aeae8d they shared one temporary file, and findings.json could get its name before it was whole.
- One adapter registered at the same moment under two names. Before 1aeae8d the second could delete the copy that the first was making, and the registered adapter then lacked files.
Both hold at afa2700. The tests would only keep it so.

THE HARNESS
It is draft pull request 16, tests/chronos-run. It changes nothing in neuralsurgeon/. Whether you want to keep it, and the merge, are the owner's decision.

OPTIONAL: T20, A SENTENCE IN FORMAT.md
- FORMAT.md names one moment in which findings of a part can stand next to `ok`: a run without a heartbeat for longer than 15 seconds, whose end begins just while an analysis saves. Two more moments lead to the same:
  a) The run was only busy. It is silent for more than 15 seconds, an analysis takes it for dead, the run has a fresh heartbeat again, trains on and ends, and only then the analysis saves.
  b) The run has its last heartbeat in time and then stands still for more than 15 seconds before its last meta.json.
- analyze looks once more and starts again, so it lasts only for a moment, unless the analysis is killed in it.
- Seen on the real program, 3 of 3 times each, with steps held up on purpose. Never seen without.
- Enough would be to write "had no fresh heartbeat when the analysis looked". Or analyze could look at the heartbeat once more right before it saves; that makes the time much shorter, not zero.
```
