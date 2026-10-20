---
title: "Current session handoff"
type: reference
status: verified
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Current session handoff

## Current state (2026-10-20)

**v0.1 and v0.2 are complete**, the latter including v0.2.1 seeded jitter and loss.
Last verified revision: `f36afa4` on Eclipse Temurin 25.0.4.1+1:
- `verify` passed with 60/60 tests, the architecture check, and three demo fixtures;
- the mutation probe killed 37/37 non-equivalent mutants.

See [status](../01-project/status.md), [ADR-0006](../05-decisions/0006-virtual-network-model.md),
[ADR-0007](../05-decisions/0007-seeded-variability.md), and the
[v0.2.1 journal](../07-journal/2026-10-20-v0.2.1-seeded-variability.md).

**Standing authorization ([provenance](../01-project/provenance.md)):** progress
through roadmap milestones independently and push the work branch
`claude/blissful-gates-63nq3i`. Each milestone is verified and recorded before the
next. Not authorized: merging to `main`, force-pushing, releases, visibility changes.

**Hosted CI is unavailable** (GitHub account Actions spending-limit block).
Verify in the session.

**Cloud sessions:** the base image has only JDK 21. Fetch Temurin 25 into scratch
space from the Adoptium API (network access must allow it), verify its SHA-256,
and never commit it.

## Build and verify

```sh
java tools/Chronos.java verify
java -jar build/chronos.jar
java -jar build/chronos.jar flood seed=42 jitter=3 loss=150
java -jar build/chronos.jar ordering
```

Use a full JDK 25 or newer; the utility refuses older JDKs by design. Refer to
[setup](../01-project/setup.md) for tasks.

## Next step: v0.3 (timers and Raft elections)

Planned in the [backlog](backlog.md). Write an ADR first, covering:
- node timers with superseding names (no scheduler cancellation);
- per-node keyed random streams;
- typed node observations in the trace (schema 3);
- crash-stop of a node;
- a `runUntil(horizon)` stop rule;
- Raft roles, terms, votes, heartbeats, and invariant monitors (Raft gates R1–R3).

Recovery, log replication, and partitions are v0.4.
