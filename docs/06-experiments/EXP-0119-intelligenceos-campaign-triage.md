---
title: "EXP-0119 — What came of the IntelligenceOS campaign (ADR-0076, W5)"
type: experiment
status: verified
created: 2027-01-01
updated: 2027-01-01
tags: [chronos]
---

# EXP-0119 — What came of the IntelligenceOS campaign (ADR-0076, W5)

## Question

In [EXP-0118](EXP-0118-intelligenceos-control-runs.md) 616 of 617 scenarios came out as predicted, and one did not. Why not that one, what is left for IntelligenceOS, and how much do the others show?

- **The one miss is an error of the model** (kind 1 of [ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md) §7). IntelligenceOS does nothing wrong there. A corrected model is right about it, about all other runs of the campaign, and about 36 new schedules that it predicted first.
- **Looking into it showed an error of the harness too** (kind 2). No run of the campaign was different because of it. It is corrected.
- **IntelligenceOS has two small gaps** (kind 4): the known one in `w1`, and a new one. A training can leave half of its record.
- **An [independent AI review](ai-review-intelligenceos-runs.md) supports the runs.** It found the new gap, and that EXP-0118 explained the miss wrongly in part. EXP-0118 is corrected.
- **Eleven small examples are in the regression corpus** as `IO-1` to `IO-11`.
- **The [report](intelligenceos-campaign-report.md) for the maintainer** is ready to paste.

All runs here are tests of the real program on one Linux host, with stand-ins for the model server and `codeproof`. They are no observations of a system in use, and accept nothing.

## The one miss

**What the program does.** The control API makes one change at a time, behind a lock. The lock is let go when the change is recorded, before the answer is sent. So a request that arrives in between goes in at once. The models up to `+m3` let it wait for the answer.

**Why it stayed hidden** has two parts:

1. A request that was *already waiting* does start only after the answer, if the harness holds that answer back. It has been woken on the thread that is about to answer, and no other thread may take it from there (tokio 1.54.1, `scheduler/multi_thread/worker.rs`). In use nobody holds that thread, and the request starts at once.
2. The harness has a rule that holds such a request as well. Here it changed nothing.

**That rule was wrong in another case.** It held a waiting request for *every* answer that was not out yet, and not only for the one right before it. With three requests, and the first answer held back, the third one waited for no reason. The program lets it in. No run of the campaign had this case. The corrected harness looks only at the request before.

**The corrected model is `+m4`.** The older ones stay as they are, and so do their predictions and the 40 + 40 discrepancies.

| Compared with the real program | Model `+m3` | Model `+m4` |
|---|---|---|
| The campaign, every step of 1,204 pairs of scenario and commit | 1,199 alike | **1,204 alike** |
| The older answers of the real programs (EXP-0114, EXP-0116) | all alike | all alike |
| **36 new schedules, predicted before they ran,** ten runs each at both commits | 18 of 36 end alike | **36 of 36 alike, in every step** (720 runs) |

The first row proves little: `+m4` was made for it. The last one is the test. A script drew these schedules: three to five requests to the control API close together, and one or two answers or other steps held up. In 18 of them the two models end differently, because the others would say nothing about the correction.

## The failures, as small as they can be

`chronos minimize` was used on all 410 predicted failures of the campaign. For each cause one scenario was written from the smallest. Three more came later, because two of the first could not go into the corpus (below). All 28 predictions were pushed before their runs (`c3f3f73`, `fb98a43`, `2092bf7`). **All 280 runs agree.**

| Entry | What goes wrong at `209ae9f` | Check | Cause | At `f9a021b` |
|---|---|---|---|---|
| `IO-1` | A rollback brings back a fine-tune whose newest training failed | `w2` | T1 | Holds |
| `IO-2` | A gateway that cannot read its ledger goes on with old evidence | `w12` | T2 | Holds |
| `IO-3` | A request reaches a model, the gateway ends, and no record says so | `w14` | T3 | Holds |
| `IO-4` | A report whose check fails the second time still counts as passed | `w7` | T4 | Holds |
| `IO-5` | An evaluation fails while a deployment is decided, and it is recorded | `w1` | T5 | Holds |
| `IO-6` | Two deployments at once: one names the wrong one before it | `w8` | T6 | Holds |
| `IO-7` | Evidence from a clock that was ahead is fresh | `w6` | T7 | Holds |
| `IO-8` | An evaluation on a part of the data is enough | `w15` | T8 | Holds |
| `IO-9` | A promotion compares with weights that are not in use | `w16` | T9 | Holds |
| `IO-10` | A binding that nobody can read counts | `w6` | T10 | Holds |
| `IO-11` | The data change while a deployment is decided | `w1` | The known gap | **Still fails** |

