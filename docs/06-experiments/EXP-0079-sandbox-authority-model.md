---
title: "EXP-0079 — Does a model of Sandbox's authority records give what the trials showed? (ADR-0070 S1)"
type: experiment
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# EXP-0079 — Does a model of Sandbox's authority records give what the trials showed? (ADR-0070 S1)

**Private.** Sandbox is a public repository. Nothing here goes there until the owner decides
([ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md), answer 3).

## Question

A model of Sandbox's audit log, record files and leases was written from its source. Does it give the results of trials T1 to T5
without a rule that is not in that source? Does it break no check in the fault-free controls? Does it show the races again that the
earlier drafts [#3](https://github.com/Marioiubas/chronos/pull/3) and [#5](https://github.com/Marioiubas/chronos/pull/5) found?

**Answer: yes to all three.** The model also predicted a failure that needs no fault. I then tried it on the real program, and it happened in 3 of 3
runs. That is trial T6.

## Kind of result

**Simulated results** about a model, and four more **trials by hand** on the real program. Neither is campaign evidence. Whoever wrote the model
knew the results of T1 to T5, so agreement there shows that the rules suffice, not that they are right. T6 is the exception: the model came first.

## Method

| Item | Value |
|---|---|
| Code | `832a39b`, clean tree, Rust 1.97.0, Linux x86_64 |
| Model | `sandbox-authority-b5bd38c`, read from Sandbox `b5bd38c9d4ff192a63aa691b94394acd7ed85af7` |
| Scenarios | 31 files in [`rust/scenarios/sandbox/`](../../rust/scenarios/sandbox/), one run each, seed 1 |

A host has one daemon, a log, record files and a memory that dies with the daemon. One tick is one step: a row, a file, a launch, an
answer. A fault names the step it strikes. Every report counts the faults that did not strike; here there were none.

```sh
rust/target/release/chronos scenario rust/scenarios/sandbox/t1-revocation-not-stored.json build/s
```

## Results

The full table is [`results.csv`](data/exp-0079/results.csv). The checks `b1` to `b15` are listed in the
[ADR](../05-decisions/0070-sandbox-authority-campaign.md#what-it-checks).

### The trials

| | What happens | Answers and rows | Failed checks |
|---|---|---|---|
| T1 | The revocation file cannot be replaced | same as the trial | `b2` |
| T2 | The daemon is killed at that moment | same | `b2` |
| T3 | No log while a lease is renewed | same | `b3` `b7`, and `b4` (not promised) |
| T4 | No log when an attempt ends | same | `b8` |
| T5 | No log while an attempt is revoked | same | `b10` (not promised) |
| **T6** | **An attempt is revoked while its outputs are being read. No fault** | same | `b1` `b2` |
| Four controls | An end, a revocation, a lease that ends, a renewal | same | none |

Every scenario in this table gives the same answers, rows and failed checks with 20 seeds that lengthen its steps.

### T6, in detail

When an attempt exits, the daemon asks one last time whether it was revoked. Then it computes the SHA-256 of the declared output files, and
only then writes `session.stop` and answers. A revocation that arrives in between is reported as done, and the attempt is still reported as `succeeded`.

| Run | What was done | Result |
|---|---|---|
| Control | An attempt leaves a 150 MB output file | `succeeded`, 3.8 s after its last command |
| 1 to 3 | The same, revoked 0.5 s after that command | `revoke` exits 0. 2.5 to 3.2 s later the caller gets `succeeded` with the output's digest. The log says `session.revoked`, then `session.stop` |

- **Sandbox's ADR-063 wanted to prevent exactly this:** "a scheduler that revoked an attempt must not commit that attempt's outputs".
- **The window is as long as the hashing.** The attempt itself decides how large its files are. This was a debug build, which hashes slowly; a release
  build was not tried.
- The attempt had already ended when it was revoked. So nothing ran on; what is wrong is the result.

### The old races

Each comes back when Sandbox's repair is switched off in the model, and none of them with the repair on.

| | Race | Failed checks |
|---|---|---|
| #3 L2 | Success after a revocation | `b1` `b2` |
| #3 L3 | An attempt runs on after its result (macOS) | `b14` |
| #3 L4 | A retry beside what a dead daemon left (macOS) | `b14` `b15` |
| #3 A1 | An approval after a revocation | `b12` |
| #3 A2 | A grant's row without a grant | `b13` |
| #5 | A hand-over without a margin | `b11` |
| #5 | A clock further behind than the margin | `b11` |

#5 also shows an effect that reaches its receiver after a hand-over. This model has no such receiver, as the ADR decided.

### Predictions nobody has tried

| Scenario | What the model says | Failed checks |
|---|---|---|
| The attempt ends between a revocation's row and its file, no fault | `succeeded` after `session.revoked` | `b2` |
| T1, for a capability | The same as T1 | `b2` |
| The clock jumps ahead, somebody revokes something else, the clock is set right | The first revocation is gone, and its attempt can start again | `b1` `b2` |
| A workload is revoked while an approval is between its check and its row | The approval is granted after the revocation is done | `b12` |
| macOS, the daemon is killed before the caller knows the session | The attempt runs on after its result | `b14` |
| Only the daemon stands still while a lease ends | The attempt outlives its lease, and a second host starts another | `b6` `b11` |
| A renewal works but its answer is lost | Two hosts run the workload | `b11` |
| The same, but the scheduler counts every renewal it asked for | One host at a time | none |

These are **reasons to look, not findings**. The last two rows say that the scheduler can avoid that overlap without any change in Sandbox.

## Checks of the checks

Each of the 19 places where a check reports a violation has a hand-written trace that makes it report, and a test counts them. The checker reads the
trace only and shares no rule with the daemon. Each of the 15 checks had something to judge in at least one scenario.

## Data

In [`data/exp-0079/`](data/exp-0079/): every trace, report and manifest, and minimal scenarios for T1 to T4 and T6. All 41 manifests pass
`verify-evidence` for a clean, known build. The smallest T6 has one attempt, one revocation and no fault.

## Limits

- **The trials' scripts and logs are not committed.** S2 has to repeat T1 to T4 and T6 from a committed harness.
- **A tick is not a duration.** The model cannot say how often any of this happens.
- **A record file is replaced whole or not at all**, and can always be read. Power loss is not modelled.
- **Not modelled:** issuing and delegating capabilities, a request's own deadline, the end of a fence's 7 days, and everything about leaving the sandbox.
- The model, the checks, the trials and this record have one author. An independent review is outstanding.

## AI assistance

Claude wrote the model, the tests, the scenarios and this record, and ran the trials. The student should be able to explain why one last look
at the revocations is not enough if the answer comes later, and why the checker judges a revocation by the host's clock.
