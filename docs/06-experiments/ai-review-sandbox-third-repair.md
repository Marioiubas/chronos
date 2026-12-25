---
title: "AI review of Sandbox's third repair, and the answers (private)"
type: experiment
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# AI review of Sandbox's third repair, and the answers (private)

**Private until the repair is published.** The reviewer was a new AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the source before and after, the
[request](sandbox-authority-third-request.md) and a small helper to start the real programs. It was not told that the author had results or suspicions, or what they were. Its
[report](data/ai-reviews-2026-12-24/sandbox-third-repair.txt) is kept as it was written.

**Its verdict on `66b7442`: ready with corrections.** T12 to T15 each meet their "good enough when" on Linux. One new fault is to be corrected first. No test, check or invariant was weakened.

## Findings and answers

"Checked" is what the author ran on the real programs, with the reviewer's scripts unless it says otherwise. "Before" is `0c6b0cf`.

| | Finding | Checked | Answer |
|---|---|---|---|
| 1, high, new | An attempt that ends in time can be reported `timed_out` | With the author's own trial, before the review: 3 of 10 and 1 of 20; before: none | **Right: T16.** Found by both sides independently |
| 2, medium, older | While a killed process is stuck, a revocation of another attempt waits, because the teardown holds a shared lock | Needs a special build. 2.51 s in both versions; the revoked attempt ran on for 2.45 and 2.50 s | **Right: T18** |
| 3, medium, older | `broker mcp connect` started with pipes passes on only the first answer on this kernel | 0 of 20 calls in both versions; 20 of 20 with a stub that reads and writes plainly. The kernel alone shows it too | **Right: T17.** One kernel, 6.18.44; no other was tried |
| 4, low | ADR-079 names `brokerd.pid` to find a daemon that does not end, but the file is removed first | No such file while it ends, both versions | **Right.** Words |
| 5, low, new | If the caller dies as the command ends, the row can say `cancelled` when there is an output | 6 of 8 `cancelled` with an output, 0 of 8 without; before: 0 of 16 | **Right.** A sentence. Nobody is left to get the result, and it does not say `succeeded` wrongly |
| 6, low, partly older | More than 2 MiB unread stops the relay both ways, also for a server that does read | 6 and 10 calls of 700 KB: no answer in both. Before, even 2 calls of 100 KB got none | **Right.** Much better than before; the limit needs a sentence |
| 7, low | "After the teardown's 2 s" is longer | Stop row after 4.1 s, answer after 6.6 s | **Right.** Words |
| 8, low, older | One test fails now and then on a busy machine | 2 of 1336 new, 6 of 1270 before, with 24 copies at once | **Right.** Not worse than before |
| 9, low | Two readings that a stopping daemon does not end are missing from ADR-082's limits | Not run | Taken as it is, from reading |

## Limits of this review

One Linux container, debug builds, no real cgroup controllers, no KVM, no gVisor, no macOS. T12 and finding 2 used a changed build whose kill code is the same. Author and reviewer are both language models and can miss
the same thing.
