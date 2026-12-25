---
title: "Private fifth request for the Sandbox session: last corrections and the draft pull request"
type: reference
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# Private fifth request for the Sandbox session: last corrections and the draft pull request

**For the owner to paste.** The owner decided on 2026-12-25 to publish: the last part opens a public draft pull request. The evidence is in [EXP-0083](EXP-0083-sandbox-fourth-repair-linux.md) and the
[AI review](ai-review-sandbox-fourth-repair.md).

```text
Fifth and last request from the Chronos session, on top of f70807d: small corrections, then the DRAFT pull request.
The owner has decided that you may push this branch and open that draft after the corrections. Nobody merges it without the owner.

YOUR FOURTH REPAIR HOLDS ON LINUX
T16: 0 of 42 timed out (15 of 42 on 66b7442). T17: 20 of 20 answers (0 of 20). T18: a revocation takes 0.01 s and a start with a fence
0.13 s (2.5 and 2.6 s). T1 to T15 still hold.
Suite: 763 passed, 1 failed, 4 ignored; the one cannot pass as root and passes as a normal user. clippy and fmt are clean.
Your new tests fail on the old source, the one for T17 by hanging. For T12 and T18 I used a build that reports the missing cgroup controllers
as present. Not run: real controllers, gVisor, KVM, cvc5, your CI.
A new AI agent that wrote neither side reviewed f70807d. Verdict: ready with corrections. No test or invariant was weakened.
I repeated all of the following myself, except where it says "read".

PART 1: CORRECT THESE, IN ONE SMALL COMMIT
1. brokerd.pid (server.rs:103, ADR-079). end_sessions gives up after 10 s if a session is not being concluded yet. The file is then removed
   while the daemon stays and blocks the next one. Seen with a frozen bwrap child: file gone after 10.0 s, daemon still there after 32 s.
   Remove the file only when no session is left. If you see a reason against that, correct ADR-079 instead.
2. The cause of T17 (mcp.rs:39, ADR-030, MCP Guard, m17_over.rs:288). I told you the wrong one. It does not take two splices on one socket: one
   from the socket into the stdout pipe is enough (0 of 20), and the other direction alone is harmless (20 of 20). Probably the splice holds
   the pipe while it waits for the socket (not checked in the kernel). Your repair is right.
3. The T17 test hangs when the fault is there: no result in 400 s, because its alarm cannot reach the agent. Give it a limit from outside the
   session, so that it fails.
4. whole_time::an_attempt_that_starts_late_in_a_second_has_all_of_its_time fails on a very busy machine: 3 of 3 beside 12 busy loops on
   4 cores, "this machine is too slow for the test". Allow more tries, or make the start late in another way. Do not let it pass without
   having shown anything, unless it says so clearly.
5. ADR-082, three sentences:
   - The first wait for killed processes, up to 2 s, comes before the outputs are read and counts against wall_secs.
   - `exec --plan` does not keep a stopping daemon: it was gone after 1.6 s and the caller got broker_unavailable.
   - wall_secs does not count time while the machine sleeps (read).
Then run the full suite, clippy, fmt and your deliberate breaks for what you changed.

PART 2: THE DRAFT PULL REQUEST
6. Before you push, look through all commits, their messages, notes and logs. None may hold a token, a private path, personal data or
   anything copied from the private Chronos repository beyond what your ADRs already say. I searched the changes up to f70807d for tokens, home
   directories and mail addresses and found none. I have not seen your commit messages.
7. Fetch main. If it has moved, merge it in and run the suite again.
8. Push the branch and open a DRAFT pull request. Its text says, in plain words:
   - what was wrong and what is repaired (T1 to T18), and which limits are left;
   - what was run on macOS and on Linux, and what was not run;
   - that AI agents wrote and reviewed it and that no person has reviewed it yet. Do not call it approved.
9. Watch its CI. Repair what fails because of this change, and say so if something fails for another reason. Skip and weaken no test.
10. Do not mark it ready, do not merge, do not release. Report the number of the pull request and its last commit to the owner. I test that
    commit on Linux, and an AI reviewer reads what changed since f70807d.
```
