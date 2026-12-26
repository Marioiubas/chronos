---
title: "EXP-0087 — Does a model of Sandbox's repair of T19 to T21 keep its promises? (ADR-0070)"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# EXP-0087 — Does a model of Sandbox's repair of T19 to T21 keep its promises? (ADR-0070)

## Question

Sandbox repaired [T19 to T21](EXP-0085-sandbox-merged-model.md) in the draft [pull request 33](https://github.com/Marioiubas/sandbox/pull/33). Is there an order of steps in which that version still breaks a promise?

**Answer: none was found.** T19 to T21 are gone in the model, as they are in the real program ([EXP-0086](EXP-0086-sandbox-fifth-repair-linux.md)). Four million drawn schedules break nothing. That is a search, not a proof.

**One moment is left, and Sandbox names it itself** (ADR-088, limits): between the daemon's last question and the launch. See [below](#the-moment-before-the-launch).

**This version is not merged.** The owner decides that.

## Kinds of result

| Kind | What it is here |
|---|---|
| Simulated results | Everything about the model |
| Implementation tests | Trials by hand on the real program, on Linux, with delays placed by a tool |

Neither is campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Sandbox | `169912a132ebc407c009d09f58603424196153e9`, a research pin: it accepts nothing |
| Model | `sandbox-authority-169912a` |
| Chronos | `579be16`, clean tree, Rust 1.97.0 |
| Machine | Linux x86_64 container, 4 cores |

## What is new in the model

| Sandbox's ADR-088 | In the model |
|---|---|
| A revocation is in force from its row on, not from its file on | The row, then memory, then the file |
| It waits for no other one's file | It gives the gate back after its row. Each file has a lock of its own |
| It counts for a start by its term | A start that began before it was asked for, or before it ran out |
| Nothing that is over is launched | The daemon asks again before it launches an attempt and an MCP server |
| A refused start takes no fence | It asks again before the fence |
| A fence is filed first and counts once it is told | A new step, `tell-fence` |
| A refused attempt leaves its server no 20 s | As proposed in EXP-0085 |
| No grant before the session is registered | As proposed in EXP-0085 |

The three older models stay. 828 runs of their 69 files, under their own model and under `4ede5de`, are the same byte for byte as before.

### Two new checks

| | Check |
|---|---|
| `b24` | Neither an attempt nor an MCP server is launched for an attempt that is over when the daemon asks for the last time |
| `b25` | A revocation is on record or refused soon after it was asked for, whatever file is being written |

For this model only. Each has controls: traces changed by hand that make it fail.

## Results

76 scenarios, 20 seeds each, one outcome per file ([`results.csv`](data/exp-0087/results.csv)).

| Scenarios | Result |
|---|---|
| **T19, T20 (three files), T21** | **Pass.** They failed at `4ede5de` |
| The seven new files, `row-*` | Pass |
| T1 to T4, T6, T7, T9 to T11, T13 | Pass |
| T5 and two like it | `b10` still fails, by the owner's decision |
| Daemon stands still, renewal's answer lost, daemon killed on macOS | Fail as before |
| The old races, with a repair switched off | Fail as before, except the next line |
| `old-x1-early-hand-over` | Passes now, **and that is no repair.** Two attempts overlapped by one tick, and the second one now has one step more before it starts |

### Against the real program

The real trials of `169912a` came first (EXP-0086), so this is no prediction.

| Case | Real program | Model |
|---|---|---|
| T19: the refused attempt's server | never starts | the same |
| T20: revoked, file slow | ends after 0.2 s | ends at the next look |
| T20: a later attempt, after the revocation ran out | succeeds | the same |
| T21: grant while it starts | error, no row, still pending | the same |
| A second revocation while the first one's file is slow | ends after 0.22 s | ends at the next look |
| A revocation while a fence's file is slow | ends after 0.78 s | ends at the next look |

### The search

| | Schedules | Result |
|---|---|---|
| The model as it is | 4,000,000 | No promise broken |
| One repair taken away | up to 60,000 each | Found, for 18 of 21 repairs since the first model |

- **Two repairs take luck to find:** T21's is missed once in about 150,000 schedules, and the term of a revocation once in about 230,000. The test starts near a known one.
- **Three are not missed by any check.** `row-is-enough` has nothing left to do, because a revocation is in force before its file. Asking before the fence only spares a running attempt. The fence's new order only moves a wait.

```sh
CHRONOS_FROM=0 CHRONOS_DRAWS=1000000 cargo test --release --lib row_on_tests::no_drawn -- --nocapture
```

## The moment before the launch

The [AI review](ai-review-sandbox-row-on-model.md) held the program that builds the sandbox, `bwrap`, for 3 s each time it was called, and revoked the attempt meanwhile. The author repeated it seven times
([output](data/sandbox-trials-2026-12-26/launch-window.txt)).

- The revocation is on record at once. The attempt goes on being launched and ends 6 s later, about 7 ms after its ready row.
- **In 2 of the author's 7 runs the command had begun:** it had created its first file. In the reviewer's 6 runs it had not.

Without a tool in the way the moment is short. How short was not measured. The model asks and launches in one step, so it cannot show this; that is now among its limits. **It does not speak against merging:** `main` has the same moment and asks less
often before it.

## The first version of this model

The review found two holes in the new checks and one place where the model was safer than the source. All are corrected in `579be16`, and the numbers above are from after that. Three changes of the reviewer that broke a promise unseen are
now found within 1,350 schedules.

## Data

[`data/exp-0087/`](data/exp-0087/): 76 predictions, 7 runs with traces, and the table. All 83 manifests pass `verify-evidence`.

## Limits

- **Not modelled:** stopping the daemon; the fleet's revocation list, tenants and managed governance, which came to Sandbox's `main` meanwhile; a slow reading of a state file; what EXP-0085 lists.
- **A revocation is told a second time after its file** in the source. That can end an attempt that came in just as the revocation ran out. ADR-088 names it.
- **Times are steps.** "Soon" is a number of steps.
- **Whoever wrote this model knew the repairs.** Agreement shows that the rules suffice. S2, the harness, tests them.
- **The corrections were not reviewed again.** macOS was not tried.

## AI assistance

Claude wrote the model, the checks, the search and this record. Another AI agent reviewed it. A third session wrote Sandbox's repair. The student should be able to explain why a row on record is a better moment for a revocation to
count than a file, and why asking once more before a launch makes a gap shorter but does not close it.
