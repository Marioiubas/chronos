---
title: "Current session handoff"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Current session handoff

## Current state (2026-10-20)

v0.1 is audited. Every acceptance criterion has implementation and test coverage.
The audit fixed one scheduler defect and one test gap in commit `5d7a3d2` (15 registered
cases). See [audit journal](../07-journal/2026-10-20-v0.1-audit.md) and
[EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md). There is
still no node, network, Raft, desktop UI, persistence, or replay implementation.

**Open gate:** `5d7a3d2` has **not** been compiled or run on JDK 25. The audit
container had only OpenJDK 21 and could not download a JDK. JDK 21 diagnostic runs
passed and are labeled as such in [verification](../01-project/verification.md).
The audit commits are **local only**: the user has not authorized a push. Hosted
Foundation CI (Temurin 25) runs automatically on the next push to any branch.

Read [status](../01-project/status.md), [ADR-0005](../05-decisions/0005-jdk-only-project.md),
and the [engine contract](../02-architecture/deterministic-engine.md) before changing code.

## Build and verify

```sh
java tools/Chronos.java verify
java -jar build/chronos.jar
```

Use a full JDK 25 or newer from the repository root. The utility refuses older JDKs
by design; do not weaken that guard to make a run pass. If only an older JDK exists,
a scratch copy with the guard/`--release` lowered is a **diagnostic**, never the
acceptance gate. Refer to [setup](../01-project/setup.md) for individual tasks.

Repository: [Marioiubas/chronos](https://github.com/Marioiubas/chronos), confirmed
private 2026-10-20, default branch `main` at `256022f`. Preserve visibility and user
changes; push only on explicit user instruction.

## Next step

1. Obtain a Java 25 pass for the audit revision (authorized push → CI, or a local JDK 25).
2. The user reviews the [v0.2 proposal](../01-project/v0.2-proposal.md) and answers
   its decision table. Do **not** implement v0.2 before explicit authorization.

Course policy, student understanding, and an original-code license remain open
owner/course matters. Use the [initialization prompt](initialization-prompt.md) for
new sessions.
