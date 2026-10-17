---
title: "ADR-0004 — Foundation before nodes and consensus"
type: adr
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# ADR-0004 — Foundation before nodes and consensus

## Context

The prior conversation included both a minimal scheduler milestone and a broader
five-node message-passing first goal. The current request emphasizes v0.1 only.
Implementing Raft/UI now would obscure the core learning and verification work.

## Decision

v0.1 contains the build, scheduler, tests, demo, and vault. Move five-node transport
to v0.2; elections/heartbeats to v0.3; replication and fault modeling to v0.4. Keep
future package descriptions but no stub algorithm that might be mistaken for Raft.

## Alternatives

A five-node bootstrap is feasible but expands the requested foundation. Implementing
all planned features in one pass prevents meaningful milestone review.

## Consequences

The initial demo is deliberately an ordering trace with no nodes or messages. It
cannot validate any consensus invariant. The roadmap preserves the larger ambition
and identifies test gates. New milestone scope needs a user instruction; pending
ideas do not authorize automatic feature expansion.

## Validation

Compare code/package contents with [scope](../01-project/v0.1-scope.md) and
[status](../01-project/status.md). See [provenance](../01-project/provenance.md).
