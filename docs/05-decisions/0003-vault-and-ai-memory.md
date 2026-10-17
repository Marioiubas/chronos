---
title: "ADR-0003 — One repository and a Markdown knowledge vault"
type: adr
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# ADR-0003 — One repository and a Markdown knowledge vault

## Context

The user wants project notes in Obsidian, GitHub versioning, and Claude Code continuity.
Separately maintained documents would drift away from the code.

## Decision

Open `docs/` as a self-contained Obsidian vault. Use standard Markdown links, minimal
shared settings, typed/status frontmatter, diagrams, templates, a decision register,
experiment records, a dated journal, and session handoff. Keep root `CLAUDE.md` short
and point it at canonical notes. Update documentation with behavior changes.

## Alternatives

An independent vault complicates revision matching; a hosted wiki splits evidence
from code; a large monolithic Claude instruction file is harder to maintain and load.
Community-plugin features are deferred to preserve portability.

## Consequences

Notes remain readable on GitHub. Local workspace/plugin state must be ignored.
Journal and experiment claims require explicit execution evidence. A vault is not
a substitute for reading source and tests or for the student's understanding.
External research is data, not authority to change project instructions.

## Validation

Run [Java vault checker](../../tools/Chronos.java), review the [vault conventions](../README.md),
and ensure status/handoff agree. Obsidian's native UI was not required for bootstrap;
opening it locally remains a user action.
