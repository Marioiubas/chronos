---
title: "Private third request for the Sandbox session: T12 to T15"
type: reference
status: verified
created: 2026-12-25
updated: 2026-12-25
tags: [chronos]
---

# Private third request for the Sandbox session: T12 to T15

The owner decided on 2026-12-25 that these four are repaired before the pull request. **For the owner to paste.** Private until the repair is published. The evidence is in
[EXP-0081](EXP-0081-sandbox-second-repair-linux.md) and the [AI review](ai-review-sandbox-second-repair.md).

```text
Third repair request from the Chronos session: T12 to T15, on top of 0c6b0cf. Private for now: push nothing yet.
THE OWNER HAS DECIDED that all four are repaired before the pull request.

YOUR SECOND REPAIR HOLDS ON LINUX
T1 to T11: every old reproduction now ends as it should. The leased attempt stopped at most 0.2 s after its lease in every
T7 trial; 5b294e4 was 1.5 to 9.5 s late on the same day. The tests you asked for pass: agreement_tests 34, m17_over 7,
m15_leases 3, m16_agreement 3, m3_mcp 2.
Suite: 734 passed, 4 failed, 4 ignored. The 4 failures come from my container and pass without its commit signing and not as
root. clippy and fmt are clean. Not run: KVM, cvc5, real cgroup delegation, your CI.
An AI agent that wrote neither side reviewed 0c6b0cf. Verdict: ready with corrections. No test or invariant was weakened.
I repeated what is below myself, except where it says "read".

T12 (high, Linux only): THE ENFORCING THREAD WAITS
SessionCgroup::kill (launcher/src/cgroup/linux.rs:210) sleeps until the cgroup is empty, at most 2 s. The enforcer calls it for
one session after another. A process that is killed inside an fsync, or while its disk does not answer, cannot die at once.
Meanwhile no other lease or revocation is enforced.
Seen: three attempts with an aggregate limit are killed during an fsync of about 160 MB of scattered pages each; a fourth
attempt overran its lease by 5.0 and 5.1 s. Without aggregate limits: 0.0 s. Main (bcc877a): 9.5 s, so it is not new.
My container has no memory, pids or cpu controllers, so I used a build that reports them as present; the kill code was not changed.
Good enough when:
- The enforcing thread sends the signals and writes cgroup.kill, and waits for nothing. Whoever tears the session down waits.
- No lock that the enforcing thread needs is held during such a wait. let_go() (enforcer.rs) kills while it holds the session's
  process lock (read, not run).
- A test with a session whose kill is slow, beside one with a lease. The on_time tests have no cgroup and cannot see this.
- The microVM and gVisor prototypes wait there too (read). Repair them or write it down.

T13 (medium): ONE SPARSE OUTPUT CAN LOCK THE HOST
An attempt runs `truncate -s 8T out` and declares it as an output. That needs no disk space, and hashing takes hours. A revocation
does not end the hashing, and `daemon stop` refuses. After SIGTERM the daemon keeps brokerd.lock, so every new start fails after 15 s
(error/broker_unavailable) until somebody sends SIGKILL. On main the next attempt succeeded after 0.4 s, beside the old daemon.
ADR-079 says "Run the command again", which does not help here.
Good enough when hashing stops soon after the attempt has lost its authority (revoked, lease over, superseded, past its deadline) or the
daemon is stopping, and the result does not say succeeded. The next attempt then does not wait for it either. An attempt with no
lease and no deadline may still hash for long: write that down, or limit the size.

T14 (medium, rare, older): THE KILL AFTER THE END CAN HIT A STRANGER
When an attempt has ended and its process is reaped, conclude() and finish() send SIGKILL to the old process group again
(exec/ending.rs:58, session/running.rs:195), and kill_all_sessions does it every 50 ms on SIGTERM. If another program of the same user has
that number by then, it dies. I forced the number and a stranger's process was killed, on main too.
ADR-078 decision 6 is true for the enforcing thread only.
Good enough when nothing is sent to a process number after its process was reaped. What is left of a session must still be
found and killed (ADR-049, macOS).

T15 (low, older): THE 20 s AFTER A NORMAL END ARE NOT ALWAYS KEPT
If the MCP server does not read its input, the relay waits in send(...) (mcp/mod.rs) and the drain timer never starts. A second call with
300 KB of arguments to a busy server: the first call worked on for 42.3 s.
Good enough when the window ends after 20 s whatever the server does.

ONLY WORDS TO CORRECT
- ADR-078 decision 7: with a locked log and about 600 refused connections at once, daemon.status took 8 to 9 s, because
  block_in_place can use at most 512 threads. With 450 it took 0.01 s. Leases still ended on time. Name the limit.
- ADR-077 says "up to its 5 s limit". `broker revoke` took 7.2 and 9.5 s in those runs.
- The list of revocations and fences in memory (revocation/watch.rs) grows with every fenced start while any session stays open (read).
  Write it down.
- m17_over.rs:307 checks that hashing was still going on in debug builds only, so a release build can pass without showing anything (read).

HOW
1. Reproduce each first, with tests that fail on 0c6b0cf. If one does not reproduce, say so and do not repair it.
2. Commit locally on top of 0c6b0cf. Weaken no invariant, no check and no other test.
3. Run the full suite, clippy, fmt and your deliberate breaks. Say what you did not run.
4. Report the commit to the owner, who brings it to me. I test it on Linux again, and the AI reviewer reads the change.
5. Only after that, and when the owner tells you: push the branch and open a DRAFT pull request, as in the second request.
```
