---
title: "Eighth request for the Sandbox session: T19 to T21, and what the seventh asked for"
type: reference
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# Eighth request for the Sandbox session: T19 to T21, and what the seventh asked for

**For the owner to paste. It replaces the [seventh request](sandbox-authority-seventh-request.md), which need not be pasted any more.** The evidence is in [EXP-0085](EXP-0085-sandbox-merged-model.md).

```text
Eighth request from the Chronos session. It includes the seventh, in case you did not get that one. Start from main at 4ede5de.
The owner decided on 2026-12-25 that T19 to T21 are repaired first, before the Chronos test harness comes to Sandbox.

PRIVATE FOR NOW: part A names faults that are in the public main and that nobody outside knows. Work on a local branch. Do not push it, and
do not name them in a public place, until the owner says so. When you are done, give the owner the last commit; the Chronos session tests it.

A. THREE NEW FAULTS IN 4ede5de, all seen on the real program on Linux, with delays that a tool placed. How often they happen by themselves is
   not known.

T19. The MCP server of a refused attempt works on.
   session/launch.rs, the branch for a failed session.ready row: it disarms the watch and kills the attempt, but nothing says that this was not
   a normal end. mcp/mod.rs then finds session.over() empty, starts the server, and leaves it the 20 s of a normal end. ADR-080 keeps those
   for a normal end only.
   To see it: lock the audit log (BEGIN IMMEDIATE) from just after session.start for 7 s. The agent must send tools/call WITHOUT initialize
   first; with initialize first the server starts but gets no call. The caller gets refused/launch_refused, and the server's last write came
   17 to 18.5 s later (four runs).
   Idea, not tried: mark the session as ended early in that branch.

T20. A revocation that is on record ends nothing until its state file is replaced.
   revocation.rs, revoke(): row, then store(), then note(). delegation.rs has the same order (read, not tried). ADR-078 says that ending never
   waits for a state file and that a revocation counts once its row is written.
   To see it: strace -P on session-revocations.json and session-revocations.json.tmp, with delay_enter on rename. With 2, 4 and 6 s, the agent
   and its MCP server went on for just as long. On a disk that was only busy there was no delay.
   Second effect: the note does not carry not_after. `broker revoke --ttl 2` with 6 s of delay, and an attempt requested 3.5 s after the row:
   it is admitted, and then stopped as revoked by a revocation that had run out before it was requested (two runs; without the delay it succeeds).
   Idea, not tried: note right after the row. Your comment "Last: who watches from now on reads it from there" gives the reason for today's
   order, so whoever starts to watch between the note and the file must still see it, and admission must refuse it from then on too.

T21. approval.granted is on record for a grant that failed.
   approvals.rs, grant_json: it writes the row and then grant_until() finds that the session is not registered yet, because launch.rs registers
   it after the session.ready row. The command exits 1 with "the session of apr-... is no longer running", the approval stays pending, and the
   row stays. ADR-063 says that a grant on record takes effect.
   To see it: hold the launching thread between the session.ready row and approvals.register (a debugger, 6 s, one run), let the agent ask for
   an approval over MCP, and approve it.
   Idea, not tried: ask before the row whether the session is registered.

For each: say if you see it differently, a test that fails without the repair, and the decision record changed where it promised more.

B. SMALL THINGS FROM THE SEVENTH REQUEST, about a207ee2 (the same tree)

1. ADR-079, dirs.rs, the header of m17_ending.rs: "for as long as the daemon" is too strong.
   - brokerd.pid is written only when the daemon starts to serve. One that hangs before that, for example because the audit log is locked,
     holds brokerd.lock without a file (seen, 5 s). Writing the file as soon as the lock is held would repair it (not tried); else say it.
   - It is also left behind after SIGINT, SIGHUP, SIGQUIT and a panic, not only after a crash or SIGKILL.
   - The daemon waits for the threads of its runtime, not for plain ones such as brokerd-ctl. Seen only with a frozen thread.
2. A session that is given up after 10 s never gets its session.stop row, not even when its process goes later and the daemon exits 0. Seen for
   `broker run` and `broker exec`; the next daemon does not write it either. ADR-079 says "Unless it ends after all, ... the last sessions have
   no stop row", which reads as if they had one then. Write the row when the process has gone after all, or name it as a limit. If you write
   one, it must not say more than is known. Tell me which; the Chronos model promises the same.
3. When an m17_ending test fails, its stand-in process stays for up to 2 minutes, because the home directory is gone before it looks for `over`.
4. The macOS `log stream` processes that a killed brokerd leaves behind, if the repair is small.

Then as before: suite, clippy, fmt, deliberate breaks. Report what ran, what failed and what you did not try. Nobody merges or publishes without
the owner.
```
