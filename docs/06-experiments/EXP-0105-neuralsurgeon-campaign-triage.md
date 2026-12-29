---
title: "EXP-0105 — What came of the NeuralSurgeon campaign (ADR-0073, N5)"
type: experiment
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# EXP-0105 — What came of the NeuralSurgeon campaign (ADR-0073, N5)

## Question

In [EXP-0104](EXP-0104-neuralsurgeon-campaign-runs.md) six of 222 cases did not agree with their predictions. What caused each? And what is left for NeuralSurgeon?

- **None of the six is a fault of NeuralSurgeon.** Four are errors of the harness and two of the simulator. Trials that put the cause in or take it out confirm each.
- **No new fault of NeuralSurgeon was found.** The seven kinds of failure that the campaign saw at `6f4e202` have causes that were reported before, and all are repaired at `afa2700`.
- **They are in the regression corpus** as `NS-1` to `NS-7`, made as small as they can be.
- **The harness is repaired,** and a small case showed one more thing it did not see.
- **An [independent AI review](ai-review-neuralsurgeon-campaign-runs.md) supports the runs** and says that they prove less than EXP-0104 claimed.

The runs here are tests of the real program on one Linux host. They do not belong to the campaign, and they are no observations of a system in use.

## The six differences

The kinds are those of [ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md) §7. What each trial should show was [written down](data/exp-0105/trials/expected.txt) before it ran. The harness was the campaign's, unchanged.

| Scenario | Commit | Kind | Cause | Trial | Runs |
|---|---|---|---|---|---|
| `full-disk-resumed`, `full-disk-resumed-cosine` | `6f4e202` | 2, harness | A tick is a millisecond there, and NeuralSurgeon looks for a stop request every quarter of a second | With a tick of a second everything is as predicted. With a millisecond the training at `afa2700` does not stop either | 20 and 20, all so |
| `resumed-again-ends-interrupt` | both | 1, simulator | It takes a Ctrl-C within `scheduler.step()` from a training without a scheduler. The harness ignored it too | The simulator without that ending gives what the campaign saw. With a scheduler the two agree | 40, all so |
| `two-writers-resumed-while-it-trains-cosine` | both | 2, harness | The program is killed when it has chosen a snapshot and before it opens one. The harness could not see the choice | Killed a little later, `n3` is judged, and holds in both | 20, all so |

No prediction, scenario, model or run was changed. The six stay discrepancies in the campaign's result.

**The four models still accept the impossible ending,** because they are published. A later model must refuse it.

## The harness, repaired

In NeuralSurgeon's draft pull request [Marioiubas/NeuralSurgeon#16](https://github.com/Marioiubas/NeuralSurgeon/pull/16):

- It looks for a stop request before every step.
- **A training that goes on after the end of its scenario does not count.** The review asked for this too.
- Ctrl-C without a scheduler is refused.
- The choice of a snapshot is judged also if the program is killed before it opens the file.
- `n1` looks at the copy of an adapter when it gets its name. Before, it looked at files only.

**The last one was found by a small case.** `small-one-adapter-two-names` was predicted to fail `n1` and `n8`, and in the first ten runs only `n8` failed. The copy did get its final name before all of its files were there, and the harness had not looked. Its cause is the harness (kind 2). Those runs are kept in [`first-harness/`](data/exp-0105/first-harness/compared.txt).

| Checked with the repaired harness | `6f4e202` | `afa2700` |
|---|---|---|
| Its own check: faults in wrong places, altered evidence, a deaf NeuralSurgeon | 176 of 176 | 229 of 229 |
| Known scenarios, once each | as known | as known |
| The campaign's scenarios, once each, without the impossible one | 58 of 58 as predicted | 162 of 162 as predicted |

The last row is no part of the campaign. It shows that the repair moved nothing else.

## The failures, as small as they can be

`chronos minimize` made them from scenarios of the campaign. Their 16 predictions were pushed (`c77a103`) before any of them ran. **All 160 runs with the repaired harness agree:** each scenario fails at `6f4e202` as predicted, and none at `afa2700`.

