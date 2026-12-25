---
title: "AI review of Sandbox's fourth repair, and the answers (private)"
type: experiment
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# AI review of Sandbox's fourth repair, and the answers (private)

**Private until the repair is published.** The reviewer was a new AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the source before and after, the
[request](sandbox-authority-fourth-request.md), and helper scripts to start the real programs. It was not told that the author had results, or what they were. Its
[report](data/ai-reviews-2026-12-24/sandbox-fourth-repair.txt) is kept as it was written.

**Its verdict on `f70807d`: ready with corrections.** T16, T17 and T18 are repaired on Linux. It found no false success, no wrong row, no process left behind and no weakened test, check or invariant.

## Findings and answers

"Checked" is what the author ran, with the reviewer's scripts unless it says otherwise. "Before" is `66b7442`.

| | Finding | Checked | Answer |
|---|---|---|---|
| R1, medium, new claim, older behaviour | `brokerd.pid` is still removed too early if the broker's own child cannot die | Special build: gone after 10.02 s while the daemon stayed and blocked the next one; before: after 0.01 s | **Right.** [EXP-0083](EXP-0083-sandbox-fourth-repair-linux.md) had tried a disk that does not answer, where the file stays. Both are true |
| R2, low, new words | The cause given for T17 is wrong: one splice into the pipe is enough | A program without a broker: 20 of 20 answers with none or only the other direction spliced, 0 of 20 with this one | **Right, and the wrong cause came from the author's [fourth request](sandbox-authority-fourth-request.md).** The repair is right all the same |
| R3, low, new | The new test for T17 hangs instead of failing | Found by the author too, before the review: no result in 400 s | **Right** |
| R4, low, new | The new test for T16 fails on a very busy machine | 3 of 3 failed beside 12 busy loops on 4 cores, with "this machine is too slow for the test" | **Right.** It says nothing false about the program |
| R5, low, words | The first wait for killed processes counts against `wall_secs`, and ADR-082 does not say so | Special build: ended after 2.5 s, `wall_secs` 4: `timed_out`; 6: succeeded | **Right.** A sentence |
| R6, very low, words | `exec --plan` does not keep a stopping daemon | Gone after 1.6 s; before: 1.9 s | **Right.** A sentence |

The reviewer also read that `wall_secs` does not count time while the machine sleeps, now also for the result. That was not run. It belongs in ADR-082 as a sentence.

## Limits of this review

One Linux container, one kernel, debug builds, no real cgroup controllers, no KVM, no gVisor, no macOS. R1 and R5 used a changed build with a frozen process. Author and reviewer are both language models and can miss the
same thing.
