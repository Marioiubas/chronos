---
title: "2026-10-17 — Foundation bootstrap"
type: journal
status: verified
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# 2026-10-17 — Foundation bootstrap

## Intent and changes

Read the complete source conversation, selected the scheduler-only v0.1 interpretation,
and created the Java/Gradle foundation, headless demo, contract tests, concise root
Claude instructions, Obsidian vault, source register, decisions, experiments,
presentation/learning notes, templates, and a Claude initialization prompt.

See [ADR-0004](../05-decisions/0004-incremental-scope.md) for scope, the
[current UML](../09-diagrams/current-class-diagram.md), and
[OOP design mapping](../03-java-oop/design-decisions.md).

## Verification and failed attempts

The initial local machine had no usable JDK or Gradle. Downloads matched published
hashes, but Java execution was terminated and later extraction reported insufficient
disk space. Local tests/build/demo did not run. Removed only task-created temporary
toolchains/downloads. Fetched official wrapper files and verified the JAR checksum.
Hosted CI was selected as the execution path after these local failures.

[Verification record](../01-project/verification.md) will append actual outcomes.
The private repository [Marioiubas/chronos](https://github.com/Marioiubas/chronos)
was created and the foundation committed/pushed. [Hosted CI](https://github.com/Marioiubas/chronos/actions/runs/39067839236)
then passed the build, all 13 tests, two demo comparisons, and vault-link checks.
See [EXP-0001](../06-experiments/EXP-0001-scheduler-determinism.md) for observations.
The first successful run also reported deprecated action helpers; the handoff
updates those official action pins and uses a fixed Ubuntu 24.04 runner label.
No Java source/test change was needed after the first successful hosted build.

## Student explain-back

Not assessed. This scaffold was prepared with Codex assistance. The student's
independent understanding and course policy approval have not been established.

## Next session

Review the recorded CI evidence, audit v0.1, and use the
[initialization prompt](../99-claude/initialization-prompt.md). Nodes, Raft, and UI
remain future work and require a new milestone request.
