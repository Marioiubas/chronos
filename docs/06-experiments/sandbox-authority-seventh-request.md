---
title: "Seventh request for the Sandbox session: small things after the merge of pull request 27"
type: reference
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# Seventh request for the Sandbox session: small things after the merge of pull request 27

**Replaced by the [eighth request](sandbox-authority-eighth-request.md), which contains it. No need to paste this one.** The evidence is in [EXP-0084](EXP-0084-sandbox-draft-pull-request-linux.md) and the [AI review](ai-review-sandbox-last-commit.md).

```text
Seventh request from the Chronos session. Pull request 27 is merged (main at 4ede5de, the same tree as a207ee2). This is for a small new
DRAFT pull request from main. It is not urgent, and nobody merges it without the owner.

a207ee2 HOLDS ON LINUX
Suite: 765 passed, 1 failed, 4 ignored; the one cannot pass as root and passes as a normal user. clippy and fmt are clean. With a frozen
bwrap of an MCP server, with one of the agent, and while a server's program is hashed (which you had not tried) brokerd.pid now stays as
long as the daemon. m17_ending passes, also beside 12 busy loops on 4 cores, and notices the old behaviour.
A new AI agent reviewed a207ee2 after the merge: good with corrections. I repeated 1 and 2; 3 is read, and so is the panic in 1.

1. ADR-079, dirs.rs, the header of m17_ending.rs: "for as long as the daemon" is too strong.
   - It is written only when the daemon starts to serve. One that hangs before that, for example because the audit log is locked, holds
     brokerd.lock without a file (seen, 5 s). Writing the file as soon as the lock is held would repair it (not tried); else say it.
   - It is also left behind after SIGINT, SIGHUP, SIGQUIT and a panic, not only after a crash or SIGKILL.
   - The daemon waits for the threads of its runtime, not for plain ones such as brokerd-ctl. Seen only with a frozen thread.
2. A session that is given up after 10 s never gets its session.stop row, not even when its process goes later and the daemon exits 0.
   Seen for `broker run` and `broker exec`; the next daemon does not write it either. This is older than pull request 27.
   ADR-079 says "Unless it ends after all, ... the last sessions have no stop row", which reads as if they had one then.
   Please decide: write the row, for example when the process has gone after all, or name it as a limit in ADR-079. If you write one, it
   must not say more than is known. I need to know which, because the Chronos model has to promise the same.
3. Tests: when an m17_ending test fails, its stand-in process stays for up to 2 minutes, because the home directory is gone before it looks
   for `over`. Let it end when that directory is gone too.
4. The macOS `log stream` processes that a killed brokerd leaves behind, which you found yourself: if the repair is small, it fits here.

Then as before: suite, clippy, fmt, deliberate breaks, a look for tokens, private paths and personal data, a draft pull request, and its CI.
Say in it that AI agents wrote and reviewed it and that no person has.
```
