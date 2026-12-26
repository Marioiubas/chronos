---
title: "EXP-0085 — Does a model of Sandbox's merged version keep its promises? (ADR-0070)"
type: experiment
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# EXP-0085 — Does a model of Sandbox's merged version keep its promises? (ADR-0070)

## Question

Sandbox's repairs of T1 to T18 are merged. Is there an order of steps in which the merged version still breaks a promise?

**Answer: yes, three (T19 to T21), and the real program shows all three.** In four million drawn schedules nothing else was found, apart from cases that Sandbox names as limits. That is a search, not a proof.

**A correction.** The first version of this model did not find them. Its author suspected T19, tried it on the real program without seeing it, and told the owner that it "never happened". **That was wrong.** The trial's
client asked its server in an order that hides the fault. An [independent AI review](ai-review-sandbox-merged-model.md) showed T19 and T20 and suspected T21.

**T19 to T21 are public since 2026-12-26,** with their repair in the draft [Sandbox pull request 33](https://github.com/Marioiubas/sandbox/pull/33), by the owner's decision.

## The three faults

| | What happens | Breaks | How it was shown |
|---|---|---|---|
| **T19** | An attempt is refused because its `session.ready` row cannot be written. Its MCP server starts all the same and works for **17 to 18 s** after the refusal | ADR-080: only a normal end leaves a server 20 s | Audit log locked for 6.5 to 8 s; three runs by the reviewer, one by the author |
| **T20** | A revocation is on record, but nothing is ended until its state file is replaced | ADR-078: ending "never waits for the audit log, a state file"; "a revocation counts once its row is written" | Replacing the file delayed by 2, 4 and 6 s: agent and server went on for just as long |
| **T21** | An approval is granted while its attempt is still starting. The command fails, the approval stays pending, **but the row `approval.granted` is on record** | ADR-063: a grant on record takes effect | The starting thread held for 6 s with a debugger, one run |

**How serious.** T20 needs a disk that hangs: with three programs writing 300 MB each, the file was ready within 0.01 s in three runs, and nothing went on. T21 needs a few microseconds to be hit. T19 needs a log that is
locked for more than 5 s just as an attempt starts, and a client that does not introduce itself to its server first.

### T20 can also stop the wrong attempt

The search found this, and then the real program showed it, twice. A revocation for 2 s is on record, and its file takes 6 s. An attempt that is requested 3.5 s after the row, when the revocation has run out, is
let in, and then **stopped as `revoked`** when the file is ready. Without the delay it succeeds. The announcement does not say when the revocation runs out.

## Kinds of result

| Kind | What it is here |
|---|---|
| Simulated results | Everything about the model |
| Implementation tests | Trials by hand on the real program, on Linux, with faults placed by a tool |

Neither is campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Sandbox | `4ede5de73e5de67222cb72b639e5b8c7723c0d80` (`main`, no tag). The trials ran `a207ee2`, which has the same git tree, as a debug build |
| Model | `sandbox-authority-4ede5de` |
| Chronos | `ebac628`, clean tree, Rust 1.97.0 |
| Machine | Linux x86_64 container, 4 cores |

A research pin: it accepts nothing.

## What is new in the model

The two earlier models stay. 400 runs of their 40 files give the same traces and reports as before.

| Sandbox | In the model |
|---|---|
| A thread of its own ends what is over (T7) | It looks every 3 ticks and after every signal |
| A revocation that cannot be recorded stops what it names (T5, the owner's option B) | The attempt ends `cancelled/cancelled`, the command fails, nothing is recorded as revoked |
| MCP servers end with their attempt (T9) | A server and its call, the time it takes to start, and the 20 s that a normal end leaves it |
| Nothing over is granted an approval (T10) | The grant asks at the moment it is given |
| A dead caller is noticed (T11) | A new fault, `caller-dies`, at any step |
| Outputs are read piece by piece (T13) | A look at each piece |
| A revocation is announced after its file (T20) | The same order |
| A server is started without looking again (T19) | The daemon looks once, then prepares, then starts it |
| A session is registered after its row (T21) | A step of its own, `register` |

### Seven new checks

For this model only. Each place that reports a failure has a control: a trace changed by hand that makes exactly that check fail.

| | Check |
|---|---|
| `b17` | An attempt that is over is granted no approval |
| `b18` | It is ended soon: within the time of one look and two steps |
| `b19` | It does not succeed |
| `b20` | Its MCP server ends with it, and before the next attempt starts, and none is started for it |
| `b21` | An attempt that ended has its row, unless its daemon died or the log cannot be written |
| `b22` | Its outputs are read no further |
| `b23` | An attempt is recorded as revoked only by a revocation that has its row and could apply to it |

"Over" means revoked, stopped, past its lease, replaced by a newer attempt, or left by its caller.

## Results

69 scenarios, 20 seeds each, one outcome per file ([`results.csv`](data/exp-0085/results.csv)).

| Scenarios | Result |
|---|---|
| T1 to T4, T6, T7, T9 to T11, T13 | Pass, with the answers that the real program gave |
| **T19** | `b20` fails |
| **T20**, three files | `b18` and `b20` fail, or `b23` for the attempt that is stopped wrongly. The file for a capability is not tried on the real program |
| **T21** | `b13` fails |
| T5 | `b10` still fails. That is the owner's decision: the command fails, but the attempt is stopped |
| Control runs, and the eight for the first repair | Pass |
| The old races, with a repair switched off | Fail as before, except one that a second repair closes too |
| The daemon stands still | `b6`, `b11`. A daemon that does not run can end nothing |
| A renewal's answer is lost | `b11`, which the scheduler can avoid |
| macOS, daemon killed while an attempt runs | `b14`, and with a lease also `b6`. Sandbox names the case as a limit |

T8, T12 and T14 to T18 are not in the model. They are about a display, killing that takes time, and time limits.

### Proposed repairs, in the model only

Each makes its trial pass, and no other one does. **None was tried in Sandbox**, which owns the repair.

| Proposal | For |
|---|---|
| `note-first`: announce the revocation, and count it, right after its row | T20, all three files |
| `refused-ends-servers`: a refused attempt did not end normally | T19 |
| `grant-asks-registered`: no grant before the session is registered | T21 |

### The search

| | Schedules | Result |
|---|---|---|
| With the three proposed repairs | 4,000,000 | No promise broken |
| The same without them | 4,000,000 | About 0.2 % break one: `b20` 6,501, `b22` 1,859, `b18` 1,771, `b13` 39, `b23` 19 |
| The second model, its own search | 1,200,000 | No promise broken |

- **It can find things.** Each of the 13 repairs since the first model, and each of the three proposed ones, is noticed when it is missing, at the latest after 37,497 schedules.
- **`b11`** (one host at a time) counts where the scheduler can keep its rule. Its margin must also cover any time the daemon is held up between looking at the lease and the launch.
- **Left out:** what a daemon killed on macOS left running, for `b6` and `b14` only; and a daemon that stands still as a whole.

```sh
CHRONOS_FROM=0 CHRONOS_DRAWS=1000000 cargo test --release --lib no_drawn_schedule_breaks_more_than_the_three -- --nocapture
```

## Data

[`data/exp-0085/`](data/exp-0085/): 69 predictions, 29 runs with traces, and the table. All 98 manifests pass `verify-evidence`. The "predictions" are results of the model. Those for the faults were not fixed before the
trials, except in one case: the wrongly stopped attempt was in the model first.

## Limits

- **Not modelled:** an orderly stop of the daemon, and so the missing row of a session given up after 10 s; killing that takes time; time limits; two daemons on one host; loss of power; a caller that stops its own
  session; revoking one session; derived capabilities; commands that fail by themselves.
- **Not reported:** what a dead daemon leaves to the next one. On macOS that includes a running MCP call.
- **Times are steps.** "Soon" is a number of steps, not 250 ms.
- **All delays of T19 to T21 were placed by a tool.** How often they happen by themselves is not known. macOS was not tried.
- **Whoever wrote this model knew the repairs.** Agreement shows that the rules suffice, not that they are right. S2, the harness, tests them.
- **The trial scripts are not committed.** S2 has to repeat them.
- **The corrected model was not reviewed again.**

## AI assistance

Claude wrote the model, the checks, the search and this record, and ran trials. Another AI agent reviewed the first version. A third session wrote Sandbox's repairs. The student should be able to explain why a trial
that shows nothing proves little until it is known to be able to show the fault.
