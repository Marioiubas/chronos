---
title: "Scoped development backlog"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-21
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
- [x] v1.0 experiment runner, committed datasets (EXP-0002 re-run, EXP-0011), bar
  charts, and draft presentation materials; see the [v1.0 journal](../07-journal/2026-10-20-v1.0-experiments.md).
  A line chart was considered in this backlog; the ADR chose bar charts only.
- [x] v1.1 PreVote (the owner's choice, 2026-10-21), opt-in, with EXP-0013 and EXP-0014;
  see the [v1.1 journal](../07-journal/2026-10-21-v1.1-prevote.md).
- [x] v1.2 CheckQuorum (the owner's choice, 2026-10-21), opt-in, with EXP-0015 and EXP-0016;
  see the [v1.2 journal](../07-journal/2026-10-21-v1.2-checkquorum.md).
- [x] v1.3 time-series metrics (the owner's choice, 2026-10-21), with EXP-0017 and EXP-0018;
  see the [v1.3 journal](../07-journal/2026-10-21-v1.3-time-series.md).
- [x] v1.4 cluster size and Raft timing in plans (the owner's choice, 2026-10-21), with
  EXP-0019; see the [v1.4 journal](../07-journal/2026-10-21-v1.4-cluster-shapes.md).

## Chosen after v1.3 (the owner, 2026-10-21: "go ahead with the two candidates")

- [x] **v1.4: plans that vary Raft timing and cluster size**; done (above).
- [ ] **v1.5: client retries with deduplication** (exactly-once commands), after
  v1.4; ADR-0016 first.

## Candidates (owner's choice; none started)

Each needs the owner's go-ahead and an ADR first.

1. **Timing beyond the ratio** (from EXP-0019): a longer minimum timeout at the
   same heartbeat, and latency as a cluster property (ADR-0015 left it out), to
   tell the window length from the heartbeat ratio.
2. **Availability under loss in `available`.** It sees partitions, not message
   loss (ADR-0014). A link-level view would need per-link delivery facts in the
   timeline.
3. **Deferred Raft work:** snapshots and log compaction, membership change (with
   the §4.2.3 lease rule on real votes), leadership transfer, and linearizable
   reads.

## Open owner and course items

- [ ] Hosted CI: resolve the GitHub account's Actions spending-limit/payment block.
- [ ] Student explain-back: [study plan](../03-java-oop/study-plan.md) items 1–36.
- [ ] Rewrite and rehearse the [presentation draft](../10-presentation/presentation-outline.md),
  including the AI-assistance slide, using the [rehearsal checklist](../10-presentation/rehearsal-checklist.md).
- [ ] Confirm the course's Java/dependency/AI rules before formal submission.
- [ ] Run the laboratory on a real desktop display (only Xvfb has been used so far).
- [ ] Choose an original-code license before public licensing/reuse.
- [ ] Verify requested Claude model availability in the user's own environment
  (reported in session chat 2026-10-20; model identifiers are not recorded here).
