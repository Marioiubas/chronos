---
title: "AI reviews of the Sandbox harness, and the answers"
type: experiment
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# AI reviews of the Sandbox harness, and the answers

The reviewer was an AI agent that wrote neither the harness nor Sandbox ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It reviewed the harness of [EXP-0088](EXP-0088-sandbox-authority-harness.md) twice. Both reports are kept as they were written; paths in them point to a scratch directory. **No person has reviewed this.**

| | Harness | Report |
|---|---|---|
| First review | Sandbox `14498e6` | [report](data/ai-reviews-2026-12-26/sandbox-harness.txt) |
| Second review, by the same agent, of the answers | Sandbox `3962872` | [report](data/ai-reviews-2026-12-26/sandbox-harness-second.txt) |

**Both times it found no wrong result in the committed scenarios.** Both times it built new ones that fooled the harness: a fault struck where it should not, or a run counted that had not happened as its scenario says. That is the condition under which ADR-0070 calls S2 wrong. All findings but the two named below were right, and they are
answered in the harness.

## First review

| | Finding | Answer |
|---|---|---|
| M1, M3 | A fault can strike at a row of an MCP server, or at a file that a daemon writes while it starts | **Corrected.** Only steps of the scenario's own commands count |
| M2 | The kill of a running attempt is accepted when none runs | **Corrected.** The harness waits until one runs, or says that it did not strike |
| M4 | The harness has the log open, and that changes what a crash does | **Corrected.** It reads copies |
| M5 | A pause can hold up other commands | **Corrected.** Such a run does not count |
| M6 | Pauses that are too long, and outputs that are read too fast, pass | **Corrected.** Both have bounds now |
| M7 | A time without a log counts if any row was refused | **Corrected.** It has to be one of a command |
| M8, M9, M10 | `b3`, `b4`, `b7`, `b22` and `b19` can fail for a daemon that is right | **Corrected** |
| M11 | Rows go to the wrong command if an attempt's name is used twice | **Corrected.** Every attempt has a program name of its own |
| Table | Eight checks miss a violation, and five more have gaps | **Corrected,** except what is among the README's limits |
| L1 to L7 | Evidence that is not kept, words in the README, stopping the harness | **Corrected** |

## Second review

| | Finding | Answer |
|---|---|---|
| H1 | **`b21` fails for a daemon that is right,** in 2 of about 160 runs, if the daemon is killed just as an attempt begins to work | **Corrected.** What counts is the attempt's first row, not its first sign of life. A correct Sandbox would have been reported as faulty |
| N1 | The new distance rule never works for state files: a wrong word | **Corrected** |
| N2 | The distance is too short for attempts with a fence | **Corrected.** Measured in the model again: up to 18 ticks |
| N3 | The rule does not look at commands sent just after a strike, or at work that ends just before its lease | **Corrected,** and stated as incomplete |
| N4 | A fault between the two ends of a lease is not noticed | **Corrected** |
| N5 | Files refused to a daemon that starts count | **Corrected** |
| N6 | Nothing checks that a fault struck at the first step due | **Corrected,** with a test |
| V1 | A fault at the fence of the attempt that takes over is always refused | **Corrected** |
| V2 | An attempt revoked before its MCP call is always refused | **Corrected** |
| Low | A held MCP server; pauses up to 1 s too long; checks that cannot be seen after a failed renewal | **Corrected; now 0.5 s; stated** as a limit |
| Low | A lower fence after a higher one is missed if the higher one never ran | **No change.** `b5` is about attempts that ran, and the model judges it the same way |
| Low | A pause after the ready row does not count unless the work ends soon | **No change.** The model has no such fault |

## What the reviews show

- **The first corrections were not enough.** Two of the new rules had mistakes of their own, and one old mistake was missed the first time.
- **A rule about time cannot be complete.** In the model steps take time and here next to none. The harness catches the known cases. S3 has to choose times that leave room, and to check that its predictions do not change when steps take longer or shorter.

## Limits of these reviews

One Linux container, no macOS, no heavily loaded machine. **The answers to the second review (`be1aecf`) and the repeats added after it (`d563d3e`) were not reviewed again.** They were tested: all scenarios again, the harness's own test twice at two commits, and the reviewer's 86 scenarios that the harness can run, twice each at a version that differs from the last only in tests. Besides `b10`, which fails by the owner's decision (T5), no check failed there. Five of those scenarios and one of the new ones disagree with the model, all because two commands are sent in the same tick or a revocation one or two ticks after a start. Author and reviewer are both language models and can miss the same thing.
