---
title: "Report to Sandbox's maintainer: the campaign (ADR-0070)"
type: reference
status: active
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# Report to Sandbox's maintainer: the campaign (ADR-0070)

For the owner of Sandbox. The text below the line is also in the description of [Sandbox pull request 34](https://github.com/Marioiubas/sandbox/pull/34), shortened. **The suggested test is in Sandbox since 2026-12-26:** [pull request 39](https://github.com/Marioiubas/sandbox/pull/39) and then 34 were merged on the owner's word. All the faults it names are repaired and public. The first report was [private](sandbox-authority-private-report.md).

---

**Nothing to repair at `169912a`. One test is worth adding.**

- **What was done:** Chronos predicted 132 results for 46 situations that nobody had tried, and then the real daemon ran each ten times, at three commits. All 1,320 runs agree.
- **Who checked it:** an AI agent that wrote neither side read the raw logs itself and found no wrong result. No person has.

## What was found

| | What happened | At | Repaired by |
|---|---|---|---|
| `SB-1` | A capability was revoked and `capabilities.json` could not be written. The attempt under it still succeeded | `b5bd38c` | ADR-076 |
| `SB-2` | A capability was revoked while an attempt's outputs were read. It still succeeded, with no fault at all | `b5bd38c` | ADR-076 |
| `SB-3` | An attempt was revoked and `session-revocations.json` was slow. Its outputs were read on for as long | `4ede5de` | ADR-088 |

These are not new causes. They are T1, T6 and T20 in places where no trial had looked.

**T5 still shows at `169912a`,** as the owner decided: work can be stopped by a revocation that is not on record.

## Is there a test in Sandbox for each?

| | Found at `169912a` |
|---|---|
| `SB-1` | Yes: `a_capability_revocation_on_record_holds_though_its_file_was_not_written` |
| `SB-2` | Nearly. `a_revocation_ends_the_reading_of_outputs` revokes an attempt, and no test does the same with a capability |
| `SB-3` | **No.** `a_revocation_on_record_ends_its_attempt_before_its_file_is_there` looks at a running command, not at the reading of outputs |

**Suggestion:** in `server/agreement_tests/unread.rs`, revoke once by attempt and once by capability while the output is read, and look from the hook `BEFORE_FILE` that the reading has ended. That covers `SB-2` and `SB-3`. Chronos proposes no patch in the same change as a finding.

## What this does not show

- **It is no proof.** Steps that nearly coincide, clocks that move, lost answers, approvals, two hosts and macOS were not tried.
- **Ten repeats gave the same results,** so there are 132 kinds of evidence, not 1,320.
- **`main` has moved on** since `169912a`, also in how sessions hear of a revocation. It has no model yet.

## Questions

1. Is T5 still what you want?
2. Shall the suggested test be proposed as a draft pull request?
3. Shall Chronos model the newest `main`?
