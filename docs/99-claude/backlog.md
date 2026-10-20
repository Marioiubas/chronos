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
The user has authorized autonomous progress through the [roadmap](../01-project/roadmap.md);
finish and verify each milestone before starting the next.

## Done

- [x] v0.1 audit and Java 25 gate; see the [audit journal](../07-journal/2026-10-20-v0.1-audit.md).
- [x] v0.2 fixed-latency network, A1–A21; see the [v0.2 journal](../07-journal/2026-10-20-v0.2-network.md).
- [x] v0.2.1 seeded jitter and loss; see the [v0.2.1 journal](../07-journal/2026-10-20-v0.2.1-seeded-variability.md).

## Next: v0.3 — timers and Raft elections (gates R0–R3)

1. ADR for node timers, per-node keyed streams, typed observations (trace schema 3),
   crash-stop, and the `runUntil(horizon)` stop rule.
2. Scheduler `runUntil(horizon, budget)`; network timers that supersede by name;
   `NodeContext.draw(bound)` from a `(NODE_DOMAIN, node)` stream; typed
   `Observation`s; crash-stop with `NODE_DOWN` drops.
3. `chronos.consensus`: durable `(term, votedFor, log)` kept separate from volatile
   role, votes, and leader; RequestVote with the log-freshness rule; vote replies;
   empty AppendEntries heartbeats; higher-term step-down.
4. Invariant monitor: one leader per term, term monotonicity, one vote per term.
   Include negative fixtures that prove the monitor can fail.
5. Scenarios: stable leader under heartbeats, re-election after the leader crashes,
   and a split vote that resolves. Add a seeded `raft` demo with invariants in the footer.

## Later milestones

- **v0.4:** log replication, commit/apply, recovery of durable state, partitions,
  and [EXP-0002](../06-experiments/EXP-0002-majority-partition.md).
- **v0.5:** Swing/AWT laboratory over immutable observations.
- **v1.0:** experiment runner, replay, charts, presentation.

## Open owner and course items

- [ ] Hosted CI: resolve the GitHub account's Actions spending-limit/payment block.
- [ ] Student explain-back: [study plan](../03-java-oop/study-plan.md) items 1–12.
- [ ] Confirm the course's Java/dependency/AI rules before formal submission.
- [ ] Choose an original-code license before public licensing/reuse.
- [ ] Verify requested Claude model availability in the user's own environment
  (reported in session chat 2026-10-20; model identifiers are not recorded here).
