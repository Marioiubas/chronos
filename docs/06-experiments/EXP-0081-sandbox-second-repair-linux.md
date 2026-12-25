---
title: "EXP-0081 — Does Sandbox's second repair hold on Linux? (ADR-0070)"
type: experiment
status: verified
created: 2026-12-24
updated: 2026-12-25
tags: [chronos]
---

# EXP-0081 — Does Sandbox's second repair hold on Linux? (ADR-0070)

**Private.** The commit is not published. Nothing here goes to Sandbox's public repository until the owner decides.

## Question

Sandbox's session repaired T5 (as option B) and T7 to T11 on a Mac and asked for a test on Linux ([request](sandbox-authority-followup.md)). Do the old trials now end as they should? Does the
repair bring something new?

**Answer:** every old trial now ends as it should. But a lease can still be overrun in **one case, Linux only (T12)**: an attempt with aggregate limits whose processes cannot die at once makes the end of *other* attempts late, by up to 2 seconds each. This is older than the repair, which made it shorter. (**Corrected 2026-12-25:** this record first said that the repair had brought T12.) The [AI review](ai-review-sandbox-second-repair.md) found T12 too, and three more.

## Kinds of result

Implementation tests: Sandbox's own suite, and trials by hand on the real programs, on one Linux machine. T12 uses Sandbox's real enforcer in a scratch program, not the whole
daemon. Nothing here is a simulated result, campaign evidence or an observation of production.

## Versions

| Item | Value |
|---|---|
| Second repair | `0c6b0cffa8b7c9c8d48b25f19d08b8367b0288dc`, on `main` `bcc877a`; local only. Tested from a copy with the same git tree, `7f89d66e` |
| Control | `5b294e4d905a3ffe57aa4fe83411f9487b05aa31`, the first repair |
| Machine | Linux x86_64 container, 4 cores, run as root, bubblewrap, no KVM; debug builds, Rust 1.96.0 |

## Sandbox's own checks on Linux

| Check | Result |
|---|---|
| The tests it asked for: `agreement_tests`, `m17_over`, `m15_leases`, `m16_agreement`, `m3_mcp` | 34, 7, 3, 3 and 2 passed, none failed |
| `cargo test --workspace --no-fail-fast --locked` | 734 passed, **4 failed**, 4 ignored |
| The 4 again, without this container's commit signing (3 `git` tests) and not as root (`i1_the_daemon_is_not_dumpable`) | all pass |
| clippy with `-D warnings`, fmt | clean |
| KVM, cvc5 gates, Sandbox's CI, macOS | **not run** |

## The old trials

How long after the end of its lease the attempt still gave a sign of life. A value near 0 is right; Sandbox allows a 250 ms tick and the time to end it.

| | Situation | `0c6b0cf`, each run | Control today |
|---|---|---|---|
| T7a | Four 400 MB outputs are hashed at once | 0.1, 0.0, 0.1 s | 9.5 s |
| T7b | Four revocations wait for a locked log | 0.1, 0.2, 0.0 s | 1.5 s |
| T7c | The log is locked just after `session.start` | 0.0, 0.1, 0.1 s | 1.9 s |
| T7d | One denied connection while the log is locked | 0.0, 0.1, 0.2 s | 2.5 s |
| T7d | The attempt does that to itself for 12 s | 0.1, 0.2 s | not run today |
| T7e | Four requests with 400 MB of inputs | 0.1, 0.0, 0.0 s | not run today |
| new | Five leases end one second apart, with hashing, 30 waiting revocations, denied connections and a locked log | 0.0 to 0.1 s for all, 2 runs | not run |

| | What happens now | Runs |
|---|---|---|
| T1 to T4 | As after the first repair | 2 of 2 |
| T5, option B | `revoke` exits 1, and the attempt ends `cancelled/cancelled` | 2 of 2 |
| T6 | `cancelled/revoked`, no outputs | 1 of 1 |
| T8 | `broker doctor` says 1 in force, and what the number leaves out | 2 of 2 |
| T9, lease and revocation | The MCP server's call ends within 0.2 s | 4 of 4 |
| T9, normal end | The call may work on for 20 s (19.9 s seen). A next attempt with a higher fence on the same host ends it before it starts | 1 each |
| T10, revoked and run out | No approval, no `approval.granted` row | 3 of 3 |
| T10, superseded; past its lease | No approval | 3 of 3; 1 of 1 |
| T11 | `session.stop` is on record, `daemon stop` works | 3 of 3 |
| new | The daemon is told to stop while it hashes, and a new command comes at once: the new daemon starts only after the old one has ended; every session has its end | 2 of 2 |

If the log stays locked longer than the 5 seconds that Sandbox waits, a session's `session.stop` row is lost. The daemon says so in its own log. That was so before, and no result says `succeeded` then.

## T12: one attempt that cannot die delays the end of others

- **What.** All attempts are now ended by one thread. On Linux, when an attempt has aggregate limits, ending it calls `SessionCgroup::kill` (`launcher/src/cgroup/linux.rs:210`), which **waits up to 2 seconds**
  until no process is left. During that time nobody else's lease or revocation is enforced.
- **When.** A process stuck in the kernel dies late, for example one that writes to a disk or network share that does not answer.
- **Seen.** Real enforcer, real cgroups, a frozen file system. An ordinary leased attempt lived on after its lease:

| Stuck attempts | Late by, 3 runs each |
|---|---|
| 0 | 0.1 s (1 run) |
| 1 | 2.2, 2.2, 2.1 s |
| 2 | 4.2, 4.2, 4.2 s |
| 3 | 6.2, 6.2, 6.1 s |

- **Not a cause:** three attempts that die at once (0.0 s) and two with 3 GB of memory each (0.4 s).
- **The whole daemon does it too.** The reviewer's trial, repeated here: three attempts with an aggregate limit are killed while they write much data to disk, and a fourth attempt has a lease. It needs a changed build,
  because this container has no memory, pids or cpu controllers; the code that kills and waits was not changed.

| Build | The fourth attempt was late by | Runs |
|---|---|---|
| `0c6b0cf`, three attempts with a limit | 5.0, 5.1 s | 2 |
| `0c6b0cf`, one attempt with a limit | 1.2 s | 1 |
| `0c6b0cf`, three attempts without a limit | 0.0 s | 1 |
| `bcc877a`, the public `main`, three with a limit | 9.5, 9.5 s | 2 |
| `bcc877a`, three without a limit | 0.0 s | 1 |

- **Older than the repair.** This record first said "new with this repair", from reading only. The control shows that it was wrong. macOS has no cgroups, so tests there cannot show T12.
- **A repair:** the thread writes `cgroup.kill` and goes on; whoever tears the session down waits.

## What comes next

- **No model of `0c6b0cf`.** T12 changes the code again, so the third model is written for the commit that will be published. Until then the search of EXP-0080 has not been repeated for the second repair.
- The [AI review](ai-review-sandbox-second-repair.md) is done ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). The [third request](sandbox-authority-third-request.md) goes to Sandbox's session through the owner.

## Limits

- **The trials' scripts and logs are not committed.** S2 has to repeat them from a committed harness.
- **Few runs, one machine,** debug builds. The controls ran the same day on the same machine.
- Sandbox's session tested macOS; I did not.

## AI assistance

Claude ran the tests and trials and wrote this record. Another Claude session wrote the repair. The student should be able to explain why a thread that must be on time may not wait for anybody, not even for a process to die.
