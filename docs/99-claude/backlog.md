---
title: "Scoped development backlog"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Scoped development backlog

## v0.1 review queue

Pure Java is now an explicit constraint: do not reintroduce the superseded
external toolchain or a non-JDK UI library. See
[ADR-0005](../05-decisions/0005-jdk-only-project.md).

- Audit the foundation against [acceptance criteria](../01-project/v0.1-scope.md).
- Confirm the course's Java/dependency/AI rules before formal submission.
- Student explain-back: queue ordering, clock abstraction, composition, failure policy.
- Choose an original-code license before public licensing/reuse.
- Verify requested Claude model availability in the user's own environment.

These are review/learning/open-policy items, not unimplemented v0.1 runtime features.
See [status](../01-project/status.md) for the current technical gate outcomes.

## v0.2 planning only — await milestone authorization

1. Define `NodeId`, immutable message envelope, typed delivery observations, and topology.
2. Choose tick units, transport API, stable node iteration, and stopped-node behavior.
3. Implement five nodes with fixed deterministic latency before seeded variability.
4. Record an RNG/stream design decision before random latency/loss.
5. Define trace schema and reproducibility metadata; distinguish rerun from persisted replay.
6. Add transport/partition negative-path tests before beginning elections.

## Later

Follow the [roadmap](../01-project/roadmap.md) and [Raft gates](../04-distributed-systems/raft-roadmap.md).
Do not treat future ideas as current work authorization.