| Entry | What goes wrong at `6f4e202` | Needs | Check | Cause | Repaired by |
|---|---|---|---|---|---|
| `NS-1` | Two analyses share a temporary file, and `findings.json` gets its name before it is whole | One pause | `n1` | T5 | `1aeae8d` |
| `NS-2` | A finished training, resumed with a scheduler, goes on with the wrong learning rate | **No fault** | `n2` | T1 | `1aeae8d` |
| `NS-3` | A training is killed at its end, and its record says that nothing is missing | One kill | `n4` | T6 | `1aeae8d` |
| `NS-4` | A run is analyzed while it trains, and then counts as clean although nobody saw its last steps | **No fault** | `n5` | T14 | `c19281c` |
| `NS-5` | Two resumes of one name write into one directory | **No fault** | `n6` | T4 | `1aeae8d` |
| `NS-6` | Two adapters of one name both become version 1 | One pause | `n7` | T5 | `1aeae8d` |
| `NS-7` | One adapter, registered at once under two names, is left without all of its files | One pause | `n8` | T5, the missing lock | `1aeae8d` |

- **`NS-3` and `NS-7` keep the campaign's scenario.** An entry names one check that fails before and holds after. The small ones do not fit that: `small-killed-between-two-files` leaves nothing to judge at `afa2700`, and `small-one-adapter-two-names` fails two checks.
- **`small-gap-on-a-full-disk`** is T3: one file of numbers is lost, and nothing says so. It fails `n4` and `n5`, so it has no entry. At `afa2700` the three steps are counted.
- **`n4`, `n5` and `n6` were not promised at `6f4e202`.** NeuralSurgeon's documents promise them since the repairs. So the model asks them there without counting a failure, and `corpus-check` did not accept `NS-3` to `NS-5` at first. It now says so in its line, and takes such an entry only if no other check fails at all.
- **`n3` never failed,** so it has no entry.
- **NeuralSurgeon has a test for each cause.** But none has two analyses at once, and none registers one adapter twice at once.

## Which scenario needs which repair

The review took repairs out of NeuralSurgeon, and most scenarios of the campaign did not notice. So here is, for each repair that the models cover, a scenario that fails right before it and passes right after it, on the real program:

| Repair | Fails before | Check | Scenario of the harness |
|---|---|---|---|
| T1 | `6f4e202` | `n2` | `t1-cosine`, `t1-lambda`, `t1-step` |
| T3 | `6f4e202` | `n4`, `n5` | `t3-gap`, `t3-hidden-fault` |
| T4 | `6f4e202` | `n1`, `n4`, `n5`, `n6` | `t4-same-name` |
| T5 | `6f4e202` | `n7`, `n1` | `t5-digests-known`, `n1-two-write-one-cache` |
| T6 | `6f4e202` | `n4` | `t6-killed-before-the-last-batch` |
| T13 | `de4f368` | `n2` | `t13-error`, `t13-max-steps`, `t13-stop`, `t13-too-short` |
| T14 | `de4f368` | `n5` | `t14-analyzed-then-killed`, `t14-analyzed-then-no-room` |
| T17 | `1c74c4f` | `n5` | `n5-run-killed` |
| T18 | `1c74c4f` | `n2` | `t18-late-error`, `t18-late-error-later` |

These are known scenarios and not the campaign's. A commit holds several repairs, so a pass after it is not proof for one line of code. T2, T10 to T12, T15, T16 and T19 are outside the models; they were tried by hand (EXP-0093 to EXP-0101).

## Reproduce

```sh
chronos corpus-check rust/corpus                                     # 16 of 16 entries behave as recorded
cargo test --release --test neuralsurgeon_campaign the_small_failures_are_as_recorded        # in rust/
# in NeuralSurgeon, on claude/chronos-run-harness at bf580dc
python tests/chronos-run/harness.py BUILD OUT --scenarios CHRONOS/rust/differential/neuralsurgeon-run-small --any-pin --runs 10
```

## Limits

- **Everything in the review's list stays true.** Above all: the campaign shows that the program ended as the model said in 222 forced orders, and not that each repair was tested there.
- **The trials show that a cause is enough,** for the scenarios in which it was tried.
- **`corpus-check` tests Chronos's models.** Only tests in NeuralSurgeon can show that it stays repaired.
- **The review saw neither this record nor the repaired harness.** An AI wrote both.
- NeuralSurgeon's maintainer has not reviewed this yet. The [report](neuralsurgeon-campaign-report.md) is for them.

## Data

In [`data/exp-0105/`](data/exp-0105/trials/compared.txt): predictions, 160 observations and comparisons of the small failures; the trials, with their scenarios, predictions and 100 observations; the first ten runs that disagreed; what the harness printed (`runs/`).

## AI assistance

Claude made the trials and the small scenarios, repaired the harness and wrote this record. Another AI agent reviewed the campaign. The student should be able to explain why the six cases stay discrepancies although their causes are known, and why 1,630 runs without a failure do not show that every repair was tested.
