---
title: "EXP-0123 — Does ComputeMesh's repair of the lost stop hold? (ADR-0078)"
type: experiment
status: verified
created: 2027-01-02
updated: 2027-01-02
tags: [chronos, experiment]
---

# EXP-0123 — Does ComputeMesh's repair of the lost stop hold? (ADR-0078)

## Question

[EXP-0069](EXP-0069-computemesh-1.3.0-campaign.md) found fault C1-1 in ComputeMesh 1.3.0. A service was stopped while the disk refused writes, and the client was told that the stop had failed. After a restart the
service stayed down all the same. ComputeMesh repaired that in 1.4.1. Does the newest release, 1.7.0, keep what its documents promise?

**Yes, in all schedules that were run.** 309 of 310 runs could be judged, and every one is as predicted. A service whose stop failed runs again after the restart, and a stop that the client repeats lasts.

**But one way to lose such a service is left.** The [AI review](ai-review-computemesh-1.7.0.md) found it, and no scenario tried it: after a failed stop, ComputeMesh's clean-up of finished jobs deletes the service, and no restart brings it back.

**Implementation tests** of ComputeMesh on one host. They do not show that the repair holds under every schedule, and they accept nothing.

## Setup

- **Plan:** the [campaign file](../../rust/campaigns/computemesh-1.7.0-services.json), committed in Chronos `b222d56` before its first run. The model (`157b47b`) and the predictions
  ([EXP-0122](EXP-0122-computemesh-1.7.0-predictions.md), `2b6d35c`) were committed before any real run of 1.7.0.
- **Target:** the published archive of ComputeMesh 1.7.0, `88b176efd77a075d137f4952217bd346a0bf7f95`, a research pin. Binary `a5463c13…`. The digest of `SHA256SUMS` comes from the release itself, because
  `evidence/release-candidates` holds nothing for 1.7.0.
