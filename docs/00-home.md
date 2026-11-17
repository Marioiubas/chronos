---
title: "Chronos knowledge map"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-11-17
tags: [chronos]
---

# Chronos knowledge map

Chronos is a Java simulation laboratory built to make object-oriented design and
distributed-systems behavior explainable through controlled experiments.

**v0.1 through v1.29 complete:**
- the scheduler;
- a seeded virtual network with crashes, recovery, partitions, and client input;
- Raft elections, log replication, commitment, and recovery, with invariant
  monitors;
- a Swing/AWT laboratory whose recorded scripts replay headlessly;
- an experiment runner with revision-bound datasets, bar and line charts,
  per-tick timelines (v1.3), plans that vary cluster size and Raft timing
  (v1.4) and link latency (v1.6), and draft presentation materials;
- opt-in PreVote and CheckQuorum, each with before/after experiments (v1.1,
  v1.2);
- clients on the network that retry, with per-client sessions for exactly-once
  execution (v1.5), and that read, stale or linearizable (v1.7);
- leadership transfer before maintenance (v1.8);
- snapshots and log compaction, with a snapshot sent to a server too far
  behind (v1.9);
- membership changes, one server at a time, with catch-up rounds for a new
  server and an opt-in vote lease against removed servers (v1.10);
- client features: several writes in flight per client with an acknowledged
  floor, follower reads through a read index, and clients in the laboratory
  (v1.11);
- session expiry (v1.12), lease reads with clocks that drift (v1.13), a
  confirmed-leader series under message loss (v1.14), membership controls in
  the laboratory (v1.15), one probe round for many reads (v1.16), and FIFO
  client order as an option (v1.17);
- seeded drift on every server's clock, a fast follower's clock, and lease
  overlaps measured (v1.18);
- one session per registration, retried keep-alives, and an LRU bound on open
  sessions (v1.19);
- a `committing` series beside `confirmed`, with stall metrics, under steady
  client writes (v1.20);
- a server caught up ahead of its change, and joint consensus as an input
  (v1.21);
- a transfer to a target the leader chooses: the most caught-up member it heard
  from lately (v1.22);
- message sizes in records with an optional bandwidth, snapshots sent in
  chunks, and no snapshot for a follower one reply behind (v1.23);
- servers in regions, with one latency within a region and another between
  two, and serializable reads answered at once by a near server (v1.24);
- reads that follow what a client has seen: a client that tracks the highest
  index it was given never misses its own acknowledged write or goes back
  (v1.25);
- a time axis in the laboratory: each server's status and term at every tick,
  the cuts, the actions, and marks, with clicks that go back and forward along
  the run (v1.26);
- disks whose writes reach stable storage late, in part, or not at all, the
  rule that a server persists before it answers, and what breaks without it
  (v1.27);
- runs written as files of data, replayed by running them again, refused when a
  byte changes, and opened in the laboratory at tick 0 with the rest ahead
  (v1.28);
- material to defend it: a core study path, a code map, and the presentation
  refreshed (v1.29).

The owner chose six milestones after v1.11, in order: v1.12 to v1.17, all six
complete. After v1.17 the owner chose eleven more, in order: v1.18 to v1.28
(the [backlog](99-claude/backlog.md) lists them); all eleven are complete. v1.29
prepared the defense; no milestone is chosen after it. See the
[roadmap](01-project/roadmap.md).
Read the [status](01-project/status.md) before assuming a feature exists. The
executable prints the demo traces, opens the laboratory, replays or renders lab
scripts, and runs experiment plans.

## Begin a development session

1. Read [status](01-project/status.md), [handoff](99-claude/session-handoff.md), and
   the latest ADRs ([0006](05-decisions/0006-virtual-network-model.md),
   [0007](05-decisions/0007-seeded-variability.md),
   [0008](05-decisions/0008-timers-and-raft-elections.md),
   [0009](05-decisions/0009-replication-recovery-partitions.md),
   [0010](05-decisions/0010-swing-laboratory.md),
   [0011](05-decisions/0011-experiment-runner.md),
   [0012](05-decisions/0012-prevote.md),
   [0013](05-decisions/0013-checkquorum.md),
   [0014](05-decisions/0014-time-series-metrics.md),
   [0015](05-decisions/0015-cluster-shapes-in-plans.md),
   [0016](05-decisions/0016-client-retries-and-deduplication.md),
   [0017](05-decisions/0017-latency-in-cluster-lines.md),
   [0018](05-decisions/0018-read-only-queries.md),
   [0019](05-decisions/0019-leadership-transfer.md), and the newest,
   [0040](05-decisions/0040-ready-to-defend.md); the
   [decision index](05-decisions/index.md) lists them all).
2. Consult [architecture](02-architecture/overview.md), [engine contract](02-architecture/deterministic-engine.md),
   and [accepted decisions](05-decisions/index.md).
3. Choose a scoped item from the [backlog](99-claude/backlog.md), verify it, and
   update the relevant notes and [journal](07-journal/index.md).

## Knowledge paths

| Goal | Reading path |
|---|---|
| Understand the product | [Vision](01-project/vision.md) → [Roadmap](01-project/roadmap.md) |
| Build and verify | [Setup](01-project/setup.md) → [Testing](02-architecture/testing-strategy.md) |
| Explain the Java design | [OOP objectives](03-java-oop/learning-objectives.md) → [Design mapping](03-java-oop/design-decisions.md) |
| Study consensus | [System model](04-distributed-systems/system-model.md) → [Raft roadmap](04-distributed-systems/raft-roadmap.md) |
| Run an experiment | [Methodology](06-experiments/methodology.md) → [Experiment index](06-experiments/index.md) |
| Prepare a defense | [Core study path](03-java-oop/core-study-path.md) → [Code map](02-architecture/code-map.md) → [Defense questions](10-presentation/defense-questions.md) |
| Prepare a presentation | [Outline](10-presentation/presentation-outline.md) → [Figures](10-presentation/figures.md) → [Live demo](10-presentation/live-demo.md) → [Rehearsal](10-presentation/rehearsal-checklist.md) → [Defense questions](10-presentation/defense-questions.md) |
| Initialize Claude Code | [Workflow](99-claude/workflow.md) → [Initialization prompt](99-claude/initialization-prompt.md) |

[Source conversation and scope interpretation](01-project/provenance.md) ·
[Primary sources](08-research/sources.md) · [Glossary](08-research/glossary.md) ·
[Open questions](08-research/open-questions.md) · [Vault conventions](README.md)
