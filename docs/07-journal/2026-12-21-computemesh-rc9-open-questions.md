---
title: "2026-12-21 — The owner's decisions: rc.9, D-1/D-2 and the Windows failure"
type: journal
status: verified
created: 2026-12-21
updated: 2026-12-21
tags: [chronos]
---

# 2026-12-21 — The owner's decisions: rc.9, D-1/D-2 and the Windows failure

## Intent

Act on the owner's four decisions:

- reconcile D-1/D-2 against rc.9;
- keep the rc.4 pin as historical evidence and extend the campaign to rc.9;
- investigate the Windows failure independently;
- update #17's description afterwards.

## What was done

- **Found parallel work.** Other sessions had already modelled rc.4 to rc.7 on
  `proposed/computemesh-1.3.0-rc.5-differential`, with harness branches in
  ComputeMesh. Their ADR-0054 and ADR-0055 collide with this branch's accepted
  ADR-0054 and ADR-0055. Their work is recorded as *reported by previous
  agents*. Only their `cargo test --release` was run here; it passed.
- **Read rc.9.** `e4a7c96` changes only docs and comments after rc.7. D-1 and
  D-2 are resolved by reading. rc.9 documents a two-level upper bound
  ([EXP-0061](../06-experiments/EXP-0061-computemesh-rc9-reconciliation-and-windows.md),
  Part 1).
- **Collected every `windows-build` job record.** On the current test file, 3
  of 29 jobs failed, all in case 1. The record cannot tell test timing from a
  cleanup fault, so a test-only diagnostic is proposed (EXP-0061, Part 2).
- **Drafted [ADR-0059](../05-decisions/0059-computemesh-1.3.0-rc.9-campaign.md)
  (proposed).** It builds on the existing rc.7 model after verifying it, and
  adds an rc.9 pin, `s3c-restart-bound`, gap scenarios and a new harness draft
  PR.

## Not done, and why

- **No rc.9 model, harness or run.** ADR-0059 is proposed, and its questions
  are the owner's.
- **No Windows diagnostic.** It is a new cross-repository draft PR with billed
  Windows minutes, so it waits for authorization.
- **#17's description is not updated yet.** The owner asked for that after the
  questions are resolved.

## Later the same day: the Windows diagnostic

ADR-0059 was accepted, and with it the test-only diagnostic. It ran on draft
PR Marioiubas/computemesh#30 (13 Windows jobs).

- **The trials.** All 390 instrumented trials were clean: each grandchild was
  in the check's Job Object and was gone within 55 ms.
- **The original test.** It failed once in 26 runs. That failure was a
  heartbeat file left by a final write; no writer was alive.
- **Where the evidence points.** To the test's timing, not to cleanup. The
  details are in EXP-0061. The concern stays open for the owner and
  maintainer.

## AI assistance

Claude Code read the sources and job records, ran the prior stack's tests,
and drafted the notes. The design choices in ADR-0059 are proposals for the
owner.
