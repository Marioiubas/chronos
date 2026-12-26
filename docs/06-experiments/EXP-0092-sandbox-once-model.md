---
title: "EXP-0092 — Does a model of Sandbox's newest `main` keep its promises? (ADR-0070)"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# EXP-0092 — Does a model of Sandbox's newest `main` keep its promises? (ADR-0070)

## Question

Since [EXP-0087](EXP-0087-sandbox-row-on-model.md) Sandbox's `main` tells what runs of a revocation once, and no longer a second time after its file. That second time could end an attempt that came in just as the revocation ran out. Is that gone, and does the change break a promise?

**Answer: it is gone, and nothing was found to break.** In the model and in the real program such an attempt now succeeds; one commit earlier it was ended. Four million drawn schedules break no promise. That is a search, not a proof.

**There is nothing to repair in Sandbox.**

## Kinds of result

| Kind | What it is here |
|---|---|
| Simulated results | Everything about the model |
| Implementation tests | 60 runs by hand on the real program, on Linux, with delays placed by a tool |

Neither is campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Sandbox | `5cf2305a23fe4d47f4186bd23d6fedb1d0e45703`, a research pin: it accepts nothing |
| Model | `sandbox-authority-5cf2305` |
| Chronos | `10b8984`, clean tree, Rust 1.97.0 |
| Machine | Linux x86_64 container, 4 cores |

`main` moved to `80cfd08` while this was done. Nothing in `code/crates/` differs, so this model describes that commit too.

## What is new in the model

| In Sandbox | In the model |
|---|---|
| A start begins to watch for revocations before it is admitted | A new step, `watch` |
| A revocation has its row, then what runs is told, and then its file is written | A new step, `tell-revoked`, right after the row |
| Nothing is told after the file | Repair `told-once`, which `without` can switch off |

### One new check

`b26`: *an attempt that came in after a revocation was told of is not admitted while that is in force, and not ended for it once it has run out.* "Came in" is when it began to watch.

`b25` now also asks that the telling follows the row at once.

### The older models

They give the same bytes as before: 125 files under each of the four, and 40,000 drawn schedules each.

## Results

### The six new scenarios

20 seeds each, one outcome per file, no failed check ([predictions](data/exp-0092/predictions/)).

| Scenario | Outcome of the attempt |
|---|---|
| `once-ran-out-while-it-came-in` | **Succeeds.** Under `169912a` it is ended as revoked |
| `once-refused-while-the-file-is-slow` | Refused at its admission |
| `once-capability-while-the-file-is-slow` | Refused, by capability |
| `once-came-in-before-the-row` | Refused, though the revocation has run out by then. ADR-088 allows that |
| `once-came-in-before-it-was-told` | The same, between the row and the telling |
| `once-refused-beside-a-fence` | Refused, and its higher fence does not end the attempt that runs |

### All 131 scenarios

[`results.csv`](data/exp-0092/results.csv) has them under this model and under `169912a`. **No file fails another check than before.** 17 fail one, all known: T5 as decided (8 files), a repair switched off (4), and what Sandbox cannot help, such as a clock that is behind or a daemon that stands still or is killed (5).

| Files | What differs |
|---|---|
| `once-ran-out-while-it-came-in`, `once-came-in-before-the-row` | The outcome, by the change |
| `fences-revoked-then-newer-3`, `servers-revoked` | In 1 of 20 seeds a request reaches the daemon in the very step in which it is killed |
| `row-second-revocation` | Two rows can come in either order in other seeds |
| Three files where the daemon is killed right after a revocation's row | A check has nothing to look at: nobody had been told yet |
| `small-capability-revoked-while-read` | `b1` is looked at in 16 of 20 seeds instead of 19 |

`once-came-in-before-it-was-told` cannot run under `169912a`, which has no such step.

### The search

| | Schedules | Result |
|---|---|---|
| The model as it is | 4,000,000 | No promise broken |
| `told-once` taken away | first found at 135,795 | `b26` fails |

It takes luck: the attempt has to come in within a few steps. Three older repairs are still not missed by any check, for the reasons in EXP-0087.

```sh
CHRONOS_FROM=0 CHRONOS_DRAWS=1000000 cargo test --release --lib once_tests::no_drawn -- --nocapture
```

### Against the real program

Sandbox's own harness ran the six scenarios five times on each commit. Its files are unchanged; a driver around it added the new commit and the delay. All 60 runs ended without an error of the harness.

| Scenario | `169912a` | `5cf2305` | Predicted for `5cf2305` |
|---|---|---|---|
| `once-ran-out-while-it-came-in` | 5 of 5 ended as revoked | **5 of 5 succeed** | succeeds |
| The other five | as predicted, 25 of 25 | as predicted, 25 of 25 | the same on both |

Output: [`169912a`](data/exp-0092/real-program-169912a.txt), [`5cf2305`](data/exp-0092/real-program-5cf2305.txt).

- **How the delay was placed.** The harness cannot pause a start before its admission. A small library held the daemon's first look at the attempt's folder, which lies between watching and admission. The daemon's own call stack shows that place in all 40 runs that have such a delay. Neither the library nor the driver is kept here.
- **`b25` is reported as failed in `once-came-in-before-the-row`, on both commits. That is a fault of this trial and not of Sandbox.** The driver paused the revocation for 2 s without telling the harness, so the harness could not excuse it.
- **What was known before.** The predictions of four scenarios were written before any of them ran, and have not changed. The outcome of `once-came-in-before-it-was-told` had been seen once by hand before its prediction. That of `once-refused-beside-a-fence` had not.

## A window that is left

An attempt that comes in after the row, but before the telling, is still told. ADR-088 says that a request that comes in "after the row" is only judged by admission, and that one that comes in "while the row was being written" may still be ended. Between the return of that write and the telling lie a few instructions. The attempt is then refused although the revocation has run out, so it fails to the safe side. **It is not reported as a fault.**

## The first version of this model

It took the row and the telling as one step. An [AI review](ai-review-sandbox-once-model.md) found that, and that nothing noticed when the model's admission stopped asking for revocations. Both are corrected in `10b8984`, and all numbers above are from after that. Three changes that break the model are now found within 5 drawn schedules: no look at admission, nobody told, and refusing for what has run out.

## Data

[`data/exp-0092/`](data/exp-0092/): 6 predictions, 6 runs with traces, the table, and the output of the real runs. All 12 manifests pass `verify-evidence`.

## Limits

- **Not modelled:** what EXP-0087 lists. Of the changes since, only how a revocation is told touches the model.
- **`b26` looks at the attempt alone.** If only its MCP server were ended for a revocation that had run out, or its end were recorded as stopped, nothing would be reported.
- **Times are steps.** "At once" is a number of steps.
- **Whoever wrote this model knew the change.** Agreement shows that the rules suffice.
- **The corrections were not reviewed again.** macOS was not tried.

## AI assistance

Claude wrote the model, the checks, the trials and this record. Another AI agent reviewed the model. Another session wrote Sandbox's change. The student should be able to explain why a start watches first and asks second, and what could slip through if it were the other way round.
