---
title: "EXP-0124 — What did the recorded campaigns pass over in silence? (ADR-0074)"
type: experiment
status: verified
created: 2027-01-02
updated: 2027-01-02
tags: [chronos, experiment]
---

# EXP-0124 — What did the recorded campaigns pass over in silence? (ADR-0074)

## Question

A campaign compares runs of a real program with predictions. Until now it said nothing about a predicted measurement or exit code that a run did not have, and it only counted a check that nobody could see. [ADR-0074](../05-decisions/0074-commit-names-of-64-digits.md#added-2027-01-02-what-nobody-saw) ends that for new campaigns. What was passed over in the 15 recorded ones, and would the new rule have noticed it?

**Nine of the 15 passed something over. No result changes:** each campaign has the same status, gaps, verdicts and report as before. Six passed nothing over.

- **The checks that nobody could see were in the records already,** with their numbers, apart from the exit codes. Among them are four predicted failures of Constellation, which its record does not count as seen.
- **Missing measurements were named in five records and not in four:** ComputeMesh 1.3.0 ([EXP-0069](EXP-0069-computemesh-1.3.0-campaign.md)) and the three campaigns on Sandbox ([EXP-0090](EXP-0090-sandbox-campaign-runs.md)). None of them hides a wrong result: each has a reason, given below.
- **Exit codes were never compared in the two ComputeMesh campaigns,** and neither record says so. Jobs ended in 120 and 70 runs, and the predictions name their exit codes. The harness writes the older observation format, which has no place for them.
- **Three cases at ComputeMesh 1.7.0 had nothing to judge, and no record said so.**

This is about how Chronos compares. It is no new evidence about any of the five programs.

## Setup

- Program: Chronos built from a clean tree at the commit named in [the data](data/exp-0124/passed-over.txt).
- Input: the 15 campaign files in `rust/campaigns/` and the runs recorded for them. The runs of Constellation and IntelligenceOS were split into one file per run by the tests `the_runs_are_as_recorded`, as before.
- Each campaign was compared three times: as it is; as a copy of version 3 with an empty `not_seen`; and as a copy of version 3 that names, for all scenarios, what the first comparison said was not seen. The copies were made by [a script](data/exp-0124/v3.py.txt) and are not kept. **Filling `not_seen` from the result is allowed only in this trial.** In a real campaign it is written before the runs, with a reason for each item.

## Results

"Nothing to judge" means that the real run said so. In the first of these columns every run of the model judged the check. In the second only some did, so it can be a true answer, and it leaves no gap.

| Campaign | Runs compared | Checks not seen, with the exit code | Measurements missing | Nothing to judge, the model always | Nothing to judge, the model sometimes | Gaps recorded | Gaps, version 3, empty list | Gaps, version 3, all named |
|---|---|---|---|---|---|---|---|---|
| `codeproof-1.0.0-rc.5-log` | 330 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| `codeproof-1.0.0-rc.14-log` | 819 | 0 | 0 | 0 | 2 runs | 1 | 1 | 1 |
| `computemesh-1.3.0-services` | 460 | 15 | 8 | 40 runs | 0 | 0 | 460 | 40 |
| `computemesh-1.7.0-services` | 309 | 15 | 8 | 50 runs | 0 | 1 | 310 | 41 |
| `sandbox-authority-b5bd38c` | 400 | 1 | 1 | 20 runs | 0 | 0 | 80 | 20 |
| `sandbox-authority-4ede5de` | 460 | 3 | 1 | 40 runs | 1 run | 0 | 130 | 40 |
| `sandbox-authority-169912a` | 460 | 3 | 1 | 30 runs | 30 runs | 0 | 120 | 30 |
| `neuralsurgeon-run-6f4e202` | 590 | 0 | 0 | a gap already | 0 | 10 | 10 | 10 |
| `neuralsurgeon-run-afa2700` | 1630 | 0 | 0 | a gap already | 0 | 10 | 10 | 10 |
| `constellation-exec-0a79ab6` | 4560 | 5 | 2 | a gap already | 0 | 0 | 680 | 0 |
| `constellation-exec-0a79ab6-program` | 170 | 8 | 5 | a gap already | 0 | 0 | 170 | 0 |
| `constellation-exec-f38e3d1` | 4920 | 5 | 2 | a gap already | 0 | 0 | 1000 | 0 |
| `constellation-exec-f38e3d1-program` | 240 | 8 | 5 | a gap already | 0 | 0 | 240 | 0 |
| `intelos-control-209ae9f` | 5870 | 0 | 0 | a gap already | 0 | 0 | 0 | 0 |
| `intelos-control-f9a021b` | 6170 | 0 | 0 | a gap already | 0 | 0 | 0 | 0 |

**Why they were missing.** In the harnesses' code each has a reason:

- **ComputeMesh, eight measurements:** they count things inside the coordinator, which the harness cannot see. `health_kills` and two others are missing only in part of the runs.
- **Sandbox, `attempts_launched`, in 20 to 30 runs:** when the daemon is killed before an attempt shows a sign of life, nobody knows if it was launched. The harness leaves the number out instead of guessing. That is right. It should have been said.
- **Constellation, two to five:** a task that was killed does not say how its run ended, and the unmodified program shows nobody its calls to the devices.

**The rule of version 2 would have found gaps in the five campaigns of version 1 on ComputeMesh and Sandbox.** In 20 to 50 runs of each, the model always judges a check and the harness has nothing to judge. So the two do not mean the same by it.

- **Known before:** `s2` in `replica-stale-report` and `h4` in `service-stop-while-held` (EXP-0069), and `b4`, `b19` and `b20` (EXP-0090).
- **Not in a record until now,** all at ComputeMesh 1.7.0: `h4` and `s5` in `service-stop-not-saved-before-its-start`, and `s5` in `service-stop-not-saved-during-backoff`. Ten runs each. [EXP-0123](EXP-0123-computemesh-1.7.0-campaign.md) counts only where the checks were exercised. I did not look for the reason.

Version 3 does not let a campaign excuse these, so they stay gaps in the last column. A next campaign on these programs has to settle them first.

**Broken on purpose.** I broke 23 lines of the new code in a copy, one at a time. A test notices each ([list](data/exp-0124/changed-copies.txt)). Two were noticed only after I added tests for them.

## Review

An AI agent that wrote none of it [reviewed the first version](ai-review-campaign-version-3.md) ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It found three errors and several weak spots, all corrected before these numbers were made. The corrections were not reviewed again.

## Limits

- **The list only makes a silence visible.** It cannot say if a reason is true. A reviewer has to.
- **A harness can still be wrong aloud.** A check that says "pass" without looking is a matter for damaged copies, not for this rule.
- **A prediction does not say if every run of the model took a measurement.** A run that rightly lacks one leaves a gap until the file names it. Too many gaps are better here than too few.

## AI assistance

Claude Code wrote the rule, the code and this record, after the owner agreed that the comparison should report missing measurements. The student should be able to explain why "no discrepancy" says little without "and nothing was missing", and why the list must be written before the runs.
