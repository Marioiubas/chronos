---
title: "AI review of Sandbox's draft pull request 27, and the answers"
type: experiment
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# AI review of Sandbox's draft pull request 27, and the answers

The reviewer was a new AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It read what changed from `f70807d` to `6ef747d`, the head of the draft
[Sandbox pull request 27](https://github.com/Marioiubas/sandbox/pull/27). The commits before were reviewed [earlier](ai-review-sandbox-fourth-repair.md). It was not told that the author had results. Its
[report](data/ai-reviews-2026-12-24/sandbox-draft-pull-request.txt) is kept as it was written.

**Its verdict: ready with corrections.** The two commits break nothing it could find. No test, check or invariant is weakened. One correction matters.

## Findings and answers

"Checked" is what the author ran again on `6ef747d`, mostly with the reviewer's scripts.

| | Finding | Checked | Answer |
|---|---|---|---|
| P1, medium, older fault, new sentence | `brokerd.pid` still goes while the daemon stays, if the process left over is that of an **MCP server** | Special build, the server's `bwrap` frozen: both stop rows after 20 s, file gone 0.02 s after SIGTERM, daemon still there after 32 s, next daemon refused after 15.1 s | **Right.** The author had tried only the agent's own process. ADR-079's new sentence is wrong here |
| P2, low, older | The same while an MCP server's program is hashed | A sparse file of 1 GiB named 8 times: file gone after 0.06 s, daemon still there after 20 s, when the trial ended | **Right** |
| P3, very low | The file can stay although the daemon has ended | Not repeated. ADR-079 says so | **Right** |
| P4, low, prototype only | When the gVisor probe fails, launches that come together queue, each with its own try. One that hangs holds all of them | A stand-in that fails after 1 s, 6 callers: answers after 1, 2, 3, 4, 5 and 6 s. The hang was only read | **Right.** It fails closed. The comment is true only of success |
| P5, very low | The T17 test's helper reads the output only at the end and does not show it when it fails | Read | **Right.** Harmless with today's few lines |
| P6, very low | The unit test for `brokerd.pid` raises a counter, so it could not find P1 | Read; P1 shows it | **Right** |
| P7, very low | The message of `6ef747d` states a cause as a fact that ADR-074 calls "our reading" | Read | **Right.** The commit is public and is not rewritten |

**The reviewer's idea for P1 to P3** was to remove the file in `main.rs`, after the runtime is gone. It had not tried it. The author did, in a scratch copy that was then deleted. With the frozen server and while hashing, the
file stayed as long as the daemon did. When the frozen process went on, both were gone. In an ordinary stop both were gone after 0.06 s. Two unit tests expect the removal at another place and would have to move.

## What the author had missed

P1 is the same question as R1 of the review before, asked about the other kind of process. The [fifth request](sandbox-authority-fifth-request.md) said "only when no session is left". The other session did that, and the
counter it used does not know the servers' processes. A better request would have named the goal: the file stays as long as the daemon.

## Limits of this review

One Linux container, one kernel, debug builds, no real gVisor guest, no KVM, no macOS. P1 used a changed build with a frozen process. Author and reviewer are both language models and can miss the same thing.
