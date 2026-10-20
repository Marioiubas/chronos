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
- [x] v0.2 fixed-latency network; see the [v0.2 journal](../07-journal/2026-10-20-v0.2-network.md).
- [x] v0.2.1 seeded jitter and loss; see the [v0.2.1 journal](../07-journal/2026-10-20-v0.2.1-seeded-variability.md).
- [x] v0.3 Raft elections and heartbeats; see the [v0.3 journal](../07-journal/2026-10-20-v0.3-raft-elections.md).
- [x] v0.4 replication, recovery, partitions, client commands, EXP-0002; see the [v0.4 journal](../07-journal/2026-10-20-v0.4-replication.md).

## Next: v0.5 — Swing/AWT laboratory (headless parity)

1. **ADR first:**
   - how the UI reads the simulation (immutable snapshots or observations through
     an adapter in `visualization`) and how it sends commands (a deterministic
     command queue, consumed only at explicit logical boundaries);
   - single-writer scheduler; Swing work only on the Event Dispatch Thread; no
     frame timing in simulation ordering;
   - what "headless parity" means: the same scenario and inputs give the same
     trace with and without the UI.
2. **Visualization package:** a read model built from `TraceEvent`s (node roles,
   terms, logs, in-flight messages at a tick), testable without Swing.
3. **Swing/AWT shell:** node view, timeline, inspector, step/run-to/pause controls,
   scenario picker for the existing demos.
4. **Checks:** read-model tests; a parity test comparing UI-driven stepping with
   the headless trace; `check-architecture` rules for `visualization`
   (no consensus/network mutation, no `java.util.concurrent` in the read model).
5. **Experiment:** record the parity check and a manual UI walkthrough honestly
   (screenshots only if a display is available; otherwise say so).

## Later milestones

- **Deferred Raft work:** PreVote (EXP-0002 shows the disruptive rejoin), client
  retries with deduplication, snapshots, membership change, linearizable reads.
- **v1.0:** experiment runner, replay from recorded inputs, charts, presentation.

## Open owner and course items

- [ ] Hosted CI: resolve the GitHub account's Actions spending-limit/payment block.
- [ ] Student explain-back: [study plan](../03-java-oop/study-plan.md) items 1–17.
- [ ] Confirm the course's Java/dependency/AI rules before formal submission.
- [ ] Choose an original-code license before public licensing/reuse.
- [ ] Verify requested Claude model availability in the user's own environment
  (reported in session chat 2026-10-20; model identifiers are not recorded here).
