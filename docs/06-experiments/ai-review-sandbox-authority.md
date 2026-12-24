---
title: "AI review of the Sandbox models and trials, and the answers (private)"
type: experiment
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# AI review of the Sandbox models and trials, and the answers (private)

**Private until the repair is published.** The reviewer was an AI agent that wrote neither side ([ADR-0071](../05-decisions/0071-ai-review-counts.md)). Its
[report](data/ai-reviews-2026-12-24/sandbox-authority.txt) is kept as it was written. The answers below are the author's.

**Its verdict:** [EXP-0079](EXP-0079-sandbox-authority-model.md) and [EXP-0080](EXP-0080-sandbox-repair-linux.md) stand **with corrections**. T1 to T8 are real, and the repairs of T1 to T4 and T6 held in
every trial. But the repair at `5b294e4` breaks one promise of its own (T10), T7 is wider than we said, and two more defects are older than the repair (T9, T11).

## Findings and answers

"Checked" is what the author ran on the real program at `5b294e4` with the reviewer's scripts, after reading them and the source.

| | Finding | Checked | Answer |
|---|---|---|---|
| R1, high | An MCP tool call works on for up to 20 s after its attempt was revoked or its lease ended, beside the next attempt | Lease: still writing 20.1 s after its end; the next attempt began after 0.2 s. 1 run | **Right. New: T9.** ADR-038 allows 20 s, ADR-071 allows none. The owner decided: end it at once |
| R2, medium | An approval is granted to an attempt that was revoked, if the revocation has run out by then | `session.revoked`, then `approval.granted`, then the end. 1 run; with a normal revocation it is refused | **Right. New: T10.** It breaks decision 3 of ADR-076. The model had the same gap and no check for it |
| R3, medium | T7 needs far less than all threads | One denied network connection with a locked log: 2.5 s, control 0.0 s. A leased attempt can do it to its own lease: 8.8 s. Inputs hashed at the start, 4 requests: 7.7 and 8.2 s | **Right,** and T7 is described again below. With 3 input requests the reviewer saw 7.8 and 8.7 s; here 0.0 to 0.1 s in 3 runs |
| R4, medium | If the caller dies while its attempt starts, the session never ends on record, and `daemon stop` refuses for good | The same, 1 run | **Right. New: T11** |
| R5, low | The checker excuses a revocation from too early on | Read | **Right.** It hid no failure of the repair. Corrected with the next model |
| R6, medium | The four million schedules never contain falling fences, a second host, a caller that dies or MCP servers | Read | **Right.** "No promise was broken" is now limited to what was drawn and checked |
| R7, a question | An approval is also granted to an attempt that is superseded or past its lease | Not run here | Passed on to Sandbox with T10 |
| R8, low | "The model found a first" is too strong: the scenario puts the pause in | Read | **Right.** Corrected |
| R9, low | The scripts of the trials are not committed, and the 71 "predictions" are results of the model | True | **Accepted.** EXP-0080 says so now. S3 fixes real predictions before the runs |

## T7, described again

Any slow or waiting work on the threads that also watch leases can stop the whole daemon, not only when all threads are taken. Seen so far: hashing outputs, hashing inputs, operator requests, and
**one** row about a denied connection while the log is locked, even with 16 threads. Why one waiting thread is enough was observed in stack traces and not fully explained.
An attempt can cause it for itself, so this is also a way around its own lease. It still needs somebody else to hold the log, or files that are large enough.

## What changes

- **The repair text for Sandbox** now has T5 and T7 to T11 ([follow-up](sandbox-authority-followup.md)).
- **The next model** (for the next commit) gets: a check that no approval is granted to a revoked attempt, a caller that dies, the later start of the checker's excuse, falling and mixed fences and a
  second host in the generator. MCP servers are at least a stated limit.
- **The models `b5bd38c` and `5b294e4` and their results stay as recorded.**

## Limits of this review

Linux and debug builds only. The reviewer ran 700,000 of the four million schedules and 800,000 new ones. Author and reviewer are both language models and can miss the same thing.
