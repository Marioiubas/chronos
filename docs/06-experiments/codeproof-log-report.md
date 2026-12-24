---
title: "Report to CodeProof's maintainer: the transparency log (ADR-0069)"
type: reference
status: active
created: 2026-12-24
updated: 2026-12-24
tags: [chronos]
---

# Report to CodeProof's maintainer: the transparency log (ADR-0069)

For the owner of CodeProof. **It was [posted on codeproof#63](https://github.com/Marioiubas/codeproof/pull/63#issuecomment-8028481669) on 2026-12-24**, on the owner's word. CodeProof is public, and its
`docs/SECURITY_REVIEW.md` asks for private reports of a log rewrite; the owner of both chose the pull request. There the script is described and not included, because
Chronos is private. The text starts below the line. It replaces the [first report](codeproof-log-private-report.md).

**Corrections, 2026-12-24**, from an [AI review](ai-review-codeproof-log.md). [Posted on codeproof#63](https://github.com/Marioiubas/codeproof/pull/63#issuecomment-8042770823) the same day, on the owner's word, in
slightly different words. In short:

> An AI agent that wrote neither side has reviewed this campaign. The findings stand, with three corrections:
> - **Finding 5:** the harness produced the half entry itself. It wrote half of the bytes and then killed the writer. That a real kill stops there is an assumption. But no kill is needed:
>   when the write fails partway (a file-size limit here, standing in for a full disk), the append exits 2, half an entry stays, and every later command refuses the log.
> - **Finding 4:** the threat model states this rule without an exception for gates that run at once, so I propose it as a defect or a gap in the documents, not only as a question.
> - **New, a question:** when `fsync` fails after the entry was written, the append exits 2 but the entry is in the log and `verify-log` says `VALID`. Is that intended?

---

**Two writers can damage the log without any unusual delay, and four other events damage or block it**

- **Version:** `17f32201b9972f4e4c2ec7331f5786f0f3831b12` (1.0.0-rc.5), Linux x86-64. `src/accept/translog.rs` is the same on `main` at `0c503df`.
- **Evidence:** 330 planned runs in CI, 50 smaller ones, and 1,500 trials of the unchanged program.
- **Who found it:** an AI assistant, Claude, wrote the model, the harness and this report. Nobody has reviewed them independently.

## Findings

| | What happens | Seen | In CodeProof's documents |
|---|---|---|---|
| **1** | A writer dies and leaves its lock. Two others take it over at once. Both exit 0, and the log is `INVALID` or unreadable | 17 of 1,500 trials without any delay; 30 of 40 runs with pauses | Known, as "not reproduced in 300 trials" |
| **2** | A writer dies after its entry and before the newline. `verify-log` still exits 0. The next append or gate exits 0 on the same line, and nobody can read the log | 40 of 40 | Not found |
| **3** | The clock reads earlier than at the last entry. The append exits 0, and the log is `INVALID` | 40 of 40 | Not found |
| **4** | Two gates run at once. The older layer is logged after a newer one. **The log stays valid** | 30 of 30, 10 of them without a delay | "A layer's serial must not fall below the highest the log has recorded" |
| **5** | A writer dies halfway through its entry. Every later command refuses the log, and I found no command that repairs it | 20 of 20 | Not found |

- **1 is the important one.** `verify-log` notices the damage, but only afterwards: both commands had reported success. A log that is `INVALID` stops every later append and
  every gate that uses it. In the same way a record was accepted that relies on a key the other writer had just revoked.
- **In the other 10 paused runs of 1** both writers held the lock at once too, but the log stayed valid.
- **2 includes a gate.** It exits 0, and its decision is no entry of the log.
- **4 leaves no trace** but the order of the two entries. No gate broke the rule it had checked: the log had no newer layer when the gate read it.
- **Not a finding:** an empty or unreadable lock file stops every writer until somebody removes it. `docs/OPERATIONS.md` says so.

**Severity is for you to decide.** By your list I would call 1 and 2 medium: a log that is rewritten or refused, and no wrong PASS. Your roadmap wants every medium finding
fixed or documented before 1.0.

## Causes and possible fixes

| | Cause in the source | A possible fix |
|---|---|---|
| 1 | `Lock::acquire` reads the lock again and then removes it. Another writer can replace it in between | A lock of the operating system on an open file, which ends with its process |
| 2 | `append` writes the entry and the newline in two calls, and `read` accepts a last line without a newline | One write, and a refusal if the file does not end with a newline |
| 3 | `append` does not compare its time with the last entry's. `verify_entries` does | Compare first, and refuse before writing |
| 4 | `gate` reads the serials before it has the lock. `append` checks revoked keys again under the lock, but not serials | Check the serials there too |
| 5 | Nothing removes an incomplete last line | A repair command, or a paragraph on how to do it by hand |

These are suggestions. Chronos changes nothing in CodeProof's `src/`.

## Reproduce

Finding 1, with the program as it is. The script needs only `bash`:

```sh
takeover-trials.sh PATH/TO/codeproof 1000 together    # the writer is dead, then two appends start
takeover-trials.sh PATH/TO/codeproof 500 waiting      # two appends wait, then the writer is killed
```

All five, with the harness of [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63), which needs `gcc` and `strace`:

```sh
tests/chronos-log/build.sh BUILD
tests/chronos-log/harness.py BUILD OUT --untried tests/chronos-log/scenarios/NAME.json
```

`NAME` is `two-takeovers`, `killed-before-newline` or `gate-joins-line`, `clock-back`, `floors-two-gates`, `half-entry`.

## Questions

1. Which of the five are defects, and which are intended?
2. Is 1 more serious to you now that it needs no delay?
3. Should an append with an earlier clock be refused?
4. May regression tests for the ones you call defects be proposed as a draft pull request? They would fail until a fix exists.
5. Who can review the model and the harness, and has written neither?
