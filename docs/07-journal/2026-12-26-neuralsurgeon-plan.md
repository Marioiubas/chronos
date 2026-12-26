---
title: "2026-12-26 — A plan for NeuralSurgeon"
type: journal
status: verified
created: 2026-12-26
updated: 2026-12-26
tags: [chronos]
---

# 2026-12-26 — A plan for NeuralSurgeon

## Done

- [ADR-0073](../05-decisions/0073-neuralsurgeon-run-record-campaign.md), proposed: the third campaign of Phase 3. Nothing is built.
- Trials by hand on NeuralSurgeon's `main`, `6f4e202`, in a scratch directory. They are not campaign evidence. NeuralSurgeon itself was not changed.
- No code of Chronos changed.

## Learned

- **Two complete files can still disagree.** A snapshot is written before the scheduler's step and its second file after it. Each is whole, and together they give a wrong learning rate.
- **A random fault can point at something that needs no fault.** Five of 48 random kills showed the wrong rate. Then it turned out that no kill is needed.
- **"No findings" says nothing about data that is missing.**
- **My notes said that the Chronos repository is private. It is public.** Check such a thing before relying on it.

## Next

The owner's answers to the five questions of ADR-0073.

## AI assistance

Claude Code read the source, ran the trials and wrote the plan. No other agent has reviewed it.
