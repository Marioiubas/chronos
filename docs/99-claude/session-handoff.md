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

v0.1 is audited. Every acceptance criterion has implementation and test coverage.
The audit fixed one scheduler defect and one test gap in commit `5d7a3d2` (15 registered
cases). See [audit journal](../07-journal/2026-10-20-v0.1-audit.md) and
[EXP-0004](../06-experiments/EXP-0004-foundation-audit-mutation-probe.md). There is
still no node, network, Raft, desktop UI, persistence, or replay implementation.

**v0.1 is complete.** The Java 25 gate passed on 2026-10-20 at `6c17477` (Temurin
25.0.4.1+1, unmodified `verify` and `java -jar`), after the audit first recorded it
as blocked. See [verification](../01-project/verification.md). The audit branch
`claude/blissful-gates-63nq3i` is pushed; `main` is unchanged at `256022f`. Merging
is the user's decision.

**Hosted CI is currently unavailable:** GitHub refused to start run 5 because of an
account Actions spending-limit/payment block (billed $0). Do not re-run it
repeatedly. Verify in the session instead.

**Cloud sessions:** the base image has only JDK 21. A JDK 25 can be fetched only
when the environment's network access allows the Adoptium API and GitHub release
downloads. Put it in scratch space, verify the vendor SHA-256, and never commit it.
A local session with an installed JDK 25 avoids this.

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

1. The user reviews the [v0.2 proposal](../01-project/v0.2-proposal.md) and answers
   its decision table. Do **not** implement v0.2 before explicit authorization.
2. The student works through the explain-back items in the [study plan](../03-java-oop/study-plan.md).

Course policy, student understanding, and an original-code license remain open
owner/course matters. Use the [initialization prompt](initialization-prompt.md) for
new sessions.
