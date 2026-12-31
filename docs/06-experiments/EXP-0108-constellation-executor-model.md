---
title: "EXP-0108 — Does a model of Constellation's executor give what the trials showed? (ADR-0075, K1)"
type: experiment
status: verified
created: 2026-12-31
updated: 2026-12-31
tags: [chronos]
---

# EXP-0108 — Does a model of Constellation's executor give what the trials showed? (ADR-0075, K1)

## Question

[ADR-0075](../05-decisions/0075-constellation-executor-campaign.md) asks for a model of the part of Constellation that sends work to devices and plans again when one fails. It must give T1 to T5 as they were seen on the real program, break no check without a fault, and need no rule that is not in the source. Does it?

**Answer: yes.**

- **Before the repair (`0a79ab6`), the model shows all six faults,** T1 to T6. **After it (`f38e3d1`), none of them.**
- **It makes the same calls to every device as the real program.** In 49,424 random cases on the last version nothing differed.
- **Without a fault no check fails,** at either commit.

**One small gap is left at `f38e3d1`, T7.** The documents promise something that the program does not do in a rare case. It is not dangerous: no memory is touched while work still uses it.

## Kinds of result

| Kind | What it is here |
|---|---|
| Simulated results | Everything about the model |
| Implementation tests | The comparison, which ran Constellation's own executor on devices that follow a script, on one Linux machine |

Neither is campaign evidence, an observation of production, or evidence for Constellation's gates G1 and G2. No GPU was used.

## Versions

| Item | Value |
|---|---|
| `constellation-exec-0a79ab6` | `0a79ab6d9687f99741bb6ffa5a01f73dfde3a4a3`, branch `runtime-rust`, before the repairs |
| `constellation-exec-f38e3d1` | `f38e3d111df76e4ca9e20c4e5602845df4f098de`, with the repairs of T1 to T6 ([EXP-0106](EXP-0106-constellation-repair-linux.md), [EXP-0107](EXP-0107-constellation-t6-linux.md)) |
| The merge | `b899ceca97e76c8e4929f2d6d9e07c5416d6c85c`, `runtime-rust` since the owner merged the repair on 2026-12-31. Its files are those of `f38e3d1`, so everything here counts for it |
| Those are | Research pins: they accept nothing |
| Chronos | `67ac4643f879bd9757576a5568b791b438a77abd`, clean tree, for the scenarios |
| Rust | 1.97.0 for Chronos, 1.100.1 for the comparison |
| Machine | Linux x86_64 container, 4 cores |

## What the model is

- **A step is one call to a device or one write of a file:** reserve, copy in, submit, wait, copy out, free, abandon.
- **Two or three devices, each with a queue.** A device does one calculation after the other, and finishes at a moment that the seed draws, between the call that submits it and the end of the wait for it. It reads and writes its memory at that moment, so a host that is too early gets a wrong value.
- **Commands:** a run, a restore, and a task, which runs in a process of its own and writes `report.txt` and `result.json`.
- **Faults:** too little memory, a device error or a hang, at a named call to a named device; a hang can end later. For a task, a full disk or a kill at a named step.
- **The value of a tensor is a list of what it was made from.** So a wrong or half-made input shows, without any arithmetic.
- **The placement is given,** also for the plan after a fault.

One thing differs between equal runs of the real program: the order in which memory is freed, because the source keeps it in a hash map. The model draws that order from the seed, and the comparison takes it as a set.

## What is checked

As in the ADR, with three changes that the [AI review](ai-review-constellation-model.md) asked for.

| | Check | Change |
|---|---|---|
| `k3` | If another device can do the work, or it is done, the run succeeds, up to the limit of recoveries | The ADR says "if one device faults". It fails now also for two devices, for a run that ends badly without any fault, and for one that ends badly after its work was done |
| `k7` | A run uses only devices that the caller allowed, that are not in quarantine, and that did not run out of memory in it | The ADR names only the first |
| `k10` | A task ends with exit status 0 only if its run succeeded | New: the documents promise it at both commits. At `f38e3d1` also: and every output can be written |
| `k8`, `k9` | As in the ADR | Hypotheses at `0a79ab6`. Promises at `f38e3d1`, because its documents say so now |

`k4` to `k6` and `k9` follow the decisions that Constellation wrote down with its repairs, for example that too little memory at a later `free` is tried again and not told.

## Results

### The scenarios

Nineteen files, each with 20 seeds. The seed never changed an outcome. [`results.csv`](data/exp-0108/results.csv) has all of them, and [`runs/`](data/exp-0108/runs/) one run of each with its trace.

| Scenario | Fails at `0a79ab6` | Fails at `f38e3d1` |
|---|---|---|
| T1: a refused calculation; a failed read | `k4` | None |
| T2: two calculations without memory | `k5` | None |
| T3: a failed `free` | `k4` `k5` `k6` `k9` | None |
| T4: an infinite output | `k8` | None |
| T5: an old result stays; the disk is full | `k8` | None |
| T6: a failure while a device is restored; the same in its `wait` | `k5` `k6` `k9`; `k5` `k9` | None |
| `wait` itself says that there is too little memory | `k2` `k5` | None |
| A late result, both devices fail, one device allowed | `k4`, as in T1 | None |
| A task is killed in a folder with an older result | `k8`, as in T5 | None |
| **Work of an earlier run is still out** | `k4` | **`k4`: T7** |
| A device that hangs for ever; three files without a fault | None | None |

