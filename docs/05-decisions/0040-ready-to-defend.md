---
title: "ADR-0040 — Ready to defend: consolidation without new behaviour (v1.29)"
type: adr
status: accepted
created: 2026-11-17
updated: 2026-11-17
tags: [chronos]
---

# ADR-0040 — Ready to defend: consolidation without new behaviour (v1.29)

## Context

v1.28 completed the eleven milestones the owner chose after v1.17. The project's
mission is a laboratory *the student can explain*. It now holds about 48 000
lines of Java (code and tests), 39 ADRs, and 43 experiments, much of it built
with AI assistance. The material a defense needs has fallen behind:
- **The explain-back.** No item of the [study plan](../03-java-oop/study-plan.md)
  has been assessed, and its 120 items are too many to prepare for one defense.
- **No map from concepts to code.** A reader can find a concept's ADR, but not
  the class that implements it, the test that pins it, and the experiment that
  measured it, all in one place.
- **The presentation is stale.** The [outline](../10-presentation/presentation-outline.md)
  was last updated on 2026-10-27. It has 23 result slides for a talk of about
  20 minutes, and it stops at EXP-0038 (v1.23).
- **The status note is long.** At about 1 550 lines, mostly one section per
  milestone, it is hard to read as "what is true now".
- **A probe finding.** The v1.28 probe found that `RaftCluster` and
  `ClusterSetup` both refuse a client on an unknown node and a spare that is not
  a server, so two earlier mutants (K4, K5) became equivalent.

The owner agreed (2026-11-17, "start") to a milestone that consolidates
instead of adding behaviour.

## Decision

v1.29 adds no runtime behaviour. Its work is in the vault, plus one comment in
the code.

1. **A core study path** (`docs/03-java-oop/core-study-path.md`). About twenty
   items, chosen from the study plan's 120 and ordered from the engine to the
   latest milestone. Each names:
   - the study-plan item it comes from;
   - the code to read;
   - the test that pins it, or the record that shows it;
   - the experiment that measured it, if any.

   It replaces nothing: the full plan stays, and the path points into it.
2. **A code map** (`docs/02-architecture/code-map.md`). Per concept, in about a
   page: the package and class, one test that pins the behaviour, and the ADR
   and experiment. Every name in it must exist in the code at the milestone's
   revision.
3. **The presentation refreshed for v1.28.**
   - **The main deck** tells one story in five results:
     - safety under a partition (EXP-0002);
     - an availability rule and its cost (PreVote, EXP-0013 and EXP-0014);
     - reads, stale and linearizable (EXP-0022);
     - durability, the persistence rule and what breaks without it (EXP-0042);
     - reproducibility, every run replayed from its file (EXP-0043).
   - **Every other result slide is kept** as a backup slide in an appendix, so
     no earlier evidence is lost, and the results after EXP-0038 get short
     backup entries.
   - **The verification, limits, and live-demo slides** are brought up to date,
     and every command in the [live-demo plan](../10-presentation/live-demo.md)
     is run once to check that it shows what the plan says.
   - **The slide on AI assistance** states what the AI did. What the student did
     is left for the student to write in their own words: the vault does not
     claim it.
4. **The status note split.** The per-milestone "What vX does" sections move,
   unchanged, to a new note, `docs/01-project/milestone-history.md`. The status
   note keeps:
   - the current state;
   - the table of areas and their verification;
   - "Not claimed".

   No link points into those sections by anchor, so no link breaks.
5. **The duplicate checks are kept and explained.** `RaftCluster` refuses a
   wrong client or spare before it builds any node; `ClusterSetup` is a value
   that is also read from files, so it must check itself. A comment at the
   cluster's checks says so, and K4 and K5 are recorded as equivalent.
6. **Explain-back sessions** happen in chat when the student asks, one item of
   the core path at a time. Nothing in the vault records them as mastery. The
   student may keep their own answers wherever they choose.

## Alternatives

- **Another feature milestone** (replay across builds, or rejoining after a
  known loss of data). Deferred: each takes more than a day, and the defense
  material is the larger risk now.
- **Remove the duplicate checks from `RaftCluster`.** Rejected. Without them the
  cluster builds its network and nodes before refusing. A setup that is wrong in
  two ways would also be refused by its other check first, with another message.
  And a spare named twice, which the cluster refuses, `ClusterSetup` only
  de-duplicates, so `RaftCluster.withSpares` would accept it silently (no
  command can produce one; the independent audit found this). That is a change
  of behaviour in a milestone that promises none, and it saves a few lines at
  the cost of an explanation.
- **Rewrite the study plan to twenty items.** Rejected: the 120 items are
  evidence of what each milestone asks to be understood. A path over them keeps
  both.
- **Delete the older result slides.** Rejected: they are a record of what was
  measured. An appendix keeps them out of the 20 minutes.
- **An experiment for this milestone.** None: there is no behaviour to measure.
  Likewise no mutation probe, since no behaviour changes.

## Consequences

- A reader preparing a defense has three entry points: the core path (what to
  understand), the code map (where it is), and the deck (what to say).
- The status note becomes short. The history of each milestone stays readable in
  the new note, the journals, and the ADRs.
- The comment changes the source digest; every committed dataset must still
  regenerate byte for byte below its provenance line.
- The vault states facts about the code and the AI's role, not the student's
  understanding. That stays the student's to show.

## Validation

- `java tools/Chronos.java verify` from a clean worktree at the milestone's
  final revision.
- Every committed dataset regenerated byte for byte at that revision.
- Every command in the live-demo plan and the core path, run once against the
  packaged jar.
- An independent audit (a separate agent) checks every class, method, test, ADR,
  and experiment named in the new notes against the code and the records, and
  every number in the refreshed deck against its source.
- Evidence goes in [verification](../01-project/verification.md) and the v1.29
  journal.

## Relationships

- **Mission:** [CLAUDE.md](../../CLAUDE.md) ("a laboratory the student can
  explain"); [backlog](../99-claude/backlog.md) (the open course items).
- **The material it organizes:** [study plan](../03-java-oop/study-plan.md),
  [architecture overview](../02-architecture/overview.md), and the
  [presentation outline](../10-presentation/presentation-outline.md).
- **Earlier decisions:** [ADR-0011](0011-experiment-runner.md) (figures
  regenerated, not committed) and [ADR-0039](0039-replayable-runs-from-files.md)
  (`ClusterSetup`).
