---
title: "EXP-0091 — What came of the Sandbox campaign: a review, three small failures, a gap"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# EXP-0091 — What came of the Sandbox campaign: a review, three small failures, a gap

S5 of [ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md). The campaign had no discrepancy ([EXP-0090](EXP-0090-sandbox-campaign-runs.md)), so there is none to sort. Three things were left: a review by somebody else, the three new failures as small as they can be, and a report.

- **The campaign holds,** says an [independent AI review](ai-review-sandbox-campaign-runs.md) that read the raw logs itself. It also says that the agreement proves less than EXP-0090 claimed. That is corrected there.
- **The three new failures are in the regression corpus,** as `SB-1` to `SB-3`. All three are real defects (kind 4 of ADR-0052 §7), and all three are repaired.
- **One gap that the review found is closed:** at `169912a` a revocation waits for no other one's file, in ten of ten runs. At `4ede5de` it waited 3 s.
- **No new fault of Sandbox was found.**

**The runs here were made on the development machine,** with its own builds of the three commits. They are tests of the real program, and they do not belong to the campaign.

## The three failures

| Entry | What happens | Same cause as | Fails at | Repaired by |
|---|---|---|---|---|
| `SB-1` | A capability is revoked and the revocation cannot be stored. The attempt under it still succeeds | T1 | `b5bd38c` | `5b294e4` |
| `SB-2` | A capability is revoked while an attempt's outputs are read. It still succeeds | T6 | `b5bd38c` | `5b294e4` |
| `SB-3` | An attempt is revoked and the revocation's file is slow. Its outputs are read on for as long | T20 | `4ede5de` | `b61e2c4` |

**They are not new causes.** The trials had shown each cause for an attempt or a command. What the model added is that it also reached capabilities and the reading of outputs.

### As small as they can be

| Scenario | Left out | Needs |
|---|---|---|
| `capability-not-stored` | nothing | one attempt, one revocation, one fault |
| `small-capability-revoked-while-read` | both faults and the second attempt of `outputs-capability-revoked` | one attempt, one revocation, **no fault** |
| `small-read-on-while-the-file-is-slow` | one fault and the second attempt of `outputs-revoked` | one attempt, one revocation, one slow file |

`chronos minimize` showed what can go. It also shortens every time to a few ticks, which the harness cannot place. So the times are the campaign's, and a test asks for the campaign's distances and for one result at every speed.

`SB-2` keeps the campaign's scenario. The small one fails `b1` as well as `b2`, and an entry names one check.

## The gap: a revocation while another file is slow

The review found that `b25` had agreed 270 times without being at risk. `small-revoked-while-another-file-is-slow` puts it at risk: attempt `a2`, which does not exist, is revoked with a file that takes 5 s, and 2 s later attempt `a1` is revoked.

| Commit | The second revocation's row came | |
|---|---|---|
| `b5bd38c` | 3 s after it was asked for, when the first file was there | It does not promise `b25` |
| `4ede5de` | the same | It does not promise `b25` |
| `169912a` | at once, 3 s before the first file was there | `b25` holds |

So the check can now tell the versions apart. `b24` still has only trial T19: a start whose lease is over before its launch does not meet the campaign's rule on distances.

## Runs

| Scenario | Runs that count | Agree | Failures, as predicted |
|---|---|---|---|
| `small-capability-revoked-while-read` | 30 | 30 | `b1` and `b2` at `b5bd38c` |
| `small-read-on-while-the-file-is-slow` | 30 | 30 | `b1` and `b2` at `b5bd38c`, `b22` at `4ede5de` |
| `small-revoked-while-another-file-is-slow` | 30 | 30 | none |

- **Reading stopped 0.09 to 0.10 s after the revocation at `169912a`,** and 1.51 to 1.60 s after it at `4ede5de`. The daemon lived in both, which was missing from the campaign for one of its two scenarios of `b22`.
- **Ten more runs do not count,** because the machine stood still. The harness repeated them. They are in `not-counted/`.
- **A mistake:** the third scenario first ran 30 times before its predictions were written, because a command before it had failed unnoticed. Those runs are in `trial/` and count for nothing. The predictions were then written, committed and pushed (`a1027e9`), and the 30 runs above came after. All 60 had the same outcome.

## Reproduce

```sh
chronos corpus-check rust/corpus                     # 9 of 9 entries behave as recorded
python3 -I harness.py BUILD OUT rust/differential/sandbox-authority-small/*.json --runs 10 --jobs 2     # Sandbox code/tests/chronos-authority
```

## Limits

- **Small and few.** Three scenarios on one machine, and what is slow here is slowed on purpose.
- **`corpus-check` tests Chronos's models.** It does not show that Sandbox stays repaired. Only tests in Sandbox can.
- **The Sandbox maintainer has not reviewed this.** An AI agent's review does not replace that where a campaign file asks for it.
- What EXP-0090 names as untested stays untested.

## Data

[`data/exp-0091/`](data/exp-0091/runs-169912a.txt): predictions, observations, comparisons (also of the campaign's runs that the entries name), trial runs, runs that do not count, and what the harness printed.

## AI assistance

Claude made the scenarios, ran them and wrote this record. Another AI agent reviewed the campaign, not this record. The student should be able to explain why the reviewer's finding on `b25` matters: a check that was never at risk can agree 270 times and say nothing.
