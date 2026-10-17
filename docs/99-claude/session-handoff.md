---
title: "Current session handoff"
type: reference
status: implemented
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Current session handoff

## Where to resume

v0.1 is scaffolded: scheduler, tests, ordering demo, build, and knowledge vault.
Inspect [status](../01-project/status.md) and [verification](../01-project/verification.md)
for actual results. At this stage local Java tests have not run; the hosted CI gate
is pending. Do not assume the workflow file means checks passed.

The design is captured in [ADRs](../05-decisions/index.md) and the
[engine contract](../02-architecture/deterministic-engine.md). The five-node goal
is v0.2. No networking, Raft, JavaFX, persisted replay, or time travel exists.

## Environment and Git

The bootstrap machine lacks a usable installed JDK and has very little free disk.
Task-created downloaded toolchains were removed. Use a correctly configured JDK 25
on an adequately provisioned machine, or the hosted CI workflow. Keep credentials
and machine-specific tooling outside Git. Repository privacy/remote status must be
checked after creation. No Claude Code process or Opus model was started.

## Recommended first Claude task

Use the [initialization prompt](initialization-prompt.md): read the vault, inspect
source/tests, audit v0.1 acceptance, fix scoped defects if any, and stop before v0.2.
See [backlog](backlog.md) for learning questions and future planning.
