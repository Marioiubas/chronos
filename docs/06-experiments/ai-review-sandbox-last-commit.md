---
title: "AI review of the last commit of Sandbox's pull request 27, and the answers"
type: experiment
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# AI review of the last commit of Sandbox's pull request 27, and the answers

The reviewer was a new AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). It read `a207ee2` only, **after the merge**. The idea for the repair had gone through the author, so the author's
own reading did not count. Its [report](data/ai-reviews-2026-12-24/sandbox-last-commit.txt) is kept as it was written. With it, every commit of the pull request has been reviewed by an AI. No person has reviewed them.

**Its verdict: good with corrections.** No new fault in the daemon. The corrections are mostly words that say more than is true.

## Findings and answers

"Checked" is what the author ran again on `a207ee2`.

| | Finding | Checked | Answer |
|---|---|---|---|
| Q1, low to medium, new words | "As long as the daemon" is not true at the start: a daemon that hangs before it serves holds the lock and has no file | Audit log locked by another program: daemon alive, lock held, no file, until it gave up after 5.0 s | **Right** |
| Q2, low to medium, older | An agent's session that is given up after 10 s **never gets its `session.stop` row**, even if its process then goes and the daemon ends normally. ADR-079 reads as if it did | A frozen `bwrap`, and the test program `brokerd-held`: no row. The author added two cases: the same for `broker exec`, and the next daemon does not write the row either | **Right.** The log then looks as after a crash. It is a gap, not a false row |
| Q3, low, artificial | The daemon does not wait for its plain threads, only for those of its runtime | A frozen `brokerd-ctl` thread: file gone after 0.01 s, lock still held after 4 s | **Right.** No natural case is known |
| Q4, low, older | The file is also left after SIGINT, SIGHUP, SIGQUIT and a panic | The three signals, once each: left. The panic was not repeated | **Right.** Harmless: ADR-079 says to check the number |
| Q5, low, tests | A failing new test leaves its stand-in process for up to 2 minutes | Read | **Right** |
| Q6, very low, tests | One passing test leaves a directory in `/tmp` on each run | Read. It follows from Q2 | **Right** |
| Q7, wording | The daemon waited for its threads before too; only the order is new | Read | **Right** |

## What follows

- None of this needs the merge undone. The [seventh request](sandbox-authority-seventh-request.md) asks for a small pull request, when it suits the owner.
- **Q2 matters for the model.** A session that ran and has no end row is possible in the merged version when a killed process does not go and the daemon is told to stop. The third model of [ADR-0070](../05-decisions/0070-sandbox-authority-campaign.md) has to allow this or state it as
  a limit. It must not promise a row there.

## Limits of this review

One Linux container, one kernel, debug builds, no gVisor, no KVM, no macOS. Author and reviewer are both language models and can miss the same thing.
