---
title: "2026-12-20 — A proposal for real-system differential verification against ComputeMesh"
type: journal
status: verified
created: 2026-12-20
updated: 2026-12-20
tags: [chronos]
---

# 2026-12-20 — A proposal for real-system differential verification against ComputeMesh

## Intent

After the review corrections to the IntelligenceOS pull request, the owner asked
for the next campaign to start real-system differential verification of
ComputeMesh: cancellation, worker-loss recovery, stale leases and artifact
publication. Chronos's predictions are to be compared with real runs, and
discrepancies turned into CodeProof regression contracts. Chronos milestones
need an ADR first, so this session drafted
[ADR-0052](../05-decisions/0052-computemesh-real-system-differential.md) and
stopped there.

## What was read

- **The repository, read-only.** `Marioiubas/computemesh` at `4108eea`
  (`v1.2.1`, the model's source), from a read-only clone. Nothing was built or
  run.
- **What the test files offer.** `tests/mesh.rs` and `tests/artifacts.rs`
  already run a real coordinator and real workers in one process, over TLS on
  `127.0.0.1`. They crash a worker with `JoinHandle::abort()`, which drops it,
  so `kill_on_drop` cleans up its children. That is why they cannot show the
  orphans that EXP-0044 and `docs/failure-semantics.md` describe.
- **Unreleased branches.** `release-1.2.2`, `release-1.2.3` and `rc/1.3`
  exist. They are not targeted.

## Decisions proposed

- **The split.** Chronos predicts and compares from files. A harness in
  ComputeMesh's tree runs the real processes.
- **What is compared.** Properties over predicted sets, not traces.
- **Real faults.** SIGKILL, SIGSTOP and SIGCONT, a half-open relay, cancel,
  and coordinator restart. Power loss and failed batches stay out of scope.
- **Triage.** Each discrepancy is classed as a model error, a harness error,
  an under-specified prediction, or a real defect.
- **Milestones.** D1–D5.

The ADR lists five questions for the owner: where the harness lives, whether
this session may build and run ComputeMesh, the target revision, who reviews
contracts, and CI artifacts.

## Verification

- `java tools/Chronos.java check-docs`: PASS (232 Markdown files, 2459 local links).
- No code changed, no test run, no real ComputeMesh run.

## Limitations and next step

The ADR is a proposal. D1 can start once it is accepted. D2 needs answers to
the first three questions.

## AI assistance

The ADR, this entry and the index updates were drafted by an AI agent from the
owner's request and a read-only inspection. They are for the owner's review.
