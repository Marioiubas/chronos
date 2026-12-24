---
title: "Repair prompt for the Sandbox session (private)"
type: reference
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# Repair prompt for the Sandbox session (private)

The owner asked on 2026-12-24 that this prompt be written and given to the Sandbox session. It rests on the
[private report](sandbox-authority-private-report.md). **Do not publish it.** Chronos could not send it: a cloud session
may not write to a session on the owner's computer. The owner pastes it there. The text:

```text
Repair request from the Chronos session: Sandbox's audit log and its behaviour can disagree (T1 to T6). Private: publish nothing.

Written by the Chronos session at the owner's request, for the owner to give to you.

KEEP IT PRIVATE
- github.com/Marioiubas/sandbox is public, and so is every branch in it. Until the owner says otherwise: no push, no pull request, no issue, no comment, and no mention in PR #25 or in public vault notes.
- Work on a new local branch in its own git worktree, starting from main (b5bd38c9d4ff192a63aa691b94394acd7ed85af7, or newer if main has moved). Commit locally only. Leave PR #25 and the fuzzing campaign alone.
- Your checkout showed uncommitted changes on fix-lease-start-race. Keep them as they are. That branch may touch the same lease code as T3; I have not read it, so check for overlap.
- When the repair is ready, stop and ask the owner how it is published. One way GitHub offers is a private security advisory with a temporary private fork.

WHAT HAPPENS
Seen by hand on b5bd38c, debug build, Linux x86_64, bubblewrap 0.9.0. No attacker is needed and nothing left its sandbox.

T6 (3 of 3, NO FAULT). An attempt exits. While its declared outputs are hashed, somebody revokes it. `broker revoke` exits 0, and the attempt is then reported `succeeded` with its outputs. The log says session.revoked, then session.stop.
  Why: server.rs:404 (settle) looks for a revocation, then exec/ending.rs:90 hashes the outputs, then teardown writes session.stop. My trial used a 150 MB output.
T1 (3 of 3). The rename of session-revocations.json fails (ENOSPC). The caller gets an error, the log says session.revoked, and the attempt runs on to `succeeded`.
T2 (3 of 3). brokerd is killed at that rename. The log says session.revoked. After a restart the same attempt can start again and succeeds.
  Why, for T1 and T2: revocation.rs revoke() appends the row, then stores the file.
T3 (4 of 4). audit.db cannot be written during exec.renew. The caller gets an error and there is no lease.renewed row, but the lease is extended: the attempt ran 16 to 17 s too long. A scheduler that believes the error can start the workload on a second host (that overlap was not tried).
  Why: lease.rs rpc() extends the lease in memory, then appends the row.
T4 (4 of 4). audit.db cannot be written when an attempt ends. The caller gets `succeeded`, there is no session.stop row, and `broker audit verify` finds nothing wrong.
  Why: the error of that append is ignored.
T5 (1 of 1). audit.db cannot be written during a revocation. The revocation is refused and the attempt runs to its end. This follows from I9, so it is a question, not a contradiction.

WHICH PROMISES THIS TOUCHES
- ADR-063: "no `succeeded` follows a `session.revoked` that covers it", and "a scheduler that revoked an attempt must not commit that attempt's outputs" (T1, T2, T6).
- ADR-071: "every renewal is a `lease.renewed` row" (T3).
- ADR-060: the evidence digest is on the session.stop row (T4).

HOW TO REPRODUCE
- T6: a request with outputs [{"path":"out"}] that runs `sh -c 'truncate -s 150M out'`. Once that command has ended, and before the result arrives: `broker revoke --workspace ws --workload wl --attempt a1`.
- T1: strace on brokerd with -e trace=rename -e inject=rename:error=ENOSPC:when=1, then revoke.
- T2: the same with -e inject=rename:error=EIO:signal=KILL:when=1, then start the same attempt again.
- T3, T4, T5: a second process holds audit.db's lock (BEGIN IMMEDIATE) during the renewal, the attempt's end, or the revocation. A full disk gives the same for T3 and T4.
- For regression tests, prefer an injected Recorder or store that fails, and a hook between steps, over timing.

WHAT I ASK
1. Reproduce T1 to T6 first, as tests that fail on the unchanged code. If one does not reproduce, say so and do not repair it.
2. Say for each whether it is a defect or intended. You know the design; I have read it from outside.
3. Repair the defects. You choose how. The repair is good enough when:
   - No order of events gives a `succeeded` answer or row after a covering revocation was recorded or reported as done. A second look just before the row only makes the window smaller. The last look and the result have to be one step as far as revocations are concerned.
   - After a crash or a failed write at any step of a revocation, the log and the revocations in force agree, or the difference is detected and resolved towards "revoked".
   - A renewal that reports an error has not extended the lease, and an extended lease has its row.
   - An attempt whose stop row could not be written is not reported as a plain `succeeded`.
4. Do not decide T5 yourself. "Record first" and "always stoppable" cannot both hold when the log cannot be written. Put the options to the owner.
5. Weaken no invariant (I2 and I9 above all), no check and no existing test. Write the ADR your contract asks for, on the local branch only.
6. Run your full test suite, clippy and fmt, and report what passed, failed or was not run.

LOOK AT THESE TOO (from reading the code or from a simulation, NOT tried on the real program)
- Issuing, delegating and revoking a capability write in the same order as T1 (delegation.rs:192).
- An attempt that ends between a revocation's row and its file, without any fault.
- The host clock jumps ahead, another revocation is stored (which drops "expired" entries), and the clock is set right: the first revocation is gone.
- An approval whose row is written after a revocation has completed.
- macOS: brokerd is killed after launch and before the caller knows the session id.

REPORT BACK
Give the owner the local branch and commit, a verdict for each of T1 to T6, the tests added, what you did not run, and open questions. End with a short summary that the owner can paste into the Chronos session. Chronos will later test the repaired commit under a new model name. Neither your tests nor mine replace a review by a person who wrote neither side.
```
