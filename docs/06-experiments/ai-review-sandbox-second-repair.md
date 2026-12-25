---
title: "AI review of Sandbox's second repair, and the answers (private)"
type: experiment
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# AI review of Sandbox's second repair, and the answers (private)

**Private until the repair is published.** The reviewer was an AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It got the source before and after, the
[request](sandbox-authority-followup.md) and the scripts of the trials, but not the results of [EXP-0081](EXP-0081-sandbox-second-repair-linux.md) or the suspicion about T12. Its
[report](data/ai-reviews-2026-12-24/sandbox-second-repair.txt) is kept as it was written.

**Its verdict on `0c6b0cf`: ready with corrections.** T5, T8, T9, T10 and T11 hold. T7 holds except with aggregate limits. No test, check or invariant was weakened.

## Findings and answers

"Checked" is what the author ran on the real programs with the reviewer's scripts, after reading them and the source.

| | Finding | Checked | Answer |
|---|---|---|---|
| 1, high | The thread that ends attempts waits up to 2 s for each session whose processes cannot die at once, if it has aggregate limits | New: 5.0 and 5.1 s late. Public `main`: 9.5 and 9.5 s. Without limits: 0.0 s | **Right: T12.** Found by both sides independently. It is older than the repair; EXP-0081 said otherwise and is corrected |
| 2, medium | An attempt with a sparse 8 TB output keeps the daemon hashing for hours. After SIGTERM no new daemon can start | New: `broker_unavailable` after 15.1 s, the old daemon still there. `main`: the next attempt succeeds after 0.4 s. 1 run each | **Right: T13.** The endless hash is older, the lockout is new with ADR-079 |
| 3, medium | After an attempt has ended, its old process number is sent SIGKILL again. If another program of the same user has that number by then, it dies | It dies in both versions, 1 run each, with the number forced | **Right: T14.** Older, and rare in normal use |
| 4, low | About 600 refused connections with a locked log stall the shared threads | 700: `daemon status` takes 8.2 and 9.4 s. 450: 0.01 s. The lease ends on time | **Right.** A limit to write down |
| 5, low | The 20 s after a normal end are not kept if the MCP server does not read its input | The call worked on for 42.3 s, 1 run | **Right: T15.** Older. The owner's rule for T9 was 20 s after a normal end |
| 6, low | The list of revocations and fences grows while any session stays open | Read | **Right.** A limit to write down |
| 7, low | `broker revoke` can take longer than the 5 s of ADR-077 | 7.2 and 9.5 s in the runs of finding 4 | **Right.** A sentence to correct |

## Limits of this review

One Linux container, debug builds, no real cgroup delegation, no KVM, no macOS. Several results rest on one run. Author and reviewer are both language models and can miss the same thing.
