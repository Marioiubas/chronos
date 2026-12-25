---
title: "EXP-0083 — Does Sandbox's fourth repair hold on Linux? (ADR-0070)"
type: experiment
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# EXP-0083 — Does Sandbox's fourth repair hold on Linux? (ADR-0070)

**Private.** The commit is not published. Nothing here goes to Sandbox's public repository until the owner decides.

## Question

Sandbox's session repaired T16 to T18 on a Mac ([request](sandbox-authority-fourth-request.md)). T17 could not be reproduced there, because macOS has no `splice(2)`. Do the three repairs hold on Linux? Do T1 to T15
still hold? Does the repair break something?

**Answer:** T16, T17 and T18 hold, and so do T1 to T15. The author's trials found no new fault. One new test fails by hanging, not by an error.
The [AI review](ai-review-sandbox-fourth-repair.md) agrees and adds small corrections.

## Kinds of result

Implementation tests: Sandbox's own suite, and trials by hand on the real programs, on one Linux machine. Nothing here is a simulated result, campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Fourth repair | `f70807d8e0a6e3c606a9f5b5b8c7037fcc7a36c8`, on `66b7442`; local only. Tested from a copy with the same git tree, `6eef7c81` |
| Control | `66b74427055b14d3eb3faf62c61ff2223e9b1121`, the third repair, on the same day and machine |
| Machine | Linux x86_64 container, kernel 6.18.44, 4 cores, run as root, bubblewrap, no KVM; debug builds |

## Sandbox's own checks on Linux

| Check | Result |
|---|---|
| `cargo test --workspace --no-fail-fast --locked`, in two halves at once, without this container's commit signing | 763 passed, **1 failed**, 4 ignored |
| The one again, not as root (`i1_the_daemon_is_not_dumpable`) | passes |
| clippy for all targets with `-D warnings`, fmt | clean |
| The new tests against the source of `66b7442` | the four in `brokerd` fail, the one for T17 never ends (see below) |
| gVisor, KVM, cvc5 gates, Sandbox's CI, macOS | **not run** |

## The three repairs

| | Situation | `f70807d` | Control `66b7442` |
|---|---|---|---|
| T16 | `wall_secs` 3, the command needs 2.3 s; starts spread over the parts of a second | 10 of 10 succeeded | 4 of 10 `timed_out` |
| T16 | `wall_secs` 2, the command needs 1.95 s | 12 of 12 succeeded | 11 of 12 `timed_out` |
| T16 | `wall_secs` 1, the command needs 0.05 s | 20 of 20 succeeded | 20 of 20 succeeded this time; 1 of 20 failed in [EXP-0082](EXP-0082-sandbox-third-repair-linux.md) |
| T16 | Outputs still being read when `wall_secs` is over | `timed_out`, as it should | not run again |
| T17 | `broker mcp connect` through pipes, 20 calls one after the other | 20 of 20 answers; the attempt ends with the agent | 0 of 20; the attempt ran on for 22 s |
| T18 | A killed process is stuck; another attempt is revoked | `broker revoke` took 0.01 s and that attempt stopped at once | 2.52 s, and it ran on for 2.46 s |
| T18 | The same with a start with a higher fence, which the repair's author had not tested | the new attempt ran after 0.13 s | 2.63 s |

- **T18 and T12 need a changed build,** as in EXP-0082. The code that kills was not changed.
- **`brokerd.pid`:** a daemon whose disk does not answer still had the file 20 s after SIGTERM. Before, the file was gone after 0.1 s.
  This is not so in every case: with a frozen child of the broker the file goes after 10 s (R1 of the review).
- **Nothing is left behind** when the daemon is told to stop: 6 rounds with 6 attempts each, 0 cgroups left and 36 stop rows, the same in both versions.

## T1 to T15 again

All end as before. T7: at most 0.21 s after the lease in 5 trials. T9: at once, and 20.0 s after a normal end. T10: no approval, 3 of 3. T12: a fourth attempt ended 0.1 s late at most. T13: eight cases, each ended within 0.3 s and the
next attempt succeeded. T14: the stranger lived in 12 of 12. T15: 19.9 s. T1 to T6, T8 and T11 once each.

## The new test for T17 hangs when the fault is there

- `m17_over::an_agent_that_waits_for_each_answer_gets_it_through_pipes` passed 12 of 12 times on `f70807d`, in 1.0 to 1.5 s.
- On `66b7442` it had not ended after 400 s. It has an alarm of 45 s inside the agent, but the kernel holds the agent in a wait that no signal ends.
- So it notices the fault, but in CI it would show up as a job that runs out of time. A limit outside the agent would give a clear failure.

## Limitations

- One machine, one kernel, small numbers of runs, debug builds. T12 and T18 without real cgroup controllers.
- The author of these trials is a language model, and so is the author of the repair.

## Related

- [AI review of this repair](ai-review-sandbox-fourth-repair.md), [fifth request](sandbox-authority-fifth-request.md), [EXP-0082](EXP-0082-sandbox-third-repair-linux.md), [fourth request](sandbox-authority-fourth-request.md), [ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md), [ADR-0071](../05-decisions/0071-ai-review-counts.md)
