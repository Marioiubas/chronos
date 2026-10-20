---
title: "Scoped development backlog"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-20
tags: [chronos]
---

# Scoped development backlog

Pure Java is an explicit constraint: do not reintroduce the superseded external
toolchain or a non-JDK UI library. See [ADR-0005](../05-decisions/0005-jdk-only-project.md).

## Done

- [x] v0.1 audit and Java 25 gate (2026-10-20); see the [audit journal](../07-journal/2026-10-20-v0.1-audit.md).
- [x] v0.2 virtual network, A1–A21 (2026-10-20); see the [v0.2 journal](../07-journal/2026-10-20-v0.2-network.md).
- [x] Tie-order detection no longer depends on one test: M3 is killed by 4 tests
  ([EXP-0006](../06-experiments/EXP-0006-network-mutation-probe.md)).

## Open owner, course, and verification items

- [ ] Push the local commits when the user authorizes it.
- [ ] Hosted CI: resolve the GitHub account's Actions spending-limit/payment block
  (owner action), then re-run Foundation CI as an independent check.
- [ ] Student explain-back: [study plan](../03-java-oop/study-plan.md) items 1–11.
- [ ] Confirm the course's Java/dependency/AI rules before formal submission.
- [ ] Choose an original-code license before public licensing/reuse.
- [ ] Verify requested Claude model availability in the user's own environment
  (reported in session chat 2026-10-20; model identifiers are not recorded here).

## Next milestone — awaiting the user's choice (not authorized)

**Option A — seeded variability (finishes the roadmap's v0.2 row):**
1. RNG ADR: generator identity, seed recording, stream per link or node, draw order.
2. Seeded latency range per link; trace header records the seed.
3. Optional message loss with a recorded drop cause (trace schema v2).
4. Tests: identical seed gives an identical trace; different seeds differ; draw
   order is stable when unrelated nodes change.

**Option B — v0.3 elections:**
1. Timer events for nodes (`NodeContext.schedule…`), with stale-timer tokens
   instead of cancellation.
2. Raft roles and terms as explicit state; durable vs volatile split.
3. RequestVote, majority counting, split votes; term and vote invariants (needs
   seeded election timeouts, so Option A's RNG ADR comes first).

Stopped-node behavior is planned with v0.4 faults.

## Later

Follow the [roadmap](../01-project/roadmap.md) and [Raft gates](../04-distributed-systems/raft-roadmap.md).
Do not treat future ideas as current work authorization.
