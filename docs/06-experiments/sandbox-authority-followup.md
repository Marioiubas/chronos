---
title: "Private follow-up for the Sandbox session: T7 and T8"
type: reference
status: draft
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# Private follow-up for the Sandbox session: T7 and T8

**For the owner to paste, if they want T7 and T8 repaired.** It is as private as the [first report](sandbox-authority-private-report.md). The evidence is in
[EXP-0080](EXP-0080-sandbox-repair-linux.md).

```text
Your repair of T1-T6 (audit-agreement, 5b294e4) holds on Linux x86_64. T1, T2, T3, T4 and T6: 3 of 3 each,
T3 and T4 also with a really full disk. T5 is unchanged. Suite: 692 passed, 4 failed, 4 ignored; the 4 failures come from
my container (signed git commits, root) and fail on b5bd38c too. clippy and fmt are clean. Not run: KVM, cvc5, CI.

Two new findings. Both are private like T1-T6: push nothing, open nothing public.

T7: a lease is overrun while brokerd is busy or waits for its log. Older than your repair; b5bd38c does it too.
ADR-071 promises: nothing runs after lease_expires_at plus kill latency (250 ms tick, then teardown).
 a) As many attempts as there are cores have large outputs hashed at once. 4 cores, 4 x 400 MB, debug: the leased attempt
    lived 5.3 and 6.2 s too long. Release, 4 x 4000 MB: 0.9 and 1.5 s, and a revocation took 3.8 s.
    With 3 such attempts: 0.1 s.
 b) As many operator requests as cores wait for a locked audit.db: 1.8 s. With 2: 0.0 s.
    Cause of a and b: hashing (exec/ending.rs) and operator requests run on tokio's worker threads (main.rs:48),
    so the 250 ms lease tick and the revocation watch do not run.
 c) audit.db is locked right after the session.start row: 1.8 to 2.5 s.
    Cause: the session.ready row (session/launch.rs:313) is written before the loop that watches the lease starts (:344),
    and may wait 5 s.
Reproduce a: start 4 `broker exec` that each declare one output made with `truncate -s 400M`, start a fifth with a fence and a
lease of 4 s, then let all four end together. Compare the last write of the fifth with lease_expires_at.

T8 (small, new with your repair): after a revocation whose file could not be replaced, `broker doctor` says
"revocations: 0 in force" (broker-cli/src/cmd/doctor.rs:112 reads the file, not the daemon). The revocation is enforced.

Please: reproduce first with tests that fail on 5b294e4, then repair or say why it is intended. Keep the lease promise as it is
written; do not change ADR-071 to fit the behaviour. Commit locally on audit-agreement, do not push.
Report the commit, what changed, and what you did not test.
```
