---
title: "EXP-0109 — Does the real executor of Constellation do what the model says, fault by fault? (ADR-0075, K2)"
type: experiment
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# EXP-0109 — Does the real executor of Constellation do what the model says, fault by fault? (ADR-0075, K2)

## Question

[ADR-0075](../05-decisions/0075-constellation-executor-campaign.md) asks for a harness in Constellation: a tool that puts a fault at a named call to a named device of the **real** executor, and writes down every call. It is done when it shows T1 to T5 again in Linux CI. It is shown wrong if a fault lands on another call than the one named and the harness does not notice.

**Answer: it does what was asked, after an AI review found that at first it did not.**

- **T1 to T6 show on the real program before the repairs (`0a79ab6`), and none of them after (`f38e3d1`).** T7 shows at both.
- **All 1,720 runs agree with the model of [EXP-0108](EXP-0108-constellation-executor-model.md):** 19 scenarios, two commits, up to three ways to run them, 20 times each.
- **The first version was wrong in the way the ADR names.** A kill could land on another process without a word. The reviewer found it, and it is corrected.

The harness is the draft pull request [Marioiubas/constellation-phase0#3](https://github.com/Marioiubas/constellation-phase0/pull/3). It changes nothing in Constellation's own code.

## Kinds of result

| Kind | What it is here |
|---|---|
| Implementation tests | Every run of the harness: Constellation's own code on one Linux machine |
| Simulated results | The predictions that the runs are compared with |

Nothing here is an observation of production or evidence for Constellation's gates G1 and G2. No GPU was used, and nothing is "hardware-validated". **None of these results is a discovery:** all 19 scenarios were known from K1.

## Versions

| Item | Value |
|---|---|
| Constellation | `0a79ab6d9687f99741bb6ffa5a01f73dfde3a4a3` and `f38e3d111df76e4ca9e20c4e5602845df4f098de`, unmodified |
| Those are | Research pins: they accept nothing |
| Harness | `728e62857d4ee1e107282f79db137c60f7bdba52`, folder `harness/fault-schedule/`, built from a clean tree |
| Predictions | The two models of EXP-0108, 20 seeds each |
| Chronos | `67ac4643f879bd9757576a5568b791b438a77abd` for the predictions and the comparison |
| Rust | 1.100.1 for the harness |
| Machine | Linux x86_64 container, 4 cores |

## How it works

- **A device is wrapped twice.** The outer wrapper writes down what the executor asked and what it was told. The inner one counts the calls and answers the named one with an error, or lets a calculation hang.
- **Each error carries the number of its fault,** so it can be followed into every report.
- **Three ways to run a scenario:** `late` is a scripted device that works as late as it may. `cpu` is Constellation's own CPU device. `program` is the unmodified program `constellation cmesh-task`; no device fault can be placed there, so it runs only the five scenarios with a task.
- **The disk is really full, and the kill is real.** The kernel's `/dev/full` takes the place of the file, and the process is killed while it is stopped at the first use of a file in the named step.
- **A witness counts again,** from the written calls alone. It refuses a run in which any answer, any placement or any order differs from what the scenario says.
- **Ten checks** are read from the same calls. They are those of the model, written anew.

## Results

[`runs.csv`](data/exp-0109/runs.csv) has every scenario; [`observations/`](data/exp-0109/observations/) every run; [`calls/`](data/exp-0109/calls/) all calls of the first run of each.

| | `0a79ab6` | `f38e3d1` |
|---|---|---|
| Runs | 860 | 860 |
| As predicted | 860 | 860 |
| Runs that say nothing | 0 | 0 |
| Verdicts of the comparison | 15,960 | 16,040 |
| Discrepancies | **0** | **0** |
| Not observable | 940 | 960 |
| Not exercised | 2,400 | 2,320 |

| Scenario | Fails at `0a79ab6` | Fails at `f38e3d1` |
|---|---|---|
| T1 (two), a late result, both devices fail, one device allowed | `k4` | None |
| T2 | `k5` | None |
| T3 | `k4` `k5` `k6` `k9` | None |
| T4, T5 (two), a killed task | `k8` | None |
| T6 (two) | `k5` `k6` `k9`; `k5` `k9` | None |
| `wait` itself says that there is too little memory | `k2` `k5` | None |
| Work of an earlier run is still out | `k4` | **`k4`: T7** |
| A device that hangs for ever; three without a fault | None | None |

**The files of a task are compared now,** which K1 could not do: what is in `result.json` and `report.txt` after each task, and the exit status. They agree.

**Not observable** are mostly the checks about devices when the unmodified program runs, because nobody sees its calls. The rest: how a run ended in a task that is killed or cannot write. The comparison passes over these without a word, so they are counted here.

### More schedules than the nineteen

| | Schedules | Comparisons with the model | Discrepancies |
|---|---|---|---|
| Written for the review, on the final version ([list](data/exp-0109/schedules-of-the-review.jsonl)) | 300 | 1,196 | 0 |
| Drawn at random, 120 for each commit, on the final version | 240 | 480 | 0 |

One of the 300 is not compared, because the model's reader refuses a key in it. **K3 must treat these as known.**

**On GitHub too.** The two jobs of the harness are green on the pull request ([run 52956696709](https://github.com/Marioiubas/constellation-phase0/actions/runs/52956696709)): three runs of each scenario, 43 of 43 rows as known at each commit, T1 to T5 among them. The calls of every run are kept there until 2027-01-30.

## Does the harness notice its own mistakes?

It has a self-check, which also runs in CI ([`0a79ab6`](data/exp-0109/self-check-0a79ab6.txt), [`f38e3d1`](data/exp-0109/self-check-f38e3d1.txt)).

| At `f38e3d1` | Made | Noticed |
|---|---|---|
| A fault put on another call, device, kind, count or step | 410 | 380; the other 30 had no effect at all |
| A line of the record that did not happen | 2,622 | 2,622 |
| A single fault, looked for by the words of the file | 616 | 404 found where they belong; 212 were never reached |
| Rules of the ten checks, each broken in a good record | 33 | 33 |

**61 mistakes were put into the harness itself, one at a time,** by the reviewer and run again by the author on the final version ([`mistakes.csv`](data/exp-0109/mistakes.csv)). At `f38e3d1` the self-check notices all of them. At `0a79ab6` 56 are noticed; the other 5 change nothing that can be seen there, because the old executor ignores a failed `free` and has fewer documented rules.

**Real mistakes in Constellation are noticed too.** The reviewer broke a copy of the executor in eight ways, tried with 23 scenarios. Six are noticed. Two are not: freeing memory without waiting for the device's queue, and allowing one recovery too few. For both, no scenario here goes where it would show. K3 should have some that do.

## Review

A separate AI agent that wrote neither side looked at it twice ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). First it found three mistakes that had to be corrected before anything was published, and six weak points. At the second look it found that one correction threw away correct runs, and three weak points more. All are answered. It has not seen the last version. [Findings and answers](ai-review-constellation-harness.md).

## What differs from the ADR

**The harness uses `serde_json`,** and the ADR said "Rust with the standard library". It has to read and write JSON files that Constellation itself reads with that library, and takes the version that Constellation has locked. Chronos still has no dependency.

## Limits

- **One machine, no GPU.** A driver after a fault is not in it.
- **The harness steers where each operation goes,** through the prices that it gives the planner. So nothing is said about how Constellation chooses.
- **The predictions come from a model that was written from the source,** and the checks of the harness were written by the author of the model. A shared misunderstanding would show in neither.
- **The recorder has to be believed.** If it wrote down something else than it told the executor, only the comparison with the predictions could show it.
- **Linux on x86-64 only.** Stopping a process at a step needs `ptrace`.
- **Finite runs are evidence, not proof.**

## Repeat it

```sh
harness/fault-schedule/build.sh f38e3d1 /tmp/fs
/tmp/fs/target/release/fault-schedule check --out /tmp/fs-check harness/fault-schedule/scenarios/*.json
/tmp/fs/target/release/fault-schedule run --out /tmp/fs-runs --runs 20 --program /tmp/fs/target/release/constellation \
    --known harness/fault-schedule/known.json harness/fault-schedule/scenarios/*.json
```

This is in a clone of Constellation at the harness's commit. Then `chronos predict` and `chronos compare` for each file in `/tmp/fs-runs/observations`.

## AI assistance

Claude Code wrote the harness and this record, and ran everything. The owner gave write access to Constellation and decided to build it. The student should be able to say why the witness counts again instead of asking the part that placed the fault, and why "nothing failed" and "nothing was seen" are two results.
