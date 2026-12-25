---
title: "Private fourth request for the Sandbox session: T16 to T18"
type: reference
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# Private fourth request for the Sandbox session: T16 to T18

The owner decided on 2026-12-25 that these three are repaired before the pull request. **For the owner to paste.** Private until the repair is published. **Correction:** the cause given for T17 is
wrong. One splice into the pipe is enough ([review, R2](ai-review-sandbox-fourth-repair.md)). The text stays as it was sent. The evidence is in [EXP-0082](EXP-0082-sandbox-third-repair-linux.md) and the
[AI review](ai-review-sandbox-third-repair.md).

```text
Fourth repair request from the Chronos session: T16 to T18, on top of 66b7442. Private for now: push nothing yet.
THE OWNER HAS DECIDED that all three are repaired before the pull request.

YOUR THIRD REPAIR HOLDS ON LINUX
T12: a fourth attempt now ends 0.1 to 0.2 s after its lease, 5 s before. T13: the next daemon starts at once after SIGTERM. T14: the
stranger lives. T15: 19.9 s, 42 s before. T1 to T11 still hold.
Suite: 754 passed, 4 failed, 4 ignored. The 4 failures come from my container and pass without its commit signing and not as root. clippy and
fmt are clean. For T12 I used a build that reports the missing controllers as present; the kill code was not changed.
Not run: real controllers, gVisor, KVM, cvc5, your CI.
A new AI agent that wrote neither side reviewed 66b7442. Verdict: ready with corrections. No test or invariant was weakened.
I repeated what is below myself, except where it says "read".

T16 (high, NEW in 66b7442): FINISHED IN TIME, REPORTED AS TIMED OUT
Session::spent (enforcer.rs) and Ending::look (exec/ending.rs) compare whole seconds: the start is rounded down, so wall_secs ends up to 1 s
too early for the result. The enforcing thread measures exactly.
Seen: wall_secs 3 and a command of 2.3 s that exits 0: 3 of 10 timed_out/deadline without outputs. wall_secs 1 and 0.05 s: 1 of 20.
On 0c6b0cf: none.
Good enough when an attempt whose result is ready before wall_secs is really over succeeds, whatever part of a second it started in, and one that
is still being read after that does not. A test starts late in a second. not_after is a whole second and has no such fault.

T17 (medium, older): `broker mcp connect` DOES NOT WORK THROUGH PIPES ON LINUX 6.18
An agent starts it with pipes, sends a call and waits for the answer. It gets the answer to initialize and nothing after that: 0 of 20 calls, on
0c6b0cf too. The stub also stays when the agent has gone, so the attempt runs until its deadline.
Cause, as far as I can see: std::io::copy (broker-cli/src/cmd/mcp.rs:71,75) uses splice(2) on Linux, and two splices on one socket block each
other. A small program without any broker shows the same on this kernel (6.18.44). I tried no other kernel. A stub with plain read and write
got 20 of 20.
Good enough when 20 calls, one after the other through pipes, each get their answer, and the stub ends when the agent or the relay does. The
tests give the stub a file, or a pipe nobody waits for; add one that waits. If your Linux does not show it, say so and repair it all the same.

T18 (medium, older): A STUCK TEARDOWN HOLDS UP REVOCATIONS
conclude() holds the deciding() lock until the session's cgroup is dropped, and that waits up to 2.5 s for a killed process that cannot die.
Seen (special build, a frozen process): `broker revoke` for ANOTHER attempt took 2.5 s, and that attempt ran on for 2.5 s. A start with a
fence waits too (read). Leases are not affected.
Good enough when nothing waits for a killed process while that lock is held, with a test.

ONLY WORDS TO CORRECT
- ADR-079 says to find a daemon that does not end with brokerd.pid. That file is removed before the sessions end. Name another way, or keep
  the file until the end.
- ADR-082: if the caller dies at the moment the command exits 0, the row can now say cancelled when an output is declared (6 of 8), and
  succeeded when none is.
- ADR-081: more than 2 MiB unread stops the relay in BOTH directions, so a server that does read can hang too. 6 calls of 700 KB sent at once,
  with answers as large, got no answer.
- ADR-081: "after the teardown's 2 s". With a stuck process the row came after 4.1 s and the answer after 6.6 s. Its empty cgroup stays behind.
- ADR-082's limits: `exec --plan` reads on when the daemon stops, and hashing an MCP server's program is not interrupted (both read).
- For your information: agreement_tests::unrecorded::a_revocation_refused_for_an_unreadable_file_ends_no_session fails now and then under
  heavy load, 2 of 1336 now and 6 of 1270 before.

HOW
1. Reproduce each first, with tests that fail on 66b7442. If one does not reproduce, say so.
2. Commit locally on top of 66b7442. Weaken no invariant, no check and no other test. Keep it small: nothing beyond this list.
3. Run the full suite, clippy, fmt and your deliberate breaks. Say what you did not run.
4. Report the commit to the owner, who brings it to me. I test it on Linux again, and an AI reviewer reads the change.
5. Only after that, and when the owner tells you: push the branch and open a DRAFT pull request.
```
