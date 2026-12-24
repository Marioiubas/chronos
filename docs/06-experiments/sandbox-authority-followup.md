---
title: "Private follow-up for the Sandbox session: T5 and T7 to T11"
type: reference
status: verified
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# Private follow-up for the Sandbox session: T5 and T7 to T11

The owner decided on 2026-12-24 that T7 and T8 are repaired before anything is published, and chose option B for T5. **For the owner to paste**, because a cloud
session may not write to a session on the owner's computer. It is private until the repair is published. The evidence is in
[EXP-0080](EXP-0080-sandbox-repair-linux.md) and in the [AI review](ai-review-sandbox-authority.md), which found T9 to T11 and more on T7. **This is version 2:** it replaces the one
with T5, T7 and T8 only.

```text
Second repair request from the Chronos session: T5 and T7 to T11. Private for now: push nothing yet.
(Version 2. If you already have the one with T5, T7 and T8: this replaces it. T9, T10 and T11 are new, and T7 is wider.)

Your repair of T1-T6 (audit-agreement, 5b294e4) holds on Linux x86_64. T1, T2, T3, T4 and T6: 3 of 3 each,
T3 and T4 once each with a really full disk. Suite: 692 passed, 4 failed, 4 ignored; the 4 failures come from my container
(signed git commits, root) and fail on b5bd38c too. clippy and fmt are clean. Not run: KVM, cvc5, your CI.

THE OWNER HAS DECIDED
1. Repair T7 and T8 (below) before anything is published.
2. T5: option B of ADR-076.
3. Then the repair goes to GitHub as a pull request, and an AI that wrote neither side reviews it.

NOT DECIDED YET: ASK THE OWNER BEFORE YOU START ON THESE
T9, T10 and T11 were found after that decision. Chronos suggests repairing all three in the same step. T9 changes a documented
behaviour (ADR-038), so it needs a clear yes.

T5, OPTION B
When the session.revoked row cannot be written, `broker revoke` ends the attempts in scope all the same. The caller gets an error
that says: they were ended, nothing is on record, and later starts are not refused.
Good enough when:
- No attempt that was ended this way is `succeeded`, and its result does not say `revoked`.
- Nothing is added to the revocations in force, neither in memory nor in the file.
- A result that was on record before the request stands, as in your point 2.
- The same holds for revoking a capability, or you say why it should not.
- I9 gets the exception in writing, for ending work only. Starting, extending and granting stay "row first".
- The test that pins today's T5 changes because the owner decided so. Say that in the ADR.

T7: A LEASE IS OVERRUN WHILE brokerd IS BUSY OR WAITS FOR ITS LOG
Older than your repair; b5bd38c does it too. ADR-071 promises: nothing runs after lease_expires_at plus kill latency
(250 ms tick, then teardown).
 a) As many attempts as there are cores have large outputs hashed at once. 4 cores, 4 x 400 MB, debug: the leased attempt
    lived 5.3 and 6.2 s too long. Release, 4 x 4000 MB: 0.9 and 1.5 s, and a revocation took 3.8 s.
    With 3 such attempts: at most 0.1 s.
 b) As many operator requests as cores wait for a locked audit.db: 1.8 s, release 1.6 s. With 2: 0.0 s.
    Cause of a and b, as I read it: hashing (exec/ending.rs) and operator requests run on tokio's worker threads
    (main.rs:48), so neither the 250 ms lease tick nor the revocation watch runs.
 c) audit.db is locked right after the session.start row: 1.8 to 2.5 s.
    Cause: the session.ready row (session/launch.rs:313) is written before the loop that watches the lease starts (:344),
    and may wait 5 s.
 d) One denied network connection of any attempt while audit.db is locked: the whole daemon stands still, 2.5 s too long
    (control 0.0 s), also with 16 threads. A leased attempt can do this to its own lease: with denied connections in a loop
    and the log locked for 12 s, it lived 8.8 s too long.
    Cause, as I read it: the row is written on a tokio thread (pipeline.rs:173). l7_pipeline.rs and mcp/relay.rs look the same.
    Why one waiting thread is enough is not fully explained: in the stacks the other threads sleep and none polls the timers.
 e) Inputs hashed at admission (exec.rs, admit): 4 requests with 400 MB each, debug: 7.7 and 8.2 s. No fault needed.
Reproduce a: start 4 `broker exec` that each declare one output made with `truncate -s 400M`, start a fifth with a fence and a
lease of 4 s, then let the four end together. Compare the last write of the fifth with lease_expires_at.
Good enough when:
- The end of a lease does not depend on how much other work the daemon has, on the size of outputs, or on the log.
  More threads only move the limit. Look for all slow or waiting work on those threads, not only these places:
  every audit row, every hash, every read of the log.
- The same is true for a revocation that is on record: it ends its attempts without waiting for somebody's hashing.
- ADR-071's promise stays as it is written. Do not widen it to fit the behaviour.

T8 (small, new with your repair): after a revocation whose file could not be replaced, `broker doctor` says
"revocations: 0 in force" (broker-cli/src/cmd/doctor.rs:112 reads the file, not the daemon). The revocation is enforced.
Good enough when doctor never shows fewer than are in force, or says that it cannot know.

T9: AN MCP CALL WORKS ON FOR 20 s AFTER ITS ATTEMPT IS OVER (older than your repair)
A tool call was running when the attempt was revoked, or when its lease ended. The result came after 0.1 to 0.7 s, the next
attempt with a higher fence started at once, and the call still wrote to the server's writable directory for 20 s.
Cause: DRAIN = 20 s (mcp/relay.rs:24). ADR-038 point 7 allows this window. ADR-071 says that no process of a leased attempt runs on
and that a workload has at most one attempt on a host. Both cannot be true.
Suggested, if the owner says yes: a revocation, the end of a lease and a higher fence end the attempt's MCP servers like its other processes. An
attempt that ends normally may keep the window. Say so in ADR-038 and ADR-071. If you see a reason against this, stop and say it.

T10: AN APPROVAL IS GRANTED TO A REVOKED ATTEMPT (your repair's own promise)
ADR-076, decision 3: a revocation made while an attempt runs or ends counts for it "even if it expires first". But grant_json asks
only is_revoked(.., now()) (approvals.rs:317) and not the attempt's watch.
Reproduce: an attempt with a pending approval and a 400 MB output; when its command is done, `broker revoke --ttl 1`; 2 s later
`broker approve` exits 0. Rows: session.revoked, approval.granted, session.stop. With the usual ttl it is refused.
Good enough when a grant asks what the attempt's end asks. Also decide, and write down, whether an attempt that is superseded or
past its lease may still be granted an approval: today it is.

T11: A CALLER THAT DIES DURING THE START LEAVES A SESSION THAT NEVER ENDS (older than your repair)
server.rs:283 writes the answer with `?`. If the caller is gone, the function returns and the running session is dropped
without finish. The log then has session.start and session.ready but never a session.stop, `broker daemon status` counts the
session for good, `broker daemon stop` refuses, and the daemon outlives its idle limit.
Reproduce: lock audit.db after session.start, wait until the workload runs, SIGKILL `broker exec`, release the log.
Good enough when every session that started gets its end on record and is not counted any more, however its caller goes away.

HOW
1. Reproduce each first, with tests that fail on 5b294e4. If one does not reproduce, say so and do not repair it.
2. Commit locally on audit-agreement, on top of 5b294e4. Weaken no invariant, no check and no other test.
3. Run the full suite, clippy, fmt and your deliberate breaks. Say what you did not run.
4. Report the commit to the owner, who brings it to me. I test it on Linux again,
   and an AI that wrote neither side reads it.
5. Only after that test, and when the owner tells you: push the branch and open a DRAFT pull request. Its text says what was
   wrong and what is repaired, and that an AI reviews it. The owner needs no human review for this. Do not merge it yourself.
   Before the push, check that no commit, note or log in it holds a token, a private path or personal data.
```
