---
title: "Package dependency rules"
type: reference
status: accepted
created: 2026-10-17
updated: 2026-10-17
tags: [chronos]
---

# Package dependency rules

| Package | May depend on | Must avoid | Current state |
|---|---|---|---|
| `chronos.core` | Java standard library | Simulation, UI, network | Time value + clock contract |
| `chronos.simulation` | Core + Java collections | Swing/AWT, real sockets, wall-clock policy | Scheduler + actions |
| `chronos.app` | Core + simulation; later adapters | Algorithm implementation | Headless composition root |
| `chronos.network` | Planned core/scheduling contracts | Swing/AWT and direct Raft internals | Package documentation only |
| `chronos.consensus` | Planned core/message/transport contracts | Swing/AWT, real time, direct queue access | Package documentation only |
| `chronos.visualization` | Planned observation/control adapter | Owning consensus or transport state | Package documentation only |

A single source tree does not enforce these boundaries mechanically. Review imports as
part of changes. Split projects or add architecture enforcement only when there is
a real violation risk. No framework dependency injection is required; constructor
injection and composition are enough.

For v0.5, UI actions enter a deterministic command queue at explicit logical
boundaries. Swing/AWT frame timing may animate observations but must never choose
message delivery order. Cross-thread snapshots must be immutable; scheduler state
remains single-writer.

[Architecture](overview.md) · [ADR-0001](../05-decisions/0001-deterministic-event-loop.md) ·
[OOP rationale](../03-java-oop/design-decisions.md)
