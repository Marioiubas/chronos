---
title: "AI review of the ComputeMesh 1.3.0 services campaign, and the answers"
type: experiment
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# AI review of the ComputeMesh 1.3.0 services campaign, and the answers

**The reviewer was an AI agent that wrote neither side** ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It started without the author's conversation and read the code and the data before the
conclusions. Its [report](data/ai-reviews-2026-12-24/computemesh-services.txt) is kept as it was written. The answers below are the author's.

**Its verdict:** the main conclusions stand, **with corrections**. The numbers of [EXP-0069](EXP-0069-computemesh-1.3.0-campaign.md) are exact. C1-1 is real: it happened in 2 of 2 runs of a
ComputeMesh 1.3.0 that the reviewer built. But the harness does not notice every violation: the reviewer put faults into ComputeMesh, and some were reported as "agree" or as no result.

## Findings and answers

| | Finding | Checked by the author | Answer |
|---|---|---|---|
| R1, medium | Some guards of the harness turn a real violation into "inconclusive", and `compare` then shows 0 discrepancies | A ComputeMesh that never restarts a replica, one run: s1 found it, the run was dropped, 24 `not_observable`, 0 discrepancies | **Right.** No run of the campaign was inconclusive, and CI fails on such a run |
| R2, medium | s3 compares the view with itself; s5 misses a kill that comes one failure late, and an `unhealthy` that is never shown | One run each: wrong port, kill after 4 failures, never `unhealthy`. All pass, 0 discrepancies | **Right.** "Only ready endpoints" and "health kills" say less than they seem to |
| R3, low | Health kills happened in four scenarios, and s5 is judged only for exec checks | Counted: `replica-stale-report` has nine ended processes in all 20 runs | **Right.** Corrected |
| R4, low | Of 4,090 "agree" per host, 2,830 are measurements, some of them copies; 14 of 23 properties are never observable | Counted: 1,030 checks, 230 outcomes, 2,830 measurements; the 14 confirmed | **Right.** Corrected |
| R5, low | The 460 runs are 23 results on two hosts, most predicted and seen before | Counted: one result per scenario and host | **Right.** Said in EXP-0069 now |
| R6, low | The s2 judge wants 2 s after the second exit that follows a stable run; ComputeMesh waits 1 s | Read in both sources | **Right.** An error of the harness (kind 2). No run reaches it |
| R7, low | The C1-1 entry leaves out its condition and is out of date; with the trial change `s3c` fails | Read; the control was not repeated | **Right.** Entry updated. The real fix, `c5da8ee`, counts that restart |
| R8, low | The samples are not committed, so s1, s3, s5 and s6 cannot be judged again from the repository; 240 restarts, not 220 | Read; the 240 were not recounted | **Accepted.** The bundles are in CI until 2027-03-22 and on the owner's Mac |
| R9, low | 35 dispatches name the wrong worker after a coordinator restart; h3 is weak | Counted: 17 on Linux, 18 on macOS | **Right.** No verdict uses it |

The author's runs used the reviewer's faulty build, after reading its changes, with the campaign's harness at `4aeee34`.

## What changes

- **No verdict of the 460 runs, no prediction and no data file.** The harness at `4aeee34` and its results stay as they are.
- **For the next harness for ComputeMesh:** a violation gets a failing check and never "inconclusive"; s3 connects to the endpoints; s5 counts failures and wants to see `unhealthy`; s2 follows
  ComputeMesh after a stable run; and faults put into ComputeMesh itself become a test of the harness. Until now only the judges were tested that way.
- **Earlier campaigns** used harnesses of the same line, so R1 and R2 very likely hold for them too. That was not checked.

## Limits of this review

The reviewer had no network and no macOS: it saw neither the released binaries nor the CI run. It ran 6 of the 23 scenarios with its plain build. One run per fault. Author and reviewer
are both language models and can miss the same thing.
