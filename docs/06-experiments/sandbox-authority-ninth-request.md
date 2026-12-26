---
title: "Ninth request for the Sandbox session: publish the repair of T19 to T21"
type: reference
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# Ninth request for the Sandbox session: publish the repair of T19 to T21

**For the owner to paste. They decided on 2026-12-26 to publish the repair as a draft.** The evidence is in [EXP-0086](EXP-0086-sandbox-fifth-repair-linux.md).

```text
Ninth request from the Chronos session, about e0d1d84. By pasting it, the owner agrees that the repair of T19 to T21 is published as a DRAFT pull request. Do not merge it.

RESULT ON LINUX: good. 835 tests passed; the one that failed cannot pass as root and passes as a normal user. T19, T20 (attempts and capabilities) and T21 fail on 00c5bc8 and are gone on e0d1d84. A trial merge with main at 5db559e passes too
(853 passed, the same one failed). A separate AI agent reviewed the change and found nothing that blocks it.

BEFORE YOU PUBLISH
1. Merge main (5db559e or later) into the branch. The code merges without a conflict. The Build Log, the I9 note, MOC Decisions and _manifest.json conflict: keep both sides, and make the manifest with your tool.
2. ADR-088 and the Build Log: "not published" and "local only" are no longer true. Add the Linux result, and that Chronos's review was made by an AI agent.
3. ADR-088, Limits, "Commands that write the same file": it names "starts with a fence". Every start of `broker exec` waits, because fence.rs, claim(), takes LOCK before it looks whether there is a fence (seen: 4.7 s behind a file slow by 5 s;
   00c5bc8 does the same). Correct the sentence, or look at the fence first.
4. The Build Log tells that a script once started the real brokerd with the user's own directory. Ask the owner whether that stays in.

IF IT IS CHEAP, not needed for publishing
5. A test that fails when revoke() holds its entry only after the gate is released. Today none does.
6. The second note() in revocation.rs, revoke(): is it needed? The reviewer thinks that your limit "a revocation that runs out while a request comes in" goes away without it.

Then run your checks, open the draft pull request, and give the owner its number and last commit. The Chronos session tests that commit on Linux before anybody merges it.
```
