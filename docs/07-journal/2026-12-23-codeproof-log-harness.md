---
title: "2026-12-23 — A harness for CodeProof's log"
type: journal
status: verified
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# 2026-12-23 — A harness for CodeProof's log

The owner dropped the private report and asked for L2 of [ADR-0069](../05-decisions/0069-codeproof-log-campaign.md) as a public draft pull request.

- **Built.** [codeproof#63](https://github.com/Marioiubas/codeproof/pull/63) kills and pauses real CodeProof processes at named steps ([EXP-0076](../06-experiments/EXP-0076-codeproof-log-harness.md)).
- **Changed the plan.** `strace` was to place the faults. It counts calls, and a waiting writer makes a number of them that nobody knows beforehand. A
  small library places them now, and `strace` checks that it did.
- **Reproduced.** T1 to T5 and two controls, three times each in Linux CI. No verdict differs from its prediction.
- **Broke it on purpose.** Faults that strike in the wrong place, and records changed afterwards. All were noticed.
- **Found two mistakes of my own.** One fault could not strike when there was no log yet, and the library crashed CodeProof on one call.
- **Not done.** The 23 untried scenarios, the campaign file, an independent review.
- **To explain.** Why a tool that injects a fault must not be the only one to say where it struck.

AI assistance: Claude wrote the harness, the records and this page.