### The same calls as the real program

A small program ran the same case on the model and on Constellation's real executor, with devices that follow a script. It compared every call to every device with its answer, what each command returned, and the memory taken at the end. Source: [`compare.rs.txt`](data/exp-0108/compare.rs.txt), output: [`compare.txt`](data/exp-0108/compare.txt).

| | Cases | With a fault that struck | Calls | Differ |
|---|---|---|---|---|
| `f38e3d1`, last version | 24,630 | 11,209 | 1,681,833 | **0** |
| `0a79ab6`, last version | 24,794 | 11,219 | 1,684,396 | **0** |
| By the reviewer, with a program of its own | 68,000 | | | **0** |

Left out were 2,244 cases in which the real planner would have put the work somewhere else, because the placement is no part of the model.

- **The comparison can see a difference.** With the model of the other commit, 207 of 1,668 and 311 of 2,352 cases differ.
- **The scenario files agree too:** the 14 without a task, on both commits.
- **Kept as a test:** 89 cases for each commit with the calls of the real program ([`f38e3d1`](data/exp-0108/real-calls-f38e3d1.jsonl), [`0a79ab6`](data/exp-0108/real-calls-0a79ab6.jsonl)). `cargo test` compares the model with them. 80 were chosen because each shows something that no earlier one did. The other nine were asked for by the review or by a damaged copy of the model.

**The files of a task are not compared in this way.** The model has them as read from the source, and they agree with what the trials of T4 and T5 showed. K2 is the place to compare them.

### What the random cases break

At `f38e3d1` only `k4`, in 3 of 24,630 cases. At `0a79ab6` `k2`, `k4`, `k5`, `k6` and `k9`, as T1 to T6 predict. In the reviewer's cases also `k7`, in 138 of 30,000. That is T3 once more: every error of `free` is passed over, also too little memory, so the run goes on using a device that its documents exclude for that run.

## T7: the gap that is left

A device hangs in one run, is restored, and fails again in a later run while the old calculation is still out. Its memory **of the new run** is then freed in that run. `ARCHITECTURE.md` (§9, §10 step 2) and the text of the `Device` trait say that a failed device is only freed at once if nothing is outstanding on it.

- **Not dangerous.** The old calculation does not use that memory. `k2`, which asks exactly this, never failed.
- **Cause:** the executor looks only at the calculations of the present run.
- **In the real program too:** the scenario `old-work-still-out` makes the same calls there. The reviewer's random cases reached it 23 times in 30,000.
- **Kind** (ADR-0052 §7): 4, a gap in the documents. One sentence would close it, or a look at older calculations too. The maintainer decides.

## Tests of Chronos

`cargo test --release` ran 1,080 tests without a failure, and three are ignored as before. The regression corpus gave 16 of 16 as recorded, and the Java project's 788 tests passed. Nothing in the Java project changed.

## Can the tests see a wrong model?

80 errors were put into a copy of the model or of its checks, one at a time, and the 32 tests ran on each. **75 are noticed.** All of them: [`damages.csv`](data/exp-0108/damages.csv). 40 are in the checks.

These 5 are not noticed. As far as the source can be read, none of them changes what the model does:

| Error | Why it changes nothing |
|---|---|
| After a failed calculation, the results of later ones on that device stay valid | Nothing is read from that device again in this run |
| A replaced copy stays valid | It is not needed any more |
| The users of memory are kept after they are done | They have answered already |
| The copies on a lost device stay valid | As in the first row |
| A `free` that fails while old memory is cleared does not go into the report by itself | It goes in anyway, because a failed `free` puts the device there at once |

This is by reading. These damaged copies were not compared with the real program.

## Review

A separate AI agent that wrote neither side looked at it ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It found no difference between the model and the real executor. It did find ten errors in the checks, the reader and the texts. It looked a second time at the corrected version and found five more. All are answered, and three things that no check looks at are named in the limitations. [Findings and answers](ai-review-constellation-model.md).

## Limits

- **One machine, no GPU.** A device here is a list of memory and a queue. How a driver behaves after a fault is not in it.
- **What is not modelled:** costs, the choice of the placement, admission, calibration, several threads on one runtime, a copy that never returns, errors that are neither too little memory nor a device's fault, and losing power.
- **The order of the operations after a fault is that of the file.** The real planner may choose another.
- **T1 to T6 were known before,** so that the model shows them is a test of the model and no discovery.
- **Finite random cases are evidence, not proof.**

## Repeat it

```sh
cd rust
cargo test --release --lib constellation
cargo build --release
target/release/chronos scenario scenarios/constellation/old-work-still-out.json ../build/k1
```

The comparison needs Constellation's source at the two commits: a crate with `compare.rs.txt` as its `main.rs`, and `chronos` and `constellation-core` as path dependencies. It is no part of Chronos, which has no dependencies.

## AI assistance

Claude Code wrote the model, its tests and the comparison, and ran them. The owner decided to build it. The student should be able to say what a step is, why the value is a list, and why `k2` holds in T7 although `k4` fails.
