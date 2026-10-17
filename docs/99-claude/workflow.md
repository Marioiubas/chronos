---
title: "Claude Code session workflow"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Claude Code session workflow

## Start

Read root [CLAUDE.md](../../CLAUDE.md), the [home map](../00-home.md), [current status](../01-project/status.md),
[scope](../01-project/v0.1-scope.md), [handoff](session-handoff.md), and [backlog](backlog.md).
Inspect repository changes and available Java/Gradle tooling. Do not overwrite user
changes or assume earlier checks still cover new code. Read relevant accepted ADRs.

## Change

Choose one authorized task within v0.1. Explain the design and OOP reasoning. Prefer
small edits with meaningful behavioral checks. Keep the deterministic engine headless.
If scope or an architectural boundary changes, record the decision before broad work.
The longer roadmap is context, not authorization to implement the whole product.

## Verify

Use the wrapper build/tests, demo, and link checker in `CLAUDE.md`. Record exact
outcomes, counts, environment, and limitations. A failed prerequisite means tests
were not executed. Do not call a repeat-run trace a benchmark or Raft safety proof.

## Maintain

Update status, relevant architecture/OOP notes, experiment observations if run,
journal, and session handoff. Keep evidence concise and revision-bound. Use
[templates](../90-templates/journal-template.md). Preserve past failures and ADR history.
Do not continually regenerate the entire vault.

## Close

Report implemented changes, verification, and deferred work separately. Review Git
changes; commit/push only within user/session authorization. Keep repository private.
No external messages or public publication are part of the standard workflow.

The [initialization prompt](initialization-prompt.md) is for a new Claude Code session;
it should review the existing foundation rather than duplicate it.
