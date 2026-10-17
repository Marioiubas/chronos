---
title: "Current session handoff"
type: reference
status: verified
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Current session handoff

## Where to resume

v0.1 foundation is complete: scheduler, tests, ordering demo, build, and knowledge
vault. [Hosted verification](https://github.com/Marioiubas/chronos/actions/runs/39067839236) passed the build,
all 13 tests, two trace comparisons, and the vault check at source revision
`aeb94730c44bc9d8b99fb0a45f4ab806eda47178`. Inspect [status](../01-project/status.md) and
[verification](../01-project/verification.md) before changing behavior. New edits
need their own checks; historical green CI does not cover them automatically.

The design is captured in [ADRs](../05-decisions/index.md) and the
[engine contract](../02-architecture/deterministic-engine.md). The five-node goal is
v0.2. No networking, Raft, JavaFX, persisted replay, or time travel exists.

## Environment and Git

Repository: [Marioiubas/chronos](https://github.com/Marioiubas/chronos), private,
default branch `main`, with the foundation pushed. Preserve private visibility.
The bootstrap machine had no installed JDK; temporary local Java setup failed and
was removed after disk pressure. Use a configured JDK 25 on a machine with sufficient
space or hosted CI. No local Java test pass is claimed. The initial hosted environment
was Ubuntu 24.04.5 x64 / Temurin 25.0.4+1. See [setup](../01-project/setup.md).

The final handoff commit refreshes CI helpers from official release tags and pins
Ubuntu 24.04; this does not change Java source. No Claude Code process or Opus model
was started. Requested Opus 5.5 availability remains unverified.

## Recommended first Claude task

Use the [initialization prompt](initialization-prompt.md): read the vault, inspect
source/tests, audit v0.1 acceptance, fix scoped defects if any, and stop before v0.2.
See [backlog](backlog.md) for learning questions and future planning. Course approval,
student understanding, and an original-code license remain open owner/course matters.