- **T1 to T10 are no finds of the campaign.** They were found by hand before there was a model, and IntelligenceOS has its own tests for them. The entries name these.
- **Three small scenarios are kept and have no entry:** `small-request-on-lost-evidence`, `small-answer-without-a-record` and `small-evidence-lost-twice`. An entry needs exactly one broken rule, and a pass after the repair. In these, two or three rules break at once, and in the first the repaired gateway sends nothing, so that nothing is left to judge. That is no pass. I changed the examples, and not the rule of the corpus.
- **In several of them, a last step asks the repaired program the same once more,** with good evidence or a ledger that works. Otherwise it would have nothing to judge.
- **`IO-1` to `IO-10` name `763883e`** as the repair, the first commit where [EXP-0113](EXP-0113-intelligenceos-repair-on-linux.md) tested all ten. They ran at the merged `f9a021b`.

## The new gap: half a training record

`intelos train` writes NeuralSurgeon's record first, and its own after it, in two transactions. Seen at `f9a021b`, three of three times each, in the reviewer's [schedules](data/exp-0119/after-the-review):

- **The second record cannot be written.** The command ends with an error, and NeuralSurgeon's FAIL stays. A gate without requirements fails from then on.
- **A training with warnings is killed between the two.** A later deployment looks only at the second kind, finds the earlier training that passed, and is recorded. Without the kill it is refused.

**How bad is it?** Small, and open to argument: an unfinished training that does not count is a fair rule. But no document states it. It also was in the campaign's own runs, in five scenarios. **No check said so, because model and harness both leave NeuralSurgeon's records out of `w11`.** I wrote that exception and did not see what it hides.

It has no corpus entry, because an entry needs a check that fails. The harness has it as `training-half-recorded`, so that a change is noticed.

## What no check holds

The reviewer damaged 13 more things in a copy of the program. Four change nothing in any of the 617 scenarios: the model named in the record of a request, the word on the policy in the record of a deployment, the health page, and the record of a request that the model server failed. Together with the 25 of EXP-0118 this is the most important limit: **the campaign asks whether the right thing is recorded at the right time, and hardly what the record says.**

## Reproduce

```sh
chronos corpus-check rust/corpus                            # 36 of 36 entries behave as recorded
cargo test --release --test intelos_campaign                # in rust/
# in IntelligenceOS, harness/fault-schedule/, after build.sh
python3 harness.py run --build BUILD --out RUNS --runs 10 CHRONOS/rust/differential/intelos-control-small/*.json
python3 harness.py run --build BUILD --out RUNS2 --runs 10 CHRONOS/rust/differential/intelos-control-answers/*.json
```

The first eleven small ones ran with the harness at `5d3a7ea`, the other three and the 36 with the corrected one at `63633ba`.

**Those 39 ran twice.** The first time was right after the push of their predictions, with the harness at `a2fc4b0`, but with programs that the older harness had built. An observation takes the harness's name from the build, so these files named `5d3a7ea`. I did not edit them. Since `63633ba` the harness refuses such a build. With new builds, whose programs have the same digests, all 780 runs were made again. **The 78 files are the same as before except for that name,** and the second ones are kept. The counts on this page count them once. The times of both are in `runs/` and `answers/runs/`. The campaign of EXP-0118 does not have this mistake: there both were `5d3a7ea`.

**Checked on 2027-01-01** (Linux x86-64, Rust 1.97.0, JDK 25): 1,162 Rust tests pass, none fails, 10 are tools that run only on request; `clippy` and `fmt` are clean; 36 of 36 corpus entries; `java tools/Chronos.java verify` passes. The harness: 79 known scenarios three times at each commit, none differs. Its 98 damaged copies ran again with the last changes, and all are as they should be: 94 are caught, and four cannot be told from the whole program.

## Limits

- **Everything in the review stays true.** Above all: model and checks are one reading of the source.
- **The small ones are known failures.** They keep what was found and say nothing new.
- **The 36 say something about one rule,** at one control API, with answers that the harness holds. I knew that rule when I wrote the script.
- **`+m4` takes over what the harness does to a waiting request.** With a slow client the real program would start it earlier. The model says so in its limits.
- **The review saw neither this record, nor `+m4`, nor the changed harness.** IntelligenceOS's maintainer has not reviewed anything yet, and no person has.

## Data

In `data/exp-0119/`: `predictions/`, `observations/`, `differentials/`, `steps-*.txt` and `runs/` for the fourteen; `answers/` with the same for the 36, and the script that drew them; `after-the-review/` with the reviewer's five schedules.

## AI assistance

Claude made the scenarios, the corrected model and the corrected harness, ran them, and wrote this record. Another AI agent reviewed the campaign. The student should be able to explain why a model that is corrected to fit the data must be tested on new data, and how an exception written into a check can hide a fault.
