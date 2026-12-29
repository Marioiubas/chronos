---
title: "2026-12-29 — A plan for Constellation"
type: journal
status: verified
created: 2026-12-29
updated: 2026-12-29
tags: [chronos]
---

# 2026-12-29 — A plan for Constellation

## Done

- [ADR-0075](../05-decisions/0075-constellation-executor-campaign.md), proposed: the fourth campaign of Phase 3. Nothing is built.
- Trials by hand on Constellation's runtime at `687a91e`, in a scratch directory. They are not campaign evidence. Constellation itself was not changed.
- No code of Chronos changed.

## Learned

- **A document about another repository gets old.** The platform documents call Constellation a design without a bench. It has a program that runs, on a branch that nobody has merged.
- **A test device should do its work as late as it may.** A fast one hides a wait that is missing, because the work is done before anybody touches the memory.
- **A test that finds nothing has to be tested itself.** One of four damaged copies of the core passed at first, because my schedules held no error that ends a run. With such errors it was caught.
- **Finding little is a result.** The plan says that this campaign will probably find less than the ones before it.

## Next

The owner's answers to the five questions of ADR-0075.

## AI assistance

Claude Code read the source, ran the trials and wrote the plan. No other agent has reviewed it.