- **Harness:** `tests/differential-1.7.0/` at `28f719d`, in draft [computemesh#79](https://github.com/Marioiubas/computemesh/pull/79). Its 45 tests of the judges passed.
- **Trials before the campaign:** one run of each scenario on 1.7.0, and one of each lost-stop scenario on 1.3.0. In the first try the two scenarios with a second restart ended in an error of the harness, which
  was repaired. So every result was known once before the campaign began. Neither the model nor a prediction was changed after that.
- **Runs:** 2027-01-01T23:09Z to 2027-01-02T00:17Z on this session's Linux machine, ten of each of the 31 scenarios, eight at a time. One campaign, no repeats.

## Results

| | Runs | Verdicts | Agree | Predicted failure reproduced | Not exercised | Not observable | Discrepancies |
|---|---|---|---|---|---|---|---|
| All 31 scenarios | 309 of 310 | 11,263 | 5,739 | 20 | 1,018 | 4,486 | 0 |

**The nine lost-stop scenarios.** The control is the released 1.3.0 under the same harness, ten runs each.

| `service-stop-not-saved…` | 1.7.0: starts, at the end | 1.3.0: at the end | Does the control show the fault? |
|---|---|---|---|
| (the original) | 2, runs | **stopped, s1 fails** | yes |
| `-two-replicas` | 4, both run | **both stopped, s1 fails** | yes |
| `-before-its-start` | 1, runs | **stopped, never started, s1 fails** | yes |
| `-short-hold` | 2, runs (9 of 10 runs count) | stopped, s1 fails | seen, but the runs do not count |
| `-again-after-restart` | 2, stopped | stopped since the first stop, s1 fails | seen, but the runs do not count |
| `-second-restart` | 3, runs | stopped, s1 fails | seen, but the runs do not count |
| `-during-backoff` | 4, runs | runs | no, and the runs do not count |
| `-killed-while-held` | 2, runs | runs | no: nothing was saved, so nothing is wrong there |
| `-again-in-time` | 1, stopped | stopped | no: the second stop was saved |

40 of the 90 control runs are inconclusive, in four scenarios, all ten runs each. 1.3.0 waits twice for the disk, and after the restart its service is not there. So it cannot follow those schedules, and the harness says so.

**The one predicted failure** is `h4-no-orphans`: a killed worker leaves its replica's process behind (20 of 20 runs). It is a hypothesis, no promise of ComputeMesh.

**The 22 old scenarios** behave as on 1.3.0.

**Checks that were really exercised:** `s3` and `s3c` in all 309 runs, `s1` in 299, `s6`, `i7` and `h3` in 139 each, `s5` in 119, `s2` in 110, `h4` in 40. 14 further checks see nothing from outside. The comparison of `chronos campaign` is
silent when a measurement is missing. Ten kinds are missing. All ten exist only in the model, as before.

## The run that could not be judged

`service-stop-not-saved-short-hold`, run 9. The scenario means the end of the replica to be saved at its *first* try. That end reaches the coordinator about 0.3 to 0.5 ms after the stop. In nine runs it came after the saving
thread had begun its round with the stop, and had a round of its own. In run 9 it came just in time for the same round, was refused together with the stop, and was saved by the next try 1.5 s later. The service ended as in the
other nine.

**It counts for nothing:** the rule was fixed before the runs. So the campaign stays `incomplete`. The model knows only the more common order. The less common one is what the original scenario shows.

## What the review added

An AI agent that wrote neither side [reviewed the campaign](ai-review-computemesh-1.7.0.md). It supports the result and corrects how far it reaches.

**A service can still be lost (new, `C1-2` in the [report](computemesh-1.7.0-report.md)).** I repeated it with [my own script](data/exp-0123/after-review/retention-trials.py.txt) on the released 1.7.0 ([output](data/exp-0123/after-review/retention-trials.txt)):

| What the client did | Jobs kept | Trials | After the restart |
|---|---|---|---|
| The stop failed, then other jobs finished | 2 | 5 | the service is gone: `no job 1` |
| The same with the default settings, and 1,002 other jobs | 1,000 | 3 | the service is gone |
| The stop failed and was repeated, as the documents advise | 2 | 5 | gone, as the client wanted |
| No stop (the control) | 2 | 5 | the service runs again |

**The evidence about the nine lost-stop scenarios is narrower than their number.**

- In **three** the old release fails in runs that count: the original, `-two-replicas` and `-before-its-start`.
- In **three more** it fails too, but those runs were counted as inconclusive. The campaign file had said that s1 must be seen to fail there. That was not met. For `-short-hold` the reviewer closed the gap: it took the repair
  out of 1.7.0, and s1 failed in a run that counts. In `-again-after-restart` and `-second-restart` the run without the repair is inconclusive again, because the harness calls a service that does not come back a missed moment.
- In **the last three** the fault was never seen. They show that the repair broke nothing there. They do not show that it works.

**Nobody asked if a service that came back also works.** A replica that is "running" but never ready passes every check and the comparison. In the raw data of all 310 runs the reviewer found every running replica ready and alive.

## Data

In [`data/exp-0123/`](data/exp-0123/runs.txt): the 310 observations, a table of all runs, the report of `campaign`, one comparison for each scenario, and the records of the first run of each scenario. The control is in
[`data/exp-0123-control/`](data/exp-0123-control/runs.txt). The logs of the processes are not kept, because they print tokens.

```sh
rust/target/release/chronos campaign rust/campaigns/computemesh-1.7.0-services.json docs/06-experiments/data/exp-0123 OUT
```

## Limits

- **Linux x86-64 only,** one machine. Nothing here covers macOS, Windows, several hosts or a power cut.
- **One release.** 1.4.1 to 1.6.3 did not run.
- **The disk is held by a lock.** A full or broken disk may fail in other ways.
- **Ten runs of a scenario are one schedule ten times.** Only races inside the program differ between them.
- **The clean-up of finished jobs is in no scenario and not in the model.** That is how the fault above was missed.
- **The places of the faults were chosen by the author of the model and the harness.** Agreement says most about those places.
- **What else is new since 1.3.0** was not looked at, except where a service scenario touches it.

**Added 2027-01-02:** exit codes were not compared here. In 70 of the compared runs a job ended and the prediction names its exit code, but the harness does not write exit codes ([EXP-0124](EXP-0124-what-campaigns-passed-over.md)).

## AI assistance

Claude wrote the model and the harness, made the runs and wrote this record. Another AI agent wrote the review. No person has reviewed it. The student should be able to explain why a run on the old release belongs to a test of the new one.
