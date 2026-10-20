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

## Next: v0.4 — replication, durable state, recovery, partitions (gates R4–R5)

1. **ADR:**
   - replication messages and rules: consistency check, conflict truncation,
     `nextIndex` back-off, commit only by current-term majority, apply order;
   - a no-op entry on election;
   - recovery semantics (durable versus volatile);
   - partitions as scenario control (`partitioned` drops);
   - client commands as scenario input;
   - trace schema 4.
2. **Network:**
   - `scheduleRecover`, with `NodeBehavior.onRecover`;
   - `schedulePartition`/`scheduleHeal`, with `PARTITIONED` drops;
   - `scheduleInput` for client commands, with `onInput`.
3. **Raft:**
   - AppendEntries with entries, `matchIndex`/`nextIndex`, `commitIndex`/`lastApplied`;
   - `Applied` observations;
   - recovery that resets volatile state;
   - leaders reject commands they cannot accept, and non-leaders reject commands
     visibly.
4. **Monitors:** state-machine safety (no two different commands applied at one
   index); log matching and leader completeness at the end of a run; commit and
   apply discipline. Include fabricated negative fixtures.
5. **Scenarios:** replication without faults first; then crash and recovery; then
   [EXP-0002](../06-experiments/EXP-0002-majority-partition.md), a 3/2 partition with
   commands on both sides and the old leader on either side, run over several seeds.

## Later milestones

- **v0.5:** Swing/AWT laboratory over immutable observations, with headless parity.
- **v1.0:** experiment runner, replay from recorded inputs, charts, presentation.

## Open owner and course items

- [ ] Hosted CI: resolve the GitHub account's Actions spending-limit/payment block.
- [ ] Student explain-back: [study plan](../03-java-oop/study-plan.md) items 1–14.
- [ ] Confirm the course's Java/dependency/AI rules before formal submission.
- [ ] Choose an original-code license before public licensing/reuse.
- [ ] Verify requested Claude model availability in the user's own environment
  (reported in session chat 2026-10-20; model identifiers are not recorded here).
