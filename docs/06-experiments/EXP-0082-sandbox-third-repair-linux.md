---
title: "EXP-0082 — Does Sandbox's third repair hold on Linux? (ADR-0070)"
type: experiment
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# EXP-0082 — Does Sandbox's third repair hold on Linux? (ADR-0070)

**Private.** The commit is not published. Nothing here goes to Sandbox's public repository until the owner decides.

## Question

Sandbox's session repaired T12 to T15 on a Mac and asked for a test on Linux ([request](sandbox-authority-third-request.md)). Do they now end as they should? Do T1 to T11 still hold? Does the repair
break something?

**Answer:** T12 to T15 hold, and so do T1 to T11. But the repair brings **one new fault (T16)**: an attempt that finishes in time, within the last second before its `wall_secs`, can be reported `timed_out`,
and its outputs are lost. The [AI review](ai-review-sandbox-third-repair.md) found the same fault, and two older ones (T17, T18).

## Kinds of result

Implementation tests: Sandbox's own suite, and trials by hand on the real programs, on one Linux machine. Nothing here is a simulated result, campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Third repair | `66b74427055b14d3eb3faf62c61ff2223e9b1121`, on `0c6b0cf`; local only. Tested from a copy with the same git tree, `6a40b3c7` |
| Control | `0c6b0cffa8b7c9c8d48b25f19d08b8367b0288dc`, the second repair |
| Machine | Linux x86_64 container, 4 cores, run as root, bubblewrap, no KVM; debug builds |

## Sandbox's own checks on Linux

| Check | Result |
|---|---|
| `cargo test --workspace --no-fail-fast --locked` | 754 passed, **4 failed**, 4 ignored |
| The 4 again, without this container's commit signing (3 `git` tests) and not as root (`i1_the_daemon_is_not_dumpable`) | all pass |
| clippy with `-D warnings`, fmt | clean |
| gVisor, KVM, cvc5 gates, Sandbox's CI, macOS | **not run** |

## The four repairs

| | Situation | `66b7442` | Control `0c6b0cf` |
|---|---|---|---|
| T12 | Three attempts with an aggregate limit are killed during a large `fsync`. How late does a fourth attempt with a lease end? | 0.2, 0.1, 0.2 s | 5.0, 5.1 s (EXP-0081) |
| T12 | The same with one attempt and three times the data | 0.2 s | 1.2 s, with a third of the data (EXP-0081) |
| T12 | Three attempts without a limit | 0.2 s | 0.0 s (EXP-0081) |
| T13 | An 8 TB sparse output, then a revocation | `cancelled/revoked` after 0.2 s; `daemon stop` works | still hashing after 3 s; `daemon stop` refused |
| T13 | The same, then SIGTERM | `error/broker_unavailable` after 0.0 to 0.2 s; the next attempt succeeds after 0.3 s | next attempt fails after 15.1 s |
| T13 | The end of a lease, `wall_secs`, `not_after`, a higher fence | each ends the reading within 0.5 s, with the right reason | not run |
| T13 | An 8 TB sparse **input**, then a revocation or SIGTERM | refused at once; the command did not run | not run |
| T14 | The old process number is forced on a stranger | the stranger lives; also after SIGTERM | killed by signal 9 |
| T15 | A second call with 300 KB to a server that does not read | the first call stops 19.9 s after the normal end | 42.2 s |

- **T12 needs a changed build**, because this container has no memory, pids or cpu controllers: it reports them as present and skips their files. The code that kills was not changed.
- **One case of T13 is left and written down** in Sandbox's ADR-082: a caller that cancels while outputs are read is not noticed. In one run the attempt was still open 25 s later.
- **One result is different on purpose.** A daemon that is told to stop while it hashes a finished attempt's output now says `error/broker_unavailable`; before, it finished and said `succeeded`.
- Hashing is not slower: 200 MB take 3.4 to 4.0 s now and 3.4 to 3.9 s before, 6 runs each (debug builds).

## T1 to T11 again

All end as in [EXP-0081](EXP-0081-sandbox-second-repair-linux.md): T7 at most 0.24 s after the lease in 10 trials; T9 within 0.2 s, and 19.9 s after a normal end; T10 no approval, 3 of 3;
T1 to T6, T8 and T11 once each. No session was left without its end on record.

## T16: finished in time, reported as timed out

- **What.** `ADR-082` says that a deadline counts until the result is on record. The check (`Session::spent` in `enforcer.rs`, `Ending::look` in `exec/ending.rs`) compares whole seconds: the start is
  rounded down, and `now() >= start + wall_secs` can be true up to 1 second before the time is over. The thread that kills measures exactly, so only the result is wrong.
- **Seen.** The start was spread evenly over the parts of a second. The commands exited 0.

| Limit and command | `66b7442` | `0c6b0cf` |
|---|---|---|
| `wall_secs` 3, the command needs 2.3 s | **3 of 10 `timed_out/deadline`**, no outputs | 10 of 10 succeeded |
| `wall_secs` 1, the command needs 0.05 s | **1 of 20 `timed_out/deadline`**, no outputs | 20 of 20 succeeded |

- **New with this repair:** the control never does it.
- **How serious.** Finished work is thrown away and the record says something false. It needs a command that ends less than a second before its limit, so it is rare with long limits.
- **A repair:** measure the time since the start with the same exact clock as the thread that kills, and add a test with a start late in a second.

## Limitations

- One machine, small numbers of runs, debug builds. T12 without real cgroup controllers.
- The author of these trials is a language model, and so is the author of the repair.

## Related

- [AI review of this repair](ai-review-sandbox-third-repair.md), [fourth request](sandbox-authority-fourth-request.md), [AI review of the second repair](ai-review-sandbox-second-repair.md), [ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md), [ADR-0071](../05-decisions/0071-ai-review-counts.md)
