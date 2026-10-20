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
- [x] v0.5 Swing/AWT laboratory with replayable scripts; see the [v0.5 journal](../07-journal/2026-10-20-v0.5-laboratory.md).

## Next: v1.0 — experiment runner, charts, presentation

1. **ADR first:**
   - an experiment definition as data: which scripts or scenarios, which seeds
     and network conditions, which metrics, and the horizon;
   - result tables bound to a revision (CSV written by `app`, with the source
     revision and JDK in a header);
   - which metrics are honest to report. Examples: commits, elections, terms,
     time to the first leader, time to converge, and minority commits (must be 0).
     Ticks are not seconds, and nothing here is a performance benchmark.
2. **Runner:** `java -jar build/chronos.jar experiment FILE` replaces the shell
   loop used for EXP-0002, and re-runs it as the first dataset.
3. **Charts:** small Java2D bar and line charts rendered to PNG, headless, from
   the result tables. They are tested by pixels and data, like the laboratory.
4. **Presentation:** the deck outline in `docs/10-presentation/`, with figures
   produced by `render` and the chart command, plus a rehearsal checklist with a
   headless fallback.
5. **Owner items** stay open: the student's explain-back, course rules, and a
   license.

## Later milestones

- **Deferred Raft work:** PreVote (EXP-0002 shows the disruptive rejoin), client
  retries with deduplication, snapshots, membership change, linearizable reads.

## Open owner and course items

- [ ] Hosted CI: resolve the GitHub account's Actions spending-limit/payment block.
- [ ] Student explain-back: [study plan](../03-java-oop/study-plan.md) items 1–20.
- [ ] Confirm the course's Java/dependency/AI rules before formal submission.
- [ ] Run the laboratory on a real desktop display (only Xvfb has been used so far).
- [ ] Choose an original-code license before public licensing/reuse.
- [ ] Verify requested Claude model availability in the user's own environment
  (reported in session chat 2026-10-20; model identifiers are not recorded here).
