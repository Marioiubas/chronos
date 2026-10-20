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

**v0.1 is complete; v0.2 (virtual network) is implemented and verified** on Eclipse
Temurin 25.0.4.1+1 at clean code commit `c92e786`:
- `verify` passed with 42/42 tests, the architecture check, and both demo fixtures;
- the flood trace equals a hand prediction recorded before the first run;
- the mutation probe killed 25/25 mutants.

See [status](../01-project/status.md), [ADR-0006](../05-decisions/0006-virtual-network-model.md),
the [v0.2 journal](../07-journal/2026-10-20-v0.2-network.md),
[EXP-0005](../06-experiments/EXP-0005-five-node-flood-trace.md), and
[EXP-0006](../06-experiments/EXP-0006-network-mutation-probe.md).

**Not implemented:** timers, crashes, loss, random latency, Raft, Swing/AWT UI,
persistence, and replay.

**Git:** `origin/claude/blissful-gates-63nq3i` is at `6c17477`. Commits after it
(`bec22bf`, `3dc5aed`, `c92e786`, and the vault commit) are local until the user
says "push". `main` is unchanged at `256022f`; merging is the user's decision.

**Hosted CI is unavailable:** GitHub refused to start run 5 (account Actions
spending-limit/payment block, billed $0). Verify in the session instead.

**Cloud sessions:** the base image has only JDK 21. JDK 25 can be fetched when the
environment's network access allows the Adoptium API and GitHub release downloads.
Put it in scratch space, verify the vendor SHA-256, and never commit it. A local
session with an installed JDK 25 avoids this.

## Build and verify

```sh
java tools/Chronos.java verify
java -jar build/chronos.jar
java -jar build/chronos.jar ordering
```

Use a full JDK 25 or newer from the repository root. The utility refuses older JDKs
by design; do not weaken that guard. Refer to [setup](../01-project/setup.md) for tasks.
Repository: [Marioiubas/chronos](https://github.com/Marioiubas/chronos), private.

## Next step

1. The user decides what comes next. Do **not** start either option without
   explicit authorization:
   - **(a)** seeded latency/loss, which needs an RNG ADR first (generator, seed
     recording, draw order);
   - **(b)** v0.3 node timers and Raft elections, which need a timer/stale-timeout
     design first.
2. The student works through [study plan](../03-java-oop/study-plan.md) items 7–11
   and the [defense questions](../10-presentation/defense-questions.md).

Course policy, student understanding, and an original-code license remain open
owner/course matters. Use the [initialization prompt](initialization-prompt.md) for
new sessions.
