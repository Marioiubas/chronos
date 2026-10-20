---
title: "Scoped development backlog"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Scoped development backlog

## v0.1 closing items

Pure Java is an explicit constraint: do not reintroduce the superseded external
toolchain or a non-JDK UI library. See [ADR-0005](../05-decisions/0005-jdk-only-project.md).

- [x] Audit the foundation against [acceptance criteria](../01-project/v0.1-scope.md)
  — done 2026-10-20; see [audit journal](../07-journal/2026-10-20-v0.1-audit.md).
- [x] Java 25 pass for the audit code — `verify` passed at `6c17477` on Temurin
  25.0.4.1+1, 2026-10-20 ([verification](../01-project/verification.md)).
- [ ] Hosted CI: resolve the GitHub account's Actions spending-limit/payment block
  (owner action), then re-run Foundation CI run 5 as an independent check.
- [ ] Student explain-back: queue ordering, clock abstraction, composition, failure
  policy, plus [study plan](../03-java-oop/study-plan.md) items 7–8.
- [ ] Confirm the course's Java/dependency/AI rules before formal submission.
- [ ] Choose an original-code license before public licensing/reuse.
- [ ] Verify requested Claude model availability in the user's own environment
  (reported in session chat 2026-10-20; model identifiers are not recorded here).
- [ ] Optional: strengthen tie-order detection with a many-ties test so it does not
  depend on one heap layout ([EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md)).

These are verification, learning, or open-policy items, not missing v0.1 runtime
features. See [status](../01-project/status.md) for the current gate outcomes.

## v0.2 — proposal ready, awaiting milestone authorization

Concrete plan: [v0.2 proposal](../01-project/v0.2-proposal.md) (five nodes, immutable
messages, topology, fixed latency, observable trace, acceptance tests A1–A21).
It covers the earlier planning items:

1. `NodeId`, immutable message envelope, typed delivery observations, and topology.
2. Tick units (still dimensionless), transport API, stable node iteration.
3. Five nodes with fixed deterministic latency before seeded variability.
4. Trace schema v1 and reproducibility header; rerun is not persisted replay.
5. Missing-link drop and negative-path tests before elections.

Still open after v0.2: an RNG/stream ADR before random latency/loss, and
stopped-node behavior (planned with v0.4 faults).

## Later

Follow the [roadmap](../01-project/roadmap.md) and [Raft gates](../04-distributed-systems/raft-roadmap.md).
Do not treat future ideas as current work authorization.
