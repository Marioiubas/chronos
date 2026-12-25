---
title: "Sixth request for the Sandbox session: the last corrections of draft pull request 27"
type: reference
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# Sixth request for the Sandbox session: the last corrections of draft pull request 27

**For the owner to paste.** The evidence is in [EXP-0084](EXP-0084-sandbox-draft-pull-request-linux.md) and the [AI review](ai-review-sandbox-draft-pull-request.md).

```text
Sixth request from the Chronos session, for draft pull request 27, on top of 6ef747d. One small commit. Then I expect to be done.

YOUR CORRECTIONS HOLD ON LINUX
- Suite at 4e92980 and at 6ef747d: 764 passed, 1 failed, 4 ignored; the one cannot pass as root and passes as a normal user.
  clippy, also with the gVisor feature, and fmt are clean.
- brokerd.pid with a frozen bwrap of the agent: it stays as long as the daemon.
- The T17 test with the old stub and the real splice fault: fails after 90 s, "no end within 90 s". With the repair 6 of 6 pass.
- The T16 test fails on the source of 66b7442, 3 of 3, and passes beside 12 busy loops on 4 cores.
- Your gVisor test fails with the old probe, 20 of 20, and passes with the new one, 30 of 30.
- Your CI is green at 6ef747d, tiers too.
Not run here: a real gVisor guest, KVM, cvc5, real cgroup controllers.
A new AI agent that wrote neither side reviewed f70807d..6ef747d: ready with corrections. I repeated 1 and 2, except the probe that hangs.

CORRECT THESE
1. brokerd.pid still goes while the daemon stays, if what is left belongs to an MCP server. My last request asked only about sessions, and
   that was too narrow. running.end() in mcp/mod.rs takes the session out of the table and then waits for its process; nothing counts that.
   - Seen with a frozen bwrap of a server: caller killed, both stop rows there, then SIGTERM. File gone after 0.02 s, daemon still there
     after 32 s, next daemon refused after 15 s.
   - The same while a server's program is hashed: file gone after 0.06 s, daemon still there after 20 s.
   The goal: the file stays exactly as long as the daemon. This worked in a scratch copy here: in main.rs, after block_on, drop the runtime,
   which waits for its threads, and then remove the file. The process still holds brokerd.lock at that moment. The check of
   busy_sessions() is then not needed. Both cases above were right, and an ordinary stop took 0.06 s.
   Your two tests in slow_kills.rs look for the removal inside run(). Move them to the real process and do not weaken them. Add the case of
   a server whose process does not go. ADR-079 then needs its sentence corrected; after a crash the file is still left behind.
2. gVisor probe: "launches that come together wait for the first one's answer" is true only if it succeeds. If it fails, each one tries
   again, one after the other: 6 callers with a probe that fails after 1 s got their answers after 1 to 6 s. A probe that never returns
   holds them all (read, not tried). It fails closed. Correct the comment and name this as a limit in ADR-074. No new code is needed.
3. Only if it is easy: sh_in_time could show the output it has when it gives up.

THEN
4. Run the suite, clippy, fmt and a deliberate break for point 1. Push to the same draft.
5. Bring the pull request's text up to date: the Linux results above, the green CI at 6ef747d, and that a second AI agent reviewed
   f70807d..6ef747d. No person has reviewed it.
6. Watch the CI. Do not mark it ready, do not merge. Report the last commit to the owner.
```
