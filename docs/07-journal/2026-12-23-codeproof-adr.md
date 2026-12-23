---
title: "2026-12-23 — Phase 3: the CodeProof ADR"
type: journal
status: open
created: 2026-12-23
updated: 2026-12-23
tags: [chronos]
---

# 2026-12-23 — Phase 3: the CodeProof ADR

- **Closed.** computemesh#42, on the owner's word and without merging. ComputeMesh's `main` has the fix and its own tests.
- **Drafted.** [ADR-0069](../05-decisions/0069-codeproof-log-campaign.md), proposed: a campaign on CodeProof's
  transparency log. Nothing is built.
- **Read.** CodeProof `main` at `17f3220` (1.0.0-rc.5, not tagged): the log's code in full, its callers and its documents.
- **Tried by hand** (Linux x86_64, a release build of that commit, scratch files only). An append with the clock set
  back leaves a log that no longer verifies. A writer killed before the newline lets the next append spoil the
  file. Two takeovers of one dead lock, one of them delayed, fork the log. Each gave the same result 5 times out of 5. No gate passed because
  of it. These are trials, not campaign evidence.
- **One trial was wrong at first.** The delay held the writer at the wrong `write`, because the takeover message
  is a write too, and the log stayed valid in 5 of 5. Aimed at the log file itself, it forked. A harness must check
  that a fault struck the step it names.
- **Not done.** Nothing was sent to CodeProof. The owner decides how the findings reach its maintainer.
- **To explain.** Why "read the lock, see that its owner is dead, remove it" can remove somebody else's lock.
